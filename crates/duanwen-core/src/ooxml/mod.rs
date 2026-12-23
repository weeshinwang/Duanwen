pub mod elements;
mod parts;

use crate::integrity::{verify_exported_docx, IntegrityReport, IntegrityViolation};
use crate::ir::{BlockRole, BodyBlock, OfficialDocumentIR, TextBlock};
use crate::ooxml::elements::{
    render_embedded_formula, render_embedded_image, render_embedded_table, render_raw_passthrough,
    split_text_by_spans, PackageResources,
};
use crate::profile::{get_builtin_profile, ProfileError, RegulationProfile};
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::Writer;
use std::fs::File;
use std::io::{Cursor, Write};
use std::path::Path;
use thiserror::Error;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("规范预设无效：{0}")]
    Profile(#[from] ProfileError),
    #[error("文件系统错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("OOXML 打包失败：{0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("OOXML 序列化失败：{0}")]
    Xml(String),
    #[error("非文本或透传元素落盘受阻（{block_id}）：{reason}")]
    PassthroughFailure { block_id: String, reason: String },
    #[error("阶段 6.5 内容完整性守卫阻断落盘：{0}")]
    Integrity(#[from] IntegrityViolation),
}

pub fn export_docx_guarded(
    ir: &OfficialDocumentIR,
    output_path: &Path,
) -> Result<IntegrityReport, ExportError> {
    export_docx_guarded_with_session(ir, None, output_path)
}

/// 阶段 6 + 阶段 6.5 原子导出：先写入临时文件，校验通过后才原子替换目标路径
pub fn export_docx_guarded_with_session(
    ir: &OfficialDocumentIR,
    session_dir: Option<&Path>,
    output_path: &Path,
) -> Result<IntegrityReport, ExportError> {
    let profile = get_builtin_profile(&ir.profile_id)?;
    let parent_dir = output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent_dir)?;

    let temp_path = parent_dir.join(format!(".duanwen_tmp_{}.docx", Uuid::new_v4()));
    let write_res = write_docx_file(ir, &profile, session_dir, &temp_path);
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err);
    }

    let expected = crate::review::expected_fingerprint_for_export(ir);
    match verify_exported_docx(&expected, &temp_path, &[]) {
        Ok(report) => {
            if output_path.exists() {
                let _ = std::fs::remove_file(output_path);
            }
            if let Err(err) = std::fs::rename(&temp_path, output_path) {
                let _ = std::fs::remove_file(&temp_path);
                return Err(ExportError::Io(err));
            }
            Ok(report)
        }
        Err(violation) => {
            let _ = std::fs::remove_file(&temp_path);
            Err(ExportError::Integrity(violation))
        }
    }
}

pub fn write_docx_file(
    ir: &OfficialDocumentIR,
    profile: &RegulationProfile,
    session_dir: Option<&Path>,
    dest_path: &Path,
) -> Result<(), ExportError> {
    let mut resources = PackageResources::new(5);
    let document_xml = build_document_xml(ir, profile, session_dir, &mut resources)?;

    let file = File::create(dest_path)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let entries: [(&str, String); 7] = [
        ("[Content_Types].xml", parts::content_types_xml(&resources.extensions)),
        ("_rels/.rels", parts::root_rels_xml()),
        (
            "word/_rels/document.xml.rels",
            parts::document_rels_xml(&resources.extra_rels),
        ),
        ("word/styles.xml", parts::styles_xml(profile)),
        ("word/settings.xml", parts::settings_xml(profile)),
        ("word/footer1.xml", parts::page_number_footer_xml(profile, "right")),
        ("word/footer2.xml", parts::page_number_footer_xml(profile, "left")),
    ];

    for (name, content) in entries {
        zip.start_file(name, options)?;
        zip.write_all(content.as_bytes())?;
    }

    for (zip_path, bytes) in &resources.extra_files {
        zip.start_file(zip_path, options)?;
        zip.write_all(bytes)?;
    }

    zip.start_file("word/document.xml", options)?;
    zip.write_all(document_xml.as_bytes())?;
    zip.finish()?;
    Ok(())
}

fn build_document_xml(
    ir: &OfficialDocumentIR,
    profile: &RegulationProfile,
    session_dir: Option<&Path>,
    resources: &mut PackageResources,
) -> Result<String, ExportError> {
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    writer
        .write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), Some("yes"))))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let mut doc = BytesStart::new("w:document");
    for (k, v) in [
        ("xmlns:w", "http://schemas.openxmlformats.org/wordprocessingml/2006/main"),
        ("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships"),
        ("xmlns:m", "http://schemas.openxmlformats.org/officeDocument/2006/math"),
        ("xmlns:wp", "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"),
        ("xmlns:a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
        ("xmlns:pic", "http://schemas.openxmlformats.org/drawingml/2006/picture"),
        ("xmlns:mc", "http://schemas.openxmlformats.org/markup-compatibility/2006"),
        ("xmlns:wps", "http://schemas.microsoft.com/office/word/2010/wordprocessingShape"),
    ] {
        doc.push_attribute((k, v));
    }
    writer
        .write_event(Event::Start(doc))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::Start(BytesStart::new("w:body")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    for block in &ir.body_blocks {
        match block {
            BodyBlock::Text(tb) => write_text_paragraph(&mut writer, tb, profile)?,
            BodyBlock::EmbeddedTable(tbl) => {
                let raw = render_embedded_table(tbl, session_dir)?;
                writer.get_mut().write_all(raw.as_bytes())?;
            }
            BodyBlock::EmbeddedImage(img) => {
                let raw = render_embedded_image(img, session_dir, resources)?;
                writer.get_mut().write_all(raw.as_bytes())?;
            }
            BodyBlock::EmbeddedFormula(fml) => {
                let raw = render_embedded_formula(fml, session_dir)?;
                writer.get_mut().write_all(raw.as_bytes())?;
            }
            BodyBlock::RawPassthrough(raw_blk) => {
                let raw = render_raw_passthrough(raw_blk, session_dir, resources)?;
                writer.get_mut().write_all(raw.as_bytes())?;
            }
            BodyBlock::FooterStamp(_) => {
                // Movable footer stamp rendering lands in T5
            }
        }
    }

    write_sect_pr(&mut writer, profile)?;

    writer
        .write_event(Event::End(BytesEnd::new("w:body")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::End(BytesEnd::new("w:document")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let bytes = writer.into_inner().into_inner();
    String::from_utf8(bytes).map_err(|e| ExportError::Xml(e.to_string()))
}

struct ResolvedStyle {
    font: String,
    half_pt: u32,
    bold: bool,
    align: String,
    first_line_chars: u32,
    outline_lvl: Option<u8>,
}

fn resolve_block_style(role: BlockRole, profile: &RegulationProfile) -> ResolvedStyle {
    let heading_key = match role {
        BlockRole::H1 => Some("h1"),
        BlockRole::H2 => Some("h2"),
        BlockRole::H3 => Some("h3"),
        BlockRole::H4 => Some("h4"),
        _ => None,
    };
    if let Some(key) = heading_key {
        if let Some(h) = profile.heading_styles.get(key) {
            return ResolvedStyle {
                font: h.font.clone(),
                half_pt: (h.size_pt * 2.0).round() as u32,
                bold: h.bold,
                align: "both".to_string(),
                first_line_chars: h.first_line_indent_chars,
                outline_lvl: Some(h.outline_lvl),
            };
        }
    }

    let typo_key = match role {
        BlockRole::MainTitle => "main_title",
        BlockRole::DocType => "doc_type",
        BlockRole::AuthorOrg => "author_org",
        BlockRole::DocDateHeader => "doc_date_header",
        BlockRole::Addressee => "addressee",
        BlockRole::NumberedPoint => "numbered_point",
        BlockRole::DashPoint => "dash_point",
        _ => "body",
    };
    if let Some(t) = profile
        .typography
        .get(typo_key)
        .or_else(|| profile.typography.get("body"))
    {
        return ResolvedStyle {
            font: t.font.clone(),
            half_pt: (t.size_pt * 2.0).round() as u32,
            bold: t.bold,
            align: map_align(&t.align).to_string(),
            first_line_chars: t.first_line_indent_chars,
            outline_lvl: None,
        };
    }

    ResolvedStyle {
        font: "仿宋_GB2312".to_string(),
        half_pt: 32,
        bold: false,
        align: "both".to_string(),
        first_line_chars: 2,
        outline_lvl: None,
    }
}

fn map_align(align: &str) -> &'static str {
    match align {
        "center" => "center",
        "right" => "right",
        "left" => "left",
        _ => "both",
    }
}

fn write_text_paragraph(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    tb: &TextBlock,
    profile: &RegulationProfile,
) -> Result<(), ExportError> {
    let style = resolve_block_style(tb.role, profile);
    let line_twips = (profile.page.line_spacing_pt * 20.0).round() as u32;

    writer
        .write_event(Event::Start(BytesStart::new("w:p")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    writer
        .write_event(Event::Start(BytesStart::new("w:pPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let mut jc = BytesStart::new("w:jc");
    jc.push_attribute(("w:val", style.align.as_str()));
    writer
        .write_event(Event::Empty(jc))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let mut spacing = BytesStart::new("w:spacing");
    spacing.push_attribute(("w:before", "0"));
    spacing.push_attribute(("w:after", "0"));
    let line_str = line_twips.to_string();
    spacing.push_attribute(("w:line", line_str.as_str()));
    spacing.push_attribute(("w:lineRule", "exact"));
    writer
        .write_event(Event::Empty(spacing))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    if style.first_line_chars > 0 {
        let mut ind = BytesStart::new("w:ind");
        let chars_val = (style.first_line_chars * 100).to_string();
        ind.push_attribute(("w:firstLineChars", chars_val.as_str()));
        writer
            .write_event(Event::Empty(ind))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    if let Some(lvl) = style.outline_lvl {
        let mut outline = BytesStart::new("w:outlineLvl");
        let lvl_str = lvl.to_string();
        outline.push_attribute(("w:val", lvl_str.as_str()));
        writer
            .write_event(Event::Empty(outline))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    if matches!(tb.role, BlockRole::TableCaption) {
        writer
            .write_event(Event::Empty(BytesStart::new("w:keepNext")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("w:pPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let slices = split_text_by_spans(&tb.content, &tb.spans, style.bold);
    let sz_str = style.half_pt.to_string();
    for slice in slices {
        writer
            .write_event(Event::Start(BytesStart::new("w:r")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
        writer
            .write_event(Event::Start(BytesStart::new("w:rPr")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;

        let mut fonts = BytesStart::new("w:rFonts");
        fonts.push_attribute(("w:ascii", profile.latin_font.as_str()));
        fonts.push_attribute(("w:hAnsi", profile.latin_font.as_str()));
        fonts.push_attribute(("w:eastAsia", style.font.as_str()));
        fonts.push_attribute(("w:cs", profile.latin_font.as_str()));
        writer
            .write_event(Event::Empty(fonts))
            .map_err(|e| ExportError::Xml(e.to_string()))?;

        if slice.bold {
            writer
                .write_event(Event::Empty(BytesStart::new("w:b")))
                .map_err(|e| ExportError::Xml(e.to_string()))?;
        }
        if let Some(va) = slice.vert_align {
            let mut vert = BytesStart::new("w:vertAlign");
            vert.push_attribute(("w:val", va));
            writer
                .write_event(Event::Empty(vert))
                .map_err(|e| ExportError::Xml(e.to_string()))?;
        }

        let mut sz = BytesStart::new("w:sz");
        sz.push_attribute(("w:val", sz_str.as_str()));
        writer
            .write_event(Event::Empty(sz))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
        let mut sz_cs = BytesStart::new("w:szCs");
        sz_cs.push_attribute(("w:val", sz_str.as_str()));
        writer
            .write_event(Event::Empty(sz_cs))
            .map_err(|e| ExportError::Xml(e.to_string()))?;

        writer
            .write_event(Event::End(BytesEnd::new("w:rPr")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;

        let mut t = BytesStart::new("w:t");
        t.push_attribute(("xml:space", "preserve"));
        writer
            .write_event(Event::Start(t))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
        writer
            .write_event(Event::Text(BytesText::new(&slice.text)))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
        writer
            .write_event(Event::End(BytesEnd::new("w:t")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;

        writer
            .write_event(Event::End(BytesEnd::new("w:r")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("w:p")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    Ok(())
}

fn cm_to_twips(cm: f64) -> u32 {
    (cm * 566.929_133_858).round() as u32
}

fn write_sect_pr(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    profile: &RegulationProfile,
) -> Result<(), ExportError> {
    writer
        .write_event(Event::Start(BytesStart::new("w:sectPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let mut f_default = BytesStart::new("w:footerReference");
    f_default.push_attribute(("w:type", "default"));
    f_default.push_attribute(("r:id", "rId2"));
    writer
        .write_event(Event::Empty(f_default))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    if profile.page_number.mirror_odd_even_outer {
        let mut f_even = BytesStart::new("w:footerReference");
        f_even.push_attribute(("w:type", "even"));
        f_even.push_attribute(("r:id", "rId3"));
        writer
            .write_event(Event::Empty(f_even))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    let mut pg_sz = BytesStart::new("w:pgSz");
    pg_sz.push_attribute(("w:w", "11906"));
    pg_sz.push_attribute(("w:h", "16838"));
    writer
        .write_event(Event::Empty(pg_sz))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let top = cm_to_twips(profile.page.margins_cm.top).to_string();
    let bottom = cm_to_twips(profile.page.margins_cm.bottom).to_string();
    let left = cm_to_twips(profile.page.margins_cm.left).to_string();
    let right = cm_to_twips(profile.page.margins_cm.right).to_string();
    let footer = cm_to_twips(profile.page.footer_distance_cm).to_string();

    let mut pg_mar = BytesStart::new("w:pgMar");
    pg_mar.push_attribute(("w:top", top.as_str()));
    pg_mar.push_attribute(("w:right", right.as_str()));
    pg_mar.push_attribute(("w:bottom", bottom.as_str()));
    pg_mar.push_attribute(("w:left", left.as_str()));
    pg_mar.push_attribute(("w:header", "851"));
    pg_mar.push_attribute(("w:footer", footer.as_str()));
    pg_mar.push_attribute(("w:gutter", "0"));
    writer
        .write_event(Event::Empty(pg_mar))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    writer
        .write_event(Event::End(BytesEnd::new("w:sectPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    Ok(())
}
