use crate::ingest::compute_text_stream_fingerprint;
use crate::ir::{
    AttachmentItem, BodyBlock, LandscapePageNumberMode, OfficialDocumentIR, PageOrientation,
    SourceFingerprint,
};
use crate::ooxml::elements::{ExtraRel, PackageResources};
use crate::profile::RegulationProfile;
use crate::review::{
    expected_fingerprint_for_export, footer_stamp_rendered_lines, header_block_rendered_lines,
};
use quick_xml::events::Event;
use quick_xml::Reader;
use sha2::{Digest, Sha256};
use std::path::Path;

const PORTRAIT_MAX_EMU: u64 = 5_616_000;
const LANDSCAPE_MAX_EMU: u64 = 8_280_000;

#[derive(Debug, Clone)]
pub struct PreparedImage {
    pub bytes: Vec<u8>,
    pub ext: String,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub enum PreparedAttachmentContent {
    NativeWordTable {
        table_xml: String,
        cell_texts: Vec<String>,
    },
    Images(Vec<PreparedImage>),
}

#[derive(Debug, Clone)]
pub struct PreparedAttachment {
    pub order_index: u32,
    pub title: String,
    pub landscape: bool,
    pub use_rotated_90_margin: bool,
    pub content: PreparedAttachmentContent,
}

/// 解析附件最终方向与横向页码模式（遵守 Profile 默认或单项覆盖）
pub fn resolve_attachment_layout(
    item: &AttachmentItem,
    profile: &RegulationProfile,
) -> (bool, bool) {
    let landscape = match item.orientation {
        PageOrientation::Landscape => true,
        PageOrientation::Portrait => false,
        PageOrientation::Auto => item.excel_meta.as_ref().is_some_and(|m| m.max_cols > 6),
    };
    let use_rotated_90_margin = if !landscape {
        false
    } else {
        match item.landscape_page_number_mode {
            LandscapePageNumberMode::GbtRotated90Margin => true,
            LandscapePageNumberMode::StandardBottomOuter => false,
            LandscapePageNumberMode::ProfileDefault => {
                profile.landscape_page_number_mode == "gbt_rotated_90_margin"
            }
        }
    };
    (landscape, use_rotated_90_margin)
}

pub fn render_attachment_image_xml(
    img: &PreparedImage,
    landscape: bool,
    resources: &mut PackageResources,
) -> String {
    resources.register_extension(&img.ext);
    let img_idx = resources.alloc_img_id();
    let media_target = format!("media/att_img_{img_idx}.{}", img.ext);
    let rid = resources.alloc_rid();

    resources
        .extra_files
        .push((format!("word/{media_target}"), img.bytes.clone()));
    resources.extra_rels.push(ExtraRel {
        id: rid.clone(),
        rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image"
            .to_string(),
        target: media_target,
        target_mode: None,
    });

    let cx = if landscape {
        LANDSCAPE_MAX_EMU
    } else {
        PORTRAIT_MAX_EMU
    };
    let cy = (cx * 3) / 4;

    format!(
        r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{img_idx}" name="AttachmentImage {img_idx}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{img_idx}" name="att_img_{img_idx}.{ext}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
        ext = img.ext
    )
}

pub fn attachment_heading_text(att: &PreparedAttachment) -> String {
    format!("附件{}：{}", att.order_index, att.title)
}

/// 计算包含合并附件后的阶段 6.5 预期指纹及需从媒体多重集排除的新增附件图片哈希
pub fn compute_expected_fingerprint_with_attachments(
    ir: &OfficialDocumentIR,
    session_dir: Option<&Path>,
    attachments: &[PreparedAttachment],
) -> (SourceFingerprint, Vec<String>) {
    if attachments.is_empty() {
        return (expected_fingerprint_for_export(ir), Vec::new());
    }

    let mut text_paragraphs = header_block_rendered_lines(&ir.header_block);
    for b in &ir.body_blocks {
        match b {
            BodyBlock::Text(tb) => text_paragraphs.push(tb.content.clone()),
            BodyBlock::FooterStamp(fs) => text_paragraphs.extend(footer_stamp_rendered_lines(fs)),
            _ => {}
        }
    }

    let mut extra_table_count = 0usize;
    let mut extra_table_cells: Vec<String> = Vec::new();
    let mut new_img_hashes: Vec<String> = Vec::new();

    for att in attachments {
        text_paragraphs.push(attachment_heading_text(att));
        match &att.content {
            PreparedAttachmentContent::NativeWordTable { cell_texts, .. } => {
                extra_table_count += 1;
                extra_table_cells.extend(cell_texts.iter().cloned());
            }
            PreparedAttachmentContent::Images(imgs) => {
                for im in imgs {
                    new_img_hashes.push(im.sha256.clone());
                }
            }
        }
    }

    let (visible_char_sha256, visible_char_count) =
        compute_text_stream_fingerprint(&text_paragraphs);
    let mut expected = ir.source_fingerprint.clone();
    expected.visible_char_sha256 = visible_char_sha256;
    expected.visible_char_count = visible_char_count;

    if extra_table_count > 0 {
        let mut all_cells = extract_source_table_cells(ir, session_dir);
        all_cells.extend(extra_table_cells);
        expected.table_count += extra_table_count;
        expected.table_cell_text_sha256 =
            hex::encode(Sha256::digest(all_cells.join("\n").as_bytes()));
    }

    (expected, new_img_hashes)
}

fn extract_source_table_cells(ir: &OfficialDocumentIR, session_dir: Option<&Path>) -> Vec<String> {
    let Some(base) = session_dir else {
        return Vec::new();
    };
    let mut cells = Vec::new();
    for b in &ir.body_blocks {
        if let BodyBlock::EmbeddedTable(tbl) = b {
            if let Ok(xml) = std::fs::read_to_string(base.join(&tbl.fragment_path)) {
                collect_table_cells_from_xml(&xml, &mut cells);
            }
        }
    }
    cells
}

fn collect_table_cells_from_xml(xml: &str, out: &mut Vec<String>) {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut in_cell = false;
    let mut in_t = false;
    let mut buf = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                let loc = name.as_ref().rsplit(|&b| b == b':').next().unwrap_or(b"");
                if loc == b"tc" {
                    in_cell = true;
                    buf.clear();
                } else if loc == b"t" && in_cell {
                    in_t = true;
                }
            }
            Ok(Event::Text(e)) if in_cell && in_t => {
                if let Ok(t) = e.unescape() {
                    buf.push_str(&t);
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                let loc = name.as_ref().rsplit(|&b| b == b':').next().unwrap_or(b"");
                if loc == b"t" {
                    in_t = false;
                } else if loc == b"tc" && in_cell {
                    out.push(std::mem::take(&mut buf));
                    in_cell = false;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
}
