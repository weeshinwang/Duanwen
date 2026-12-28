pub mod attachments_render;
pub mod elements;
mod parts;

use crate::integrity::{verify_exported_docx, IntegrityReport, IntegrityViolation};
use crate::ir::{BlockRole, BodyBlock, FooterStampBlock, HeaderBlock, OfficialDocumentIR, TextBlock};
use crate::ooxml::attachments_render::{
    attachment_heading_text, compute_expected_fingerprint_with_attachments,
    render_attachment_image_xml, PreparedAttachment, PreparedAttachmentContent,
};
use crate::ooxml::elements::{
    render_embedded_formula, render_embedded_image, render_embedded_table, render_raw_passthrough,
    split_text_by_spans, ExtraRel, PackageResources,
};
use crate::profile::{get_builtin_profile, ProfileError, RegulationProfile};
use crate::review::{footer_stamp_rendered_lines, header_block_rendered_lines};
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

pub fn export_docx_guarded_with_session(
    ir: &OfficialDocumentIR,
    session_dir: Option<&Path>,
    output_path: &Path,
) -> Result<IntegrityReport, ExportError> {
    let profile = get_builtin_profile(&ir.profile_id)?;
    export_docx_guarded_with_profile(ir, &profile, session_dir, output_path)
}

/// 阶段 6 + 阶段 6.5 原子导出（支持自定义 Profile）：先写临时文件，校验通过后才原子替换目标路径
pub fn export_docx_guarded_with_profile(
    ir: &OfficialDocumentIR,
    profile: &RegulationProfile,
    session_dir: Option<&Path>,
    output_path: &Path,
) -> Result<IntegrityReport, ExportError> {
    export_docx_guarded_with_attachments(ir, profile, session_dir, &[], output_path)
}

/// 支持合并模式附件分节（含横向 90° 页码框）的阶段 6 + 6.5 原子导出
pub fn export_docx_guarded_with_attachments(
    ir: &OfficialDocumentIR,
    profile: &RegulationProfile,
    session_dir: Option<&Path>,
    attachments: &[PreparedAttachment],
    output_path: &Path,
) -> Result<IntegrityReport, ExportError> {
    let parent_dir = output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent_dir)?;

    let temp_path = parent_dir.join(format!(".duanwen_tmp_{}.docx", Uuid::new_v4()));
    let write_res = write_docx_file_with_attachments(ir, profile, session_dir, attachments, &temp_path);
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err);
    }

    let (expected, new_img_hashes) =
        compute_expected_fingerprint_with_attachments(ir, session_dir, attachments);
    match verify_exported_docx(&expected, &temp_path, &new_img_hashes) {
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
    write_docx_file_with_attachments(ir, profile, session_dir, &[], dest_path)
}

pub fn write_docx_file_with_attachments(
    ir: &OfficialDocumentIR,
    profile: &RegulationProfile,
    session_dir: Option<&Path>,
    attachments: &[PreparedAttachment],
    dest_path: &Path,
) -> Result<(), ExportError> {
    let include_numbering = ir.export_options.emit_native_numbering;
    let mut resources = PackageResources::new(if include_numbering { 6 } else { 5 });

    let mut extra_footer_parts = Vec::new();
    let mut rotated_rids: Option<(String, String)> = None;
    if attachments.iter().any(|a| a.landscape && a.use_rotated_90_margin) {
        let odd_rid = resources.alloc_rid();
        let even_rid = resources.alloc_rid();
        resources.extra_files.push((
            "word/footer_land_odd.xml".to_string(),
            parts::rotated_90_landscape_footer_xml(profile, false).into_bytes(),
        ));
        resources.extra_files.push((
            "word/footer_land_even.xml".to_string(),
            parts::rotated_90_landscape_footer_xml(profile, true).into_bytes(),
        ));
        resources.extra_rels.push(ExtraRel {
            id: odd_rid.clone(),
            rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer"
                .to_string(),
            target: "footer_land_odd.xml".to_string(),
            target_mode: None,
        });
        resources.extra_rels.push(ExtraRel {
            id: even_rid.clone(),
            rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer"
                .to_string(),
            target: "footer_land_even.xml".to_string(),
            target_mode: None,
        });
        extra_footer_parts.push("word/footer_land_odd.xml".to_string());
        extra_footer_parts.push("word/footer_land_even.xml".to_string());
        rotated_rids = Some((odd_rid, even_rid));
    }

    let (document_xml, section_count) = build_document_xml(
        ir,
        profile,
        session_dir,
        attachments,
        rotated_rids.as_ref(),
        &mut resources,
    )?;

    let file = File::create(dest_path)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let entries: [(&str, String); 7] = [
        (
            "[Content_Types].xml",
            parts::content_types_xml(&resources.extensions, include_numbering, &extra_footer_parts),
        ),
        ("_rels/.rels", parts::root_rels_xml()),
        (
            "word/_rels/document.xml.rels",
            parts::document_rels_xml(&resources.extra_rels, include_numbering),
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
    if include_numbering {
        zip.start_file("word/numbering.xml", options)?;
        zip.write_all(parts::numbering_xml(section_count).as_bytes())?;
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
    attachments: &[PreparedAttachment],
    rotated_rids: Option<&(String, String)>,
    resources: &mut PackageResources,
) -> Result<(String, u32), ExportError> {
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

    write_header_block(&mut writer, &ir.header_block, profile)?;

    let total_blocks = ir.body_blocks.len();
    let mut active_num_id: u32 = 1;
    let mut num_counters: [u32; 4] = [0; 4];
    let mut in_toc_zone = false;
    for (idx, block) in ir.body_blocks.iter().enumerate() {
        let prev_text = idx.checked_sub(1).and_then(|pi| match ir.body_blocks.get(pi) {
            Some(BodyBlock::Text(ptb)) => Some((ptb.role, ptb.content.as_str())),
            _ => None,
        });
        let next_text = ir.body_blocks.get(idx + 1).and_then(|b| match b {
            BodyBlock::Text(ntb) => Some((ntb.role, ntb.content.as_str())),
            _ => None,
        });
        match block {
            BodyBlock::Text(tb) => {
                let is_toc_entry = in_toc_zone && tb.role == BlockRole::Body;
                if tb.role == BlockRole::DocType
                    && profile.profile_id == crate::profile::REGULATION_PROFILE_ID
                    && crate::classifier::is_toc_heading(&tb.content)
                {
                    in_toc_zone = true;
                } else if !is_toc_entry {
                    in_toc_zone = false;
                }
                write_text_paragraph(
                    &mut writer,
                    tb,
                    prev_text,
                    next_text,
                    profile,
                    ir.export_options.emit_native_numbering,
                    active_num_id,
                    &mut num_counters,
                    is_toc_entry,
                )?
            }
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
            BodyBlock::FooterStamp(fs) => {
                let has_following_blocks = idx + 1 < total_blocks;
                write_footer_stamp(&mut writer, fs, profile, has_following_blocks)?;
                if fs.enabled && fs.insert_section_break_after && has_following_blocks {
                    active_num_id += 1;
                    num_counters = [0; 4];
                }
            }
        }
    }

    if attachments.is_empty() {
        write_sect_pr(&mut writer, profile, false, false, None)?;
    } else {
        // 结束正文纵向节并强制下一页分节进入附件
        write_inline_section_break(&mut writer, profile, false, None)?;

        let att_count = attachments.len();
        for (att_idx, att) in attachments.iter().enumerate() {
            let heading = attachment_heading_text(att);
            write_simple_styled_para(
                &mut writer,
                &heading,
                "left",
                "黑体",
                &profile.latin_font,
                "32",
                None,
                None,
                None,
            )?;

            match &att.content {
                PreparedAttachmentContent::NativeWordTable { table_xml, .. } => {
                    writer.get_mut().write_all(table_xml.as_bytes())?;
                }
                PreparedAttachmentContent::Images(imgs) => {
                    for img in imgs {
                        let raw = render_attachment_image_xml(img, att.landscape, resources);
                        writer.get_mut().write_all(raw.as_bytes())?;
                    }
                }
            }

            let footer_override = if att.landscape && att.use_rotated_90_margin {
                rotated_rids
            } else {
                None
            };
            let is_last = att_idx + 1 == att_count;
            if is_last {
                write_sect_pr(&mut writer, profile, true, att.landscape, footer_override)?;
            } else {
                write_inline_section_break(&mut writer, profile, att.landscape, footer_override)?;
            }
        }
    }

    writer
        .write_event(Event::End(BytesEnd::new("w:body")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::End(BytesEnd::new("w:document")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let bytes = writer.into_inner().into_inner();
    let xml = String::from_utf8(bytes).map_err(|e| ExportError::Xml(e.to_string()))?;
    Ok((xml, active_num_id))
}

fn write_header_block(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    header: &HeaderBlock,
    profile: &RegulationProfile,
) -> Result<(), ExportError> {
    let lines = header_block_rendered_lines(header);
    if lines.is_empty() {
        return Ok(());
    }
    let banner = header.issuing_org_banner.as_deref().map(str::trim);
    let last_idx = lines.len() - 1;
    for (idx, line) in lines.iter().enumerate() {
        let is_banner = banner.is_some_and(|b| !b.is_empty() && b == line.as_str());
        let align = if is_banner || idx == last_idx { "center" } else { "left" };
        let font = if is_banner { "方正小标宋简体" } else { "仿宋_GB2312" };
        let half_pt = if is_banner { "72" } else { "32" };
        let color = if is_banner { Some("B91C1C") } else { None };
        let bottom_border = if idx == last_idx {
            Some(("single", "18", "B91C1C"))
        } else {
            None
        };
        write_simple_styled_para(
            writer,
            line,
            align,
            font,
            &profile.latin_font,
            half_pt,
            color,
            None,
            bottom_border,
        )?;
    }
    Ok(())
}

fn write_footer_stamp(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    footer: &FooterStampBlock,
    profile: &RegulationProfile,
    has_following_blocks: bool,
) -> Result<(), ExportError> {
    let lines = footer_stamp_rendered_lines(footer);
    if lines.is_empty() {
        return Ok(());
    }
    let last_idx = lines.len() - 1;
    for (idx, line) in lines.iter().enumerate() {
        let top_border = if idx == 0 {
            Some(("single", "12", "000000"))
        } else {
            Some(("single", "6", "000000"))
        };
        let bottom_border = if idx == last_idx {
            Some(("single", "12", "000000"))
        } else {
            None
        };
        write_simple_styled_para(
            writer,
            line,
            "both",
            "仿宋_GB2312",
            &profile.latin_font,
            "28",
            None,
            top_border,
            bottom_border,
        )?;
    }

    if footer.insert_section_break_after && has_following_blocks {
        write_inline_section_break(writer, profile, false, None)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_simple_styled_para(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    text: &str,
    align: &str,
    cjk_font: &str,
    latin_font: &str,
    half_pt: &str,
    color_hex: Option<&str>,
    top_border: Option<(&str, &str, &str)>,
    bottom_border: Option<(&str, &str, &str)>,
) -> Result<(), ExportError> {
    writer
        .write_event(Event::Start(BytesStart::new("w:p")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::Start(BytesStart::new("w:pPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let mut jc = BytesStart::new("w:jc");
    jc.push_attribute(("w:val", align));
    writer
        .write_event(Event::Empty(jc))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    if top_border.is_some() || bottom_border.is_some() {
        writer
            .write_event(Event::Start(BytesStart::new("w:pBdr")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
        if let Some((val, sz, col)) = top_border {
            let mut b = BytesStart::new("w:top");
            b.push_attribute(("w:val", val));
            b.push_attribute(("w:sz", sz));
            b.push_attribute(("w:space", "4"));
            b.push_attribute(("w:color", col));
            writer
                .write_event(Event::Empty(b))
                .map_err(|e| ExportError::Xml(e.to_string()))?;
        }
        if let Some((val, sz, col)) = bottom_border {
            let mut b = BytesStart::new("w:bottom");
            b.push_attribute(("w:val", val));
            b.push_attribute(("w:sz", sz));
            b.push_attribute(("w:space", "4"));
            b.push_attribute(("w:color", col));
            writer
                .write_event(Event::Empty(b))
                .map_err(|e| ExportError::Xml(e.to_string()))?;
        }
        writer
            .write_event(Event::End(BytesEnd::new("w:pBdr")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("w:pPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    writer
        .write_event(Event::Start(BytesStart::new("w:r")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::Start(BytesStart::new("w:rPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let mut fonts = BytesStart::new("w:rFonts");
    fonts.push_attribute(("w:ascii", latin_font));
    fonts.push_attribute(("w:hAnsi", latin_font));
    fonts.push_attribute(("w:eastAsia", cjk_font));
    fonts.push_attribute(("w:cs", latin_font));
    writer
        .write_event(Event::Empty(fonts))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    if let Some(hex) = color_hex {
        let mut c = BytesStart::new("w:color");
        c.push_attribute(("w:val", hex));
        writer
            .write_event(Event::Empty(c))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    let mut sz = BytesStart::new("w:sz");
    sz.push_attribute(("w:val", half_pt));
    writer
        .write_event(Event::Empty(sz))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    let mut sz_cs = BytesStart::new("w:szCs");
    sz_cs.push_attribute(("w:val", half_pt));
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
        .write_event(Event::Text(BytesText::new(text)))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::End(BytesEnd::new("w:t")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    writer
        .write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::End(BytesEnd::new("w:p")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    Ok(())
}

struct ResolvedStyle {
    font: String,
    half_pt: u32,
    bold: bool,
    align: String,
    first_line_chars: u32,
    outline_lvl: Option<u8>,
    space_before_lines: f64,
    space_after_lines: f64,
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
                align: h
                    .align
                    .as_deref()
                    .map(map_align)
                    .unwrap_or("both")
                    .to_string(),
                first_line_chars: h.first_line_indent_chars,
                outline_lvl: h.outline_lvl,
                space_before_lines: h.space_before_lines.unwrap_or(0.0),
                space_after_lines: h.space_after_lines.unwrap_or(0.0),
            };
        }
    }

    let typo_key = match role {
        BlockRole::MainTitle => "main_title",
        BlockRole::Subtitle => "subtitle",
        BlockRole::DocType => "doc_type",
        BlockRole::AuthorOrg => "author_org",
        BlockRole::DocDateHeader => "doc_date_header",
        BlockRole::Addressee => "addressee",
        BlockRole::SignatureOrg => "signature_org",
        BlockRole::SignatureDate => "signature_date",
        BlockRole::FigureCaption => "figure_caption",
        BlockRole::TableCaption => "table_caption",
        BlockRole::AttachmentList => "attachment_list",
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
            space_before_lines: 0.0,
            space_after_lines: 0.0,
        };
    }

    ResolvedStyle {
        font: "仿宋_GB2312".to_string(),
        half_pt: 32,
        bold: false,
        align: "both".to_string(),
        first_line_chars: 2,
        outline_lvl: None,
        space_before_lines: 0.0,
        space_after_lines: 0.0,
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

fn is_header_zone_role(role: BlockRole) -> bool {
    matches!(
        role,
        BlockRole::MainTitle
            | BlockRole::Subtitle
            | BlockRole::AuthorOrg
            | BlockRole::DocDateHeader
    )
}

fn visual_char_width(s: &str) -> f64 {
    s.chars()
        .map(|c| if c.is_ascii() { 0.5 } else { 1.0 })
        .sum()
}

/// GB/T 9704-2012 §7.3.5.1：成文日期右空四字，发文机关署名以成文日期为准居中编排（长机关名保底右空二字）
fn compute_signature_right_chars(
    role: BlockRole,
    content: &str,
    prev_text: Option<(BlockRole, &str)>,
    next_text: Option<(BlockRole, &str)>,
) -> Option<f64> {
    match role {
        BlockRole::SignatureOrg => {
            if let Some((BlockRole::SignatureDate, date_str)) = next_text {
                let org_w = visual_char_width(content);
                let date_w = visual_char_width(date_str);
                let org_right = (4.0 + (date_w - org_w) / 2.0).max(2.0);
                Some(org_right)
            } else {
                Some(4.0)
            }
        }
        BlockRole::SignatureDate => {
            if let Some((BlockRole::SignatureOrg, org_str)) = prev_text {
                let org_w = visual_char_width(org_str);
                let date_w = visual_char_width(content);
                let raw_org_right = 4.0 + (date_w - org_w) / 2.0;
                if raw_org_right < 2.0 {
                    Some((2.0 + (org_w - date_w) / 2.0).max(2.0))
                } else {
                    Some(4.0)
                }
            } else {
                Some(4.0)
            }
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn write_text_paragraph(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    tb: &TextBlock,
    prev_text: Option<(BlockRole, &str)>,
    next_text: Option<(BlockRole, &str)>,
    profile: &RegulationProfile,
    emit_native_numbering: bool,
    active_num_id: u32,
    num_counters: &mut [u32; 4],
    is_toc_entry: bool,
) -> Result<(), ExportError> {
    let is_regulation = profile.profile_id == crate::profile::REGULATION_PROFILE_ID;
    let mut style = resolve_block_style(tb.role, profile);

    // 制度目录条目：章顶格、节缩进 2 字，仿宋_GB2312 三号，条目不空行
    if is_regulation && is_toc_entry {
        style.font = "仿宋_GB2312".to_string();
        style.align = "left".to_string();
        style.first_line_chars = if crate::classifier::parse_section_marker(&tb.content).is_some() {
            2
        } else {
            0
        };
        style.space_before_lines = 0.0;
        style.space_after_lines = 0.0;
    }

    let line_twips = (profile.page.line_spacing_pt * 20.0).round() as u32;
    let prev_role = prev_text.map(|(r, _)| r);
    let next_role = next_text.map(|(r, _)| r);

    let mut before_twips = (style.space_before_lines * line_twips as f64).round() as u32;
    // 落款区与前文正文之间空一行（不插空字符，以段前距实现）
    if matches!(tb.role, BlockRole::SignatureOrg | BlockRole::SignatureDate)
        && !matches!(prev_role, Some(BlockRole::SignatureOrg | BlockRole::SignatureDate))
    {
        before_twips = before_twips.max(line_twips);
    }
    // 制度编写规范：附件说明位于正文下空一行
    if is_regulation
        && tb.role == BlockRole::AttachmentList
        && prev_role != Some(BlockRole::AttachmentList)
    {
        before_twips = before_twips.max(line_twips);
    }

    let mut after_twips = (style.space_after_lines * line_twips as f64).round() as u32;
    // 严格遵守文头空一行规范（不插入空段落字符，以段后距实现）：
    // 1) 文种/“目录”二字下方空一行；2) 文头区最后一行（题注/日期/署名/副标题/主标题）与正文间空一行
    if tb.role == BlockRole::DocType {
        after_twips = after_twips.max(line_twips);
    } else if is_header_zone_role(tb.role)
        && next_role.is_some_and(|nr| !is_header_zone_role(nr))
    {
        after_twips = after_twips.max(line_twips);
    }

    // Optional native w:numPr ONLY when next sequence matches original marker (strictly zero mutation!)
    let (native_ilvl, render_text) = if emit_native_numbering {
        if let (Some(lvl), Some(num)) = (style.outline_lvl, tb.numbering.as_ref()) {
            let l = lvl as usize;
            let expected_seq = num_counters[l] + 1;
            if l < 4 && num.sequence_index == Some(expected_seq) {
                if let Some(stripped) = tb.content.strip_prefix(&num.marker) {
                    num_counters[l] = expected_seq;
                    (Some(lvl), stripped)
                } else {
                    (None, tb.content.as_str())
                }
            } else {
                (None, tb.content.as_str())
            }
        } else {
            (None, tb.content.as_str())
        }
    } else {
        (None, tb.content.as_str())
    };

    writer
        .write_event(Event::Start(BytesStart::new("w:p")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    writer
        .write_event(Event::Start(BytesStart::new("w:pPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    if let Some(lvl) = native_ilvl {
        writer
            .write_event(Event::Start(BytesStart::new("w:numPr")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
        let mut ilvl_el = BytesStart::new("w:ilvl");
        let lvl_str = lvl.to_string();
        ilvl_el.push_attribute(("w:val", lvl_str.as_str()));
        writer
            .write_event(Event::Empty(ilvl_el))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
        let mut num_id = BytesStart::new("w:numId");
        let num_id_str = active_num_id.to_string();
        num_id.push_attribute(("w:val", num_id_str.as_str()));
        writer
            .write_event(Event::Empty(num_id))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
        writer
            .write_event(Event::End(BytesEnd::new("w:numPr")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    let mut jc = BytesStart::new("w:jc");
    jc.push_attribute(("w:val", style.align.as_str()));
    writer
        .write_event(Event::Empty(jc))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let mut spacing = BytesStart::new("w:spacing");
    let before_str = before_twips.to_string();
    spacing.push_attribute(("w:before", before_str.as_str()));
    let after_str = after_twips.to_string();
    spacing.push_attribute(("w:after", after_str.as_str()));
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
    } else if let Some(right_c) =
        compute_signature_right_chars(tb.role, &tb.content, prev_text, next_text)
    {
        let right_twips = (right_c * 320.0).round() as u32;
        let right_chars = (right_c * 100.0).round() as u32;
        let right_twips_str = right_twips.to_string();
        let right_chars_str = right_chars.to_string();
        let mut ind = BytesStart::new("w:ind");
        ind.push_attribute(("w:right", right_twips_str.as_str()));
        ind.push_attribute(("w:rightChars", right_chars_str.as_str()));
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

    // 防止标题孤行与表题跨页分离（与下段同页）；制度模式下项（H3）/目（H4）为正文条款不强制 keepNext
    let keep_next = if is_regulation {
        matches!(
            tb.role,
            BlockRole::DocType
                | BlockRole::MainTitle
                | BlockRole::Subtitle
                | BlockRole::AuthorOrg
                | BlockRole::H1
                | BlockRole::H2
                | BlockRole::TableCaption
        )
    } else {
        matches!(
            tb.role,
            BlockRole::DocType
                | BlockRole::MainTitle
                | BlockRole::Subtitle
                | BlockRole::AuthorOrg
                | BlockRole::H1
                | BlockRole::H2
                | BlockRole::H3
                | BlockRole::H4
                | BlockRole::TableCaption
        )
    };
    if keep_next {
        writer
            .write_event(Event::Empty(BytesStart::new("w:keepNext")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("w:pPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let spans_for_render = if native_ilvl.is_some() { &[][..] } else { &tb.spans[..] };
    let sz_str = style.half_pt.to_string();
    let force_black = is_regulation;

    // 制度编写规范：条号“第X条”使用黑体，条文正文使用仿宋_GB2312（零字符增删，仅切分 Run 字体）
    let article_prefix_len = if is_regulation && tb.role == BlockRole::NumberedPoint {
        crate::classifier::parse_article_marker(render_text).map(|(m, _)| m.len())
    } else {
        None
    };

    if let Some(prefix_bytes) = article_prefix_len {
        let prefix_str = &render_text[..prefix_bytes];
        let prefix_chars = prefix_str.chars().count();
        let rest_str = &render_text[prefix_bytes..];

        write_styled_run(
            writer,
            prefix_str,
            "黑体",
            profile.latin_font.as_str(),
            sz_str.as_str(),
            false,
            None,
            force_black,
        )?;

        if !rest_str.is_empty() {
            let shifted_spans: Vec<crate::ir::InlineSpan> = spans_for_render
                .iter()
                .filter_map(|sp| {
                    if sp.end <= prefix_chars {
                        None
                    } else {
                        Some(crate::ir::InlineSpan {
                            start: sp.start.saturating_sub(prefix_chars),
                            end: sp.end.saturating_sub(prefix_chars),
                            kind: sp.kind.clone(),
                        })
                    }
                })
                .collect();
            let slices = split_text_by_spans(rest_str, &shifted_spans, style.bold);
            for slice in slices {
                write_styled_run(
                    writer,
                    &slice.text,
                    style.font.as_str(),
                    profile.latin_font.as_str(),
                    sz_str.as_str(),
                    slice.bold,
                    slice.vert_align,
                    force_black,
                )?;
            }
        }
    } else {
        let slices = split_text_by_spans(render_text, spans_for_render, style.bold);
        for slice in slices {
            write_styled_run(
                writer,
                &slice.text,
                style.font.as_str(),
                profile.latin_font.as_str(),
                sz_str.as_str(),
                slice.bold,
                slice.vert_align,
                force_black,
            )?;
        }
    }

    writer
        .write_event(Event::End(BytesEnd::new("w:p")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_styled_run(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    text: &str,
    cjk_font: &str,
    latin_font: &str,
    sz_str: &str,
    bold: bool,
    vert_align: Option<&str>,
    force_black: bool,
) -> Result<(), ExportError> {
    writer
        .write_event(Event::Start(BytesStart::new("w:r")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::Start(BytesStart::new("w:rPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let mut fonts = BytesStart::new("w:rFonts");
    fonts.push_attribute(("w:ascii", latin_font));
    fonts.push_attribute(("w:hAnsi", latin_font));
    fonts.push_attribute(("w:eastAsia", cjk_font));
    fonts.push_attribute(("w:cs", latin_font));
    writer
        .write_event(Event::Empty(fonts))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    if force_black {
        let mut color = BytesStart::new("w:color");
        color.push_attribute(("w:val", "000000"));
        writer
            .write_event(Event::Empty(color))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    if bold {
        writer
            .write_event(Event::Empty(BytesStart::new("w:b")))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }
    if let Some(va) = vert_align {
        let mut vert = BytesStart::new("w:vertAlign");
        vert.push_attribute(("w:val", va));
        writer
            .write_event(Event::Empty(vert))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    let mut sz = BytesStart::new("w:sz");
    sz.push_attribute(("w:val", sz_str));
    writer
        .write_event(Event::Empty(sz))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    let mut sz_cs = BytesStart::new("w:szCs");
    sz_cs.push_attribute(("w:val", sz_str));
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
        .write_event(Event::Text(BytesText::new(text)))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::End(BytesEnd::new("w:t")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    writer
        .write_event(Event::End(BytesEnd::new("w:r")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    Ok(())
}

fn cm_to_twips(cm: f64) -> u32 {
    (cm * 566.929_133_858).round() as u32
}

fn write_inline_section_break(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    profile: &RegulationProfile,
    landscape: bool,
    rotated_footer_rids: Option<&(String, String)>,
) -> Result<(), ExportError> {
    writer
        .write_event(Event::Start(BytesStart::new("w:p")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::Start(BytesStart::new("w:pPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    write_sect_pr(writer, profile, true, landscape, rotated_footer_rids)?;
    writer
        .write_event(Event::End(BytesEnd::new("w:pPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    writer
        .write_event(Event::End(BytesEnd::new("w:p")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    Ok(())
}

fn write_sect_pr(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    profile: &RegulationProfile,
    is_next_page_break: bool,
    landscape: bool,
    rotated_footer_rids: Option<&(String, String)>,
) -> Result<(), ExportError> {
    writer
        .write_event(Event::Start(BytesStart::new("w:sectPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let (odd_rid, even_rid) = match rotated_footer_rids {
        Some((odd, even)) => (odd.as_str(), even.as_str()),
        None => ("rId2", "rId3"),
    };

    let mut f_default = BytesStart::new("w:footerReference");
    f_default.push_attribute(("w:type", "default"));
    f_default.push_attribute(("r:id", odd_rid));
    writer
        .write_event(Event::Empty(f_default))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    if profile.page_number.mirror_odd_even_outer {
        let mut f_even = BytesStart::new("w:footerReference");
        f_even.push_attribute(("w:type", "even"));
        f_even.push_attribute(("r:id", even_rid));
        writer
            .write_event(Event::Empty(f_even))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    if is_next_page_break {
        let mut typ = BytesStart::new("w:type");
        typ.push_attribute(("w:val", "nextPage"));
        writer
            .write_event(Event::Empty(typ))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    let mut pg_sz = BytesStart::new("w:pgSz");
    if landscape {
        pg_sz.push_attribute(("w:w", "16838"));
        pg_sz.push_attribute(("w:h", "11906"));
        pg_sz.push_attribute(("w:orient", "landscape"));
    } else {
        pg_sz.push_attribute(("w:w", "11906"));
        pg_sz.push_attribute(("w:h", "16838"));
    }
    writer
        .write_event(Event::Empty(pg_sz))
        .map_err(|e| ExportError::Xml(e.to_string()))?;

    let (top_cm, bottom_cm, left_cm, right_cm) = if landscape {
        (
            profile.page.margins_cm.left,
            profile.page.margins_cm.right,
            profile.page.margins_cm.bottom,
            profile.page.margins_cm.top,
        )
    } else {
        (
            profile.page.margins_cm.top,
            profile.page.margins_cm.bottom,
            profile.page.margins_cm.left,
            profile.page.margins_cm.right,
        )
    };
    let top = cm_to_twips(top_cm).to_string();
    let bottom = cm_to_twips(bottom_cm).to_string();
    let left = cm_to_twips(left_cm).to_string();
    let right = cm_to_twips(right_cm).to_string();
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

    if profile.page.layout_grid_mode == "strictDocGrid" {
        let pitch = (profile.page.line_spacing_pt * 20.0).round() as u32;
        let pitch_str = pitch.to_string();
        let mut grid = BytesStart::new("w:docGrid");
        grid.push_attribute(("w:type", "linesAndChars"));
        grid.push_attribute(("w:linePitch", pitch_str.as_str()));
        grid.push_attribute(("w:charSpace", "0"));
        writer
            .write_event(Event::Empty(grid))
            .map_err(|e| ExportError::Xml(e.to_string()))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("w:sectPr")))
        .map_err(|e| ExportError::Xml(e.to_string()))?;
    Ok(())
}
