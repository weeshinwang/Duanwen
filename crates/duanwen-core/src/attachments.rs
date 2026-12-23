use crate::ir::{
    AttachmentEmbedMode, AttachmentItem, BlockDiagnostic, BlockRole, BodyBlock, DiagnosticCode,
    DiagnosticSeverity, ExcelAttachmentMeta, LandscapePageNumberMode, OfficialDocumentIR,
    PageOrientation, TextBlock,
};
use calamine::{open_workbook_auto, Data, Reader};
use quick_xml::escape::escape;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use thiserror::Error;
use uuid::Uuid;
use zip::ZipArchive;

#[derive(Debug, Error)]
pub enum AttachmentError {
    #[error("读取附件文件失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("解析 Excel 附件失败：{0}")]
    Excel(String),
}

pub struct AddedAttachment {
    pub item: AttachmentItem,
    pub diagnostics: Vec<BlockDiagnostic>,
}

/// 探测附件元信息、拷贝入会话目录并执行 Excel 三档智能分流
pub fn inspect_and_stage_attachment(
    src_path: &Path,
    session_dir: &Path,
    order_index: u32,
) -> Result<AddedAttachment, AttachmentError> {
    let att_dir = session_dir.join("assets").join("attachments");
    std::fs::create_dir_all(&att_dir)?;

    let id = format!("att_{}", &Uuid::new_v4().simple().to_string()[..8]);
    let file_name = src_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("attachment.bin");
    let stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("附件")
        .to_string();
    let ext = src_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let rel_path = format!("assets/attachments/{id}_{file_name}");
    std::fs::copy(src_path, session_dir.join(&rel_path))?;

    let file_type = match ext.as_str() {
        "xlsx" => "xlsx",
        "xls" => "xls",
        "png" | "jpg" | "jpeg" | "bmp" | "gif" => "image",
        "docx" => "docx",
        "pdf" => "pdf",
        _ => "other",
    }
    .to_string();

    let mut diagnostics = Vec::new();
    let mut excel_meta = None;
    let (embed_mode, orientation) = match file_type.as_str() {
        "xlsx" | "xls" => {
            let meta = inspect_excel_meta(src_path, &file_type)?;
            if meta.has_uncached_formulas {
                diagnostics.push(BlockDiagnostic {
                    code: DiagnosticCode::UncachedExcelFormula,
                    severity: DiagnosticSeverity::Warning,
                    message: format!(
                        "附件「{stem}」包含未缓存结果的 Excel 公式，建议切换为高清图片嵌入或在表格软件中重新保存"
                    ),
                });
            }
            let mode = if meta.has_charts_or_drawings || meta.max_cols > 8 {
                AttachmentEmbedMode::ComHdImage
            } else {
                AttachmentEmbedMode::NativeWordTable
            };
            let orient = if meta.max_cols > 6 {
                PageOrientation::Landscape
            } else {
                PageOrientation::Auto
            };
            excel_meta = Some(meta);
            (mode, orient)
        }
        "image" => (AttachmentEmbedMode::ComHdImage, PageOrientation::Auto),
        _ => (
            AttachmentEmbedMode::StandaloneRenamedFile,
            PageOrientation::Auto,
        ),
    };

    Ok(AddedAttachment {
        item: AttachmentItem {
            id,
            order_index,
            title: stem,
            file_type,
            asset_path: rel_path,
            embed_mode,
            orientation,
            excel_meta,
            landscape_page_number_mode: LandscapePageNumberMode::ProfileDefault,
        },
        diagnostics,
    })
}

fn inspect_excel_meta(path: &Path, file_type: &str) -> Result<ExcelAttachmentMeta, AttachmentError> {
    let mut selected_sheets = Vec::new();
    let mut max_cols: usize = 0;

    let mut wb = open_workbook_auto(path).map_err(|e| AttachmentError::Excel(e.to_string()))?;
    for name in wb.sheet_names().to_owned() {
        selected_sheets.push(name.clone());
        if let Ok(range) = wb.worksheet_range(&name) {
            max_cols = max_cols.max(range.width());
        }
    }

    let mut has_charts_or_drawings = false;
    let mut has_uncached_formulas = false;
    if file_type == "xlsx" {
        if let Ok(file) = File::open(path) {
            if let Ok(mut zip) = ZipArchive::new(file) {
                for i in 0..zip.len() {
                    if let Ok(mut entry) = zip.by_index(i) {
                        let name = entry.name().to_string();
                        if name.starts_with("xl/charts/") || name.starts_with("xl/drawings/") {
                            has_charts_or_drawings = true;
                        }
                        if name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml") {
                            let mut xml = String::new();
                            if entry.read_to_string(&mut xml).is_ok()
                                && detect_uncached_formula_in_sheet_xml(&xml)
                            {
                                has_uncached_formulas = true;
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(ExcelAttachmentMeta {
        selected_sheets,
        max_cols,
        has_charts_or_drawings,
        has_uncached_formulas,
    })
}

/// 扫描 worksheet XML 中含 <f> 但缺少非空 <v> 缓存结果的单元格
fn detect_uncached_formula_in_sheet_xml(xml: &str) -> bool {
    let mut rest = xml;
    while let Some(c_start) = rest.find("<c ") {
        let after_c = &rest[c_start..];
        let Some(c_end) = after_c.find("</c>") else {
            break;
        };
        let cell_xml = &after_c[..c_end];
        if cell_xml.contains("<f") {
            let has_non_empty_v = cell_xml
                .find("<v>")
                .and_then(|vs| {
                    let tail = &cell_xml[vs + 3..];
                    tail.find("</v>").map(|ve| !tail[..ve].trim().is_empty())
                })
                .unwrap_or(false);
            if !has_non_empty_v {
                return true;
            }
        }
        rest = &after_c[c_end + 4..];
    }
    false
}

/// 将简单 Excel 表格转为规范原生 Word 表格 XML，并返回全部单元格文本供阶段 6.5 核验
pub fn excel_to_word_table_xml(path: &Path) -> Result<(String, Vec<String>), AttachmentError> {
    let mut wb = open_workbook_auto(path).map_err(|e| AttachmentError::Excel(e.to_string()))?;
    let first_sheet = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| AttachmentError::Excel("工作簿不包含任何工作表".into()))?;
    let range = wb
        .worksheet_range(&first_sheet)
        .map_err(|e| AttachmentError::Excel(e.to_string()))?;

    let mut xml = String::from(
        r#"<w:tbl><w:tblPr><w:tblW w:w="8844" w:type="dxa"/><w:jc w:val="center"/><w:tblBorders><w:top w:val="single" w:sz="4" w:color="000000"/><w:left w:val="single" w:sz="4" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:color="000000"/><w:right w:val="single" w:sz="4" w:color="000000"/><w:insideH w:val="single" w:sz="4" w:color="000000"/><w:insideV w:val="single" w:sz="4" w:color="000000"/></w:tblBorders></w:tblPr>"#,
    );
    let mut cells = Vec::new();

    for (r_idx, row) in range.rows().enumerate() {
        let header_tag = if r_idx == 0 { "<w:tblHeader/>" } else { "" };
        xml.push_str(&format!("<w:tr><w:trPr><w:cantSplit/>{header_tag}</w:trPr>"));
        for cell in row {
            let text = data_cell_to_string(cell);
            cells.push(text.clone());
            let escaped = escape(&text);
            xml.push_str(&format!(
                r#"<w:tc><w:p><w:r><w:t xml:space="preserve">{escaped}</w:t></w:r></w:p></w:tc>"#
            ));
        }
        xml.push_str("</w:tr>");
    }
    xml.push_str("</w:tbl>");
    Ok((xml, cells))
}

fn data_cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Int(v) => v.to_string(),
        Data::Float(v) => {
            if (v.fract()).abs() < f64::EPSILON {
                format!("{}", *v as i64)
            } else {
                v.to_string()
            }
        }
        Data::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        other => other.to_string(),
    }
}

/// 仅在用户显式增删/排序附件时调用，与正文「附件说明」双向同步
pub fn sync_attachment_list_block(ir: &mut OfficialDocumentIR) {
    // Remove previous auto-synced attachment_list block if any
    ir.body_blocks.retain(|b| {
        !matches!(b, BodyBlock::Text(tb) if tb.id == "blk_attachment_list_synced")
    });

    if ir.attachments.is_empty() {
        ir.user_explicit_edits_count += 1;
        return;
    }

    let summary = if ir.attachments.len() == 1 {
        format!("附件：{}", ir.attachments[0].title)
    } else {
        let list: Vec<String> = ir
            .attachments
            .iter()
            .enumerate()
            .map(|(i, a)| format!("{}. {}", i + 1, a.title))
            .collect();
        format!("附件：{}", list.join("；"))
    };

    let block = BodyBlock::Text(TextBlock {
        id: "blk_attachment_list_synced".to_string(),
        role: BlockRole::AttachmentList,
        numbering: None,
        content: summary,
        spans: Vec::new(),
        confidence: 1.0,
        user_confirmed: true,
        diagnostics: Vec::new(),
    });

    // Insert before SignatureOrg or FooterStamp if present, else at end
    let insert_pos = ir
        .body_blocks
        .iter()
        .position(|b| {
            matches!(
                b,
                BodyBlock::FooterStamp(_)
                    | BodyBlock::Text(TextBlock {
                        role: BlockRole::SignatureOrg | BlockRole::SignatureDate,
                        ..
                    })
            )
        })
        .unwrap_or(ir.body_blocks.len());

    ir.body_blocks.insert(insert_pos, block);
    ir.user_explicit_edits_count += 1;
}

pub fn sha256_file(path: &Path) -> Result<String, std::io::Error> {
    let bytes = std::fs::read(path)?;
    Ok(hex::encode(Sha256::digest(&bytes)))
}
