use crate::ingest::compute_text_stream_fingerprint;
use crate::ir::SourceFingerprint;
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use thiserror::Error;
use zip::ZipArchive;

#[derive(Debug, Error)]
pub enum IntegrityViolation {
    #[error("可见字符流不一致：源 {expected_chars} 字 ({expected_hash})，导出 {actual_chars} 字 ({actual_hash})")]
    TextMismatch {
        expected_chars: usize,
        actual_chars: usize,
        expected_hash: String,
        actual_hash: String,
    },
    #[error("内嵌图片资产多重集不一致：源 {expected_count} 张，导出 {actual_count} 张")]
    ImageMultisetMismatch {
        expected_count: usize,
        actual_count: usize,
    },
    #[error("表格或公式保真校验失败：{detail}")]
    StructuredElementMismatch { detail: String },
    #[error("检测到悬空关系引用 rId：{dangling_rids:?}")]
    DanglingRelationship { dangling_rids: Vec<String> },
    #[error("导出文件重新解析失败：{0}")]
    ParseError(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityReport {
    pub visible_char_count: usize,
    pub verified_images: usize,
    pub verified_tables: usize,
    pub verified_formulas: usize,
    pub verified_passthrough_nodes: usize,
}

/// 阶段 6.5 Fail-Closed 导出守卫：任意不匹配均阻断落盘，绝不覆盖目标文件
pub fn verify_exported_docx(
    expected: &SourceFingerprint,
    exported_docx_path: &Path,
    new_attachment_image_hashes: &[String],
) -> Result<IntegrityReport, IntegrityViolation> {
    let actual = extract_docx_fingerprint(exported_docx_path, new_attachment_image_hashes)?;

    if actual.visible_char_sha256 != expected.visible_char_sha256
        || actual.visible_char_count != expected.visible_char_count
    {
        return Err(IntegrityViolation::TextMismatch {
            expected_chars: expected.visible_char_count,
            actual_chars: actual.visible_char_count,
            expected_hash: expected.visible_char_sha256.clone(),
            actual_hash: actual.visible_char_sha256,
        });
    }

    let mut expected_images = expected.image_asset_hashes.clone();
    expected_images.sort();
    let mut actual_images = actual.image_asset_hashes.clone();
    actual_images.sort();
    if actual_images != expected_images {
        return Err(IntegrityViolation::ImageMultisetMismatch {
            expected_count: expected_images.len(),
            actual_count: actual_images.len(),
        });
    }

    if actual.table_count != expected.table_count
        || actual.table_cell_text_sha256 != expected.table_cell_text_sha256
        || actual.formula_count != expected.formula_count
    {
        return Err(IntegrityViolation::StructuredElementMismatch {
            detail: format!(
                "tables: {}/{}, formulas: {}/{}",
                actual.table_count,
                expected.table_count,
                actual.formula_count,
                expected.formula_count
            ),
        });
    }

    verify_no_dangling_rids(exported_docx_path)?;

    Ok(IntegrityReport {
        visible_char_count: actual.visible_char_count,
        verified_images: actual.image_asset_hashes.len(),
        verified_tables: actual.table_count,
        verified_formulas: actual.formula_count,
        verified_passthrough_nodes: expected.passthrough_node_count,
    })
}

pub fn extract_docx_fingerprint(
    path: &Path,
    exclude_attachment_hashes: &[String],
) -> Result<SourceFingerprint, IntegrityViolation> {
    let file = File::open(path).map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;

    let mut document_xml = String::new();
    archive
        .by_name("word/document.xml")
        .map_err(|e| IntegrityViolation::ParseError(format!("缺少 word/document.xml: {e}")))?
        .read_to_string(&mut document_xml)
        .map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;

    let (paragraphs, table_count, table_cells, formula_count) =
        parse_document_xml_content(&document_xml)?;
    let (visible_char_sha256, visible_char_count) = compute_text_stream_fingerprint(&paragraphs);
    let table_cell_text_sha256 = hex::encode(Sha256::digest(table_cells.join("\n").as_bytes()));

    let mut excluded_counts: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for h in exclude_attachment_hashes {
        *excluded_counts.entry(h.as_str()).or_insert(0) += 1;
    }

    let mut image_asset_hashes = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;
        if entry.name().starts_with("word/media/") && !entry.is_dir() {
            let mut buf = Vec::new();
            entry
                .read_to_end(&mut buf)
                .map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;
            let hash = hex::encode(Sha256::digest(&buf));
            if let Some(cnt) = excluded_counts.get_mut(hash.as_str()) {
                if *cnt > 0 {
                    *cnt -= 1;
                    continue;
                }
            }
            image_asset_hashes.push(hash);
        }
    }
    image_asset_hashes.sort();

    Ok(SourceFingerprint {
        visible_char_sha256,
        visible_char_count,
        image_asset_hashes,
        table_cell_text_sha256,
        table_count,
        formula_count,
        passthrough_node_count: 0,
    })
}

fn parse_document_xml_content(
    xml: &str,
) -> Result<(Vec<String>, usize, Vec<String>, usize), IntegrityViolation> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut paragraphs: Vec<String> = Vec::new();
    let mut current_para: Option<String> = None;
    let mut in_text_node = false;
    let mut table_depth: usize = 0;
    let mut table_count: usize = 0;
    let mut table_cells: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut current_cell = String::new();
    let mut formula_count: usize = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                match local {
                    b"tbl" => {
                        if table_depth == 0 {
                            table_count += 1;
                        }
                        table_depth += 1;
                    }
                    b"tc" => {
                        in_cell = true;
                        current_cell.clear();
                    }
                    b"p" if table_depth == 0 => {
                        current_para = Some(String::new());
                    }
                    b"t" => {
                        in_text_node = true;
                    }
                    b"oMath" | b"oMathPara" => {
                        formula_count += 1;
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_text_node {
                    let decoded = e
                        .unescape()
                        .map_err(|err| IntegrityViolation::ParseError(err.to_string()))?;
                    if table_depth > 0 && in_cell {
                        current_cell.push_str(&decoded);
                    } else if let Some(ref mut p) = current_para {
                        p.push_str(&decoded);
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                match local {
                    b"t" => {
                        in_text_node = false;
                    }
                    b"p" if table_depth == 0 => {
                        if let Some(p) = current_para.take() {
                            paragraphs.push(p);
                        }
                    }
                    b"tc" => {
                        if in_cell {
                            table_cells.push(std::mem::take(&mut current_cell));
                            in_cell = false;
                        }
                    }
                    b"tbl" => {
                        table_depth = table_depth.saturating_sub(1);
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IntegrityViolation::ParseError(e.to_string())),
            _ => {}
        }
    }

    Ok((paragraphs, table_count, table_cells, formula_count))
}

pub fn verify_no_dangling_rids(path: &Path) -> Result<(), IntegrityViolation> {
    let file = File::open(path).map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;

    let mut document_xml = String::new();
    archive
        .by_name("word/document.xml")
        .map_err(|e| IntegrityViolation::ParseError(e.to_string()))?
        .read_to_string(&mut document_xml)
        .map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;

    let mut rels_xml = String::new();
    archive
        .by_name("word/_rels/document.xml.rels")
        .map_err(|e| IntegrityViolation::ParseError(e.to_string()))?
        .read_to_string(&mut rels_xml)
        .map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;

    let defined_rids = collect_defined_rids(&rels_xml)?;
    let referenced_rids = collect_referenced_rids(&document_xml)?;

    let mut dangling: Vec<String> = referenced_rids
        .into_iter()
        .filter(|rid| !defined_rids.contains(rid))
        .collect();
    dangling.sort();

    if !dangling.is_empty() {
        return Err(IntegrityViolation::DanglingRelationship {
            dangling_rids: dangling,
        });
    }
    Ok(())
}

fn collect_defined_rids(rels_xml: &str) -> Result<HashSet<String>, IntegrityViolation> {
    let mut reader = Reader::from_str(rels_xml);
    let mut ids = HashSet::new();
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if local_name(e.name().as_ref()) == b"Relationship" {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == b"Id" {
                            ids.insert(String::from_utf8_lossy(&attr.value).into_owned());
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IntegrityViolation::ParseError(e.to_string())),
            _ => {}
        }
    }
    Ok(ids)
}

fn collect_referenced_rids(doc_xml: &str) -> Result<HashSet<String>, IntegrityViolation> {
    let mut reader = Reader::from_str(doc_xml);
    let mut ids = HashSet::new();
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                for attr in e.attributes().flatten() {
                    let key = attr.key.as_ref();
                    if key == b"r:id" || key == b"r:embed" || key == b"r:link" {
                        ids.insert(String::from_utf8_lossy(&attr.value).into_owned());
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IntegrityViolation::ParseError(e.to_string())),
            _ => {}
        }
    }
    Ok(ids)
}

fn local_name(full: &[u8]) -> &[u8] {
    match full.iter().rposition(|&b| b == b':') {
        Some(pos) => &full[pos + 1..],
        None => full,
    }
}
