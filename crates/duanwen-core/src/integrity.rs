use crate::ingest::compute_text_stream_fingerprint;
use crate::ingest::docx_xml::{get_attr, NumberingResolver};
use crate::ir::SourceFingerprint;
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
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
    #[error("表格、公式或透传节点保真校验失败：{detail}")]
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

/// 阶段 6.5 Fail-Closed 导出守卫：四项确定性强校验，任意不匹配均阻断落盘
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
        || actual.passthrough_node_count != expected.passthrough_node_count
    {
        return Err(IntegrityViolation::StructuredElementMismatch {
            detail: format!(
                "tables: {}/{}, tableHashMatch: {}, formulas: {}/{}, passthrough: {}/{}",
                actual.table_count,
                expected.table_count,
                actual.table_cell_text_sha256 == expected.table_cell_text_sha256,
                actual.formula_count,
                expected.formula_count,
                actual.passthrough_node_count,
                expected.passthrough_node_count,
            ),
        });
    }

    verify_no_dangling_rids(exported_docx_path)?;

    Ok(IntegrityReport {
        visible_char_count: actual.visible_char_count,
        verified_images: actual.image_asset_hashes.len(),
        verified_tables: actual.table_count,
        verified_formulas: actual.formula_count,
        verified_passthrough_nodes: actual.passthrough_node_count,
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

    let mut numbering_xml = String::new();
    if let Ok(mut num_entry) = archive.by_name("word/numbering.xml") {
        let _ = num_entry.read_to_string(&mut numbering_xml);
    }
    let mut num_resolver = NumberingResolver::from_xml(&numbering_xml);

    let parsed = parse_document_xml_content(&document_xml, &mut num_resolver)?;
    let (visible_char_sha256, visible_char_count) =
        compute_text_stream_fingerprint(&parsed.paragraphs);
    let table_cell_text_sha256 =
        hex::encode(Sha256::digest(parsed.table_cells.join("\n").as_bytes()));

    let mut excluded_counts: HashMap<&str, usize> = HashMap::new();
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
        table_count: parsed.table_count,
        formula_count: parsed.formula_count,
        passthrough_node_count: parsed.passthrough_node_count,
    })
}

struct ParsedDocxContent {
    paragraphs: Vec<String>,
    table_count: usize,
    table_cells: Vec<String>,
    formula_count: usize,
    passthrough_node_count: usize,
}

fn parse_document_xml_content(
    xml: &str,
    num_resolver: &mut NumberingResolver,
) -> Result<ParsedDocxContent, IntegrityViolation> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut paragraphs: Vec<String> = Vec::new();
    let mut current_para: Option<String> = None;
    let mut para_is_passthrough = false;
    let mut in_num_pr = false;
    let mut para_num_id: Option<String> = None;
    let mut para_ilvl: Option<String> = None;
    let mut in_text_node = false;
    let mut table_depth: usize = 0;
    let mut table_count: usize = 0;
    let mut table_cells: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut current_cell = String::new();
    let mut formula_depth: usize = 0;
    let mut formula_count: usize = 0;
    let mut txbx_depth: usize = 0;
    let mut sdt_depth: usize = 0;
    let mut passthrough_node_count: usize = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                match local {
                    b"sdt" if table_depth == 0 && sdt_depth == 0 => {
                        sdt_depth += 1;
                        passthrough_node_count += 1;
                    }
                    b"sdt" => sdt_depth += 1,
                    b"txbxContent" => {
                        if txbx_depth == 0 && table_depth == 0 && sdt_depth == 0 {
                            para_is_passthrough = true;
                        }
                        txbx_depth += 1;
                    }
                    b"AlternateContent" | b"pict" | b"chart" | b"relIds" => {
                        if table_depth == 0 && sdt_depth == 0 {
                            para_is_passthrough = true;
                        }
                    }
                    b"tbl" if txbx_depth == 0 && sdt_depth == 0 => {
                        if table_depth == 0 {
                            table_count += 1;
                        }
                        table_depth += 1;
                    }
                    b"tc" if table_depth > 0 => {
                        in_cell = true;
                        current_cell.clear();
                    }
                    b"p" if table_depth == 0 && txbx_depth == 0 && sdt_depth == 0 => {
                        current_para = Some(String::new());
                        para_is_passthrough = false;
                        para_num_id = None;
                        para_ilvl = None;
                    }
                    b"numPr" if table_depth == 0 && txbx_depth == 0 && sdt_depth == 0 => {
                        in_num_pr = true;
                    }
                    b"t" if formula_depth == 0 && txbx_depth == 0 && sdt_depth == 0 => {
                        in_text_node = true;
                    }
                    b"oMathPara" | b"oMath" if txbx_depth == 0 && sdt_depth == 0 => {
                        if formula_depth == 0 {
                            formula_count += 1;
                        }
                        formula_depth += 1;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                if (local == b"chart" || local == b"relIds") && table_depth == 0 && sdt_depth == 0 {
                    para_is_passthrough = true;
                } else if in_num_pr && local == b"numId" {
                    para_num_id = get_attr(&e, b"w:val");
                } else if in_num_pr && local == b"ilvl" {
                    para_ilvl = get_attr(&e, b"w:val");
                }
            }
            Ok(Event::Text(e)) if in_text_node => {
                let decoded = e
                    .unescape()
                    .map_err(|err| IntegrityViolation::ParseError(err.to_string()))?;
                if table_depth > 0 && in_cell {
                    current_cell.push_str(&decoded);
                } else if let Some(ref mut p) = current_para {
                    p.push_str(&decoded);
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                match local {
                    b"t" => in_text_node = false,
                    b"numPr" => in_num_pr = false,
                    b"oMathPara" | b"oMath" => formula_depth = formula_depth.saturating_sub(1),
                    b"txbxContent" => txbx_depth = txbx_depth.saturating_sub(1),
                    b"sdt" => sdt_depth = sdt_depth.saturating_sub(1),
                    b"p" if table_depth == 0 && txbx_depth == 0 && sdt_depth == 0 => {
                        if para_is_passthrough {
                            passthrough_node_count += 1;
                            current_para = None;
                            para_is_passthrough = false;
                        } else if let Some(mut p) = current_para.take() {
                            if let Some(nid) = para_num_id.take() {
                                if nid != "0" && !p.is_empty() {
                                    let il = para_ilvl.as_deref().unwrap_or("0");
                                    let (marker, _) = num_resolver.next_marker(&nid, il);
                                    p = format!("{marker}{p}");
                                }
                            }
                            if !p.is_empty() {
                                paragraphs.push(p);
                            }
                        }
                    }
                    b"tc" if table_depth > 0 => {
                        if in_cell {
                            table_cells.push(std::mem::take(&mut current_cell));
                            in_cell = false;
                        }
                    }
                    b"tbl" if txbx_depth == 0 && sdt_depth == 0 => {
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

    Ok(ParsedDocxContent {
        paragraphs,
        table_count,
        table_cells,
        formula_count,
        passthrough_node_count,
    })
}

pub fn verify_no_dangling_rids(path: &Path) -> Result<(), IntegrityViolation> {
    let file = File::open(path).map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| IntegrityViolation::ParseError(e.to_string()))?;

    let mut existing_members = HashSet::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            existing_members.insert(entry.name().to_string());
        }
    }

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

    let defined = collect_defined_rels(&rels_xml)?;
    let referenced_rids = collect_referenced_rids(&document_xml)?;

    let mut dangling: Vec<String> = Vec::new();
    for rid in referenced_rids {
        match defined.get(&rid) {
            None => dangling.push(rid),
            Some((target, is_external)) => {
                if !is_external {
                    let clean = target.trim_start_matches('/');
                    let zip_member = if clean.starts_with("word/") {
                        clean.to_string()
                    } else {
                        format!("word/{clean}")
                    };
                    if !existing_members.contains(&zip_member) {
                        dangling.push(format!("{rid}->{zip_member}"));
                    }
                }
            }
        }
    }
    dangling.sort();

    if !dangling.is_empty() {
        return Err(IntegrityViolation::DanglingRelationship {
            dangling_rids: dangling,
        });
    }
    Ok(())
}

fn collect_defined_rels(rels_xml: &str) -> Result<HashMap<String, (String, bool)>, IntegrityViolation> {
    let mut reader = Reader::from_str(rels_xml);
    let mut map = HashMap::new();
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if local_name(e.name().as_ref()) == b"Relationship" {
                    let mut id = String::new();
                    let mut target = String::new();
                    let mut is_external = false;
                    for attr in e.attributes().flatten() {
                        let val = String::from_utf8_lossy(&attr.value).into_owned();
                        match attr.key.as_ref() {
                            b"Id" => id = val,
                            b"Target" => target = val,
                            b"TargetMode" if val == "External" => is_external = true,
                            _ => {}
                        }
                    }
                    if !id.is_empty() {
                        map.insert(id, (target, is_external));
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IntegrityViolation::ParseError(e.to_string())),
            _ => {}
        }
    }
    Ok(map)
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
