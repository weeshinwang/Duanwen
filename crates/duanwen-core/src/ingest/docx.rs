use crate::classifier::{
    strip_leading_layout_indent, BlockClassifier, DeterministicClassifier, RawParagraphHint,
};
use crate::ingest::docx_xml::{
    collect_xml_rids, extract_body_elements, get_attr, local_name, parse_relationships,
    NumberingResolver, RelEntry,
};
use crate::ingest::{
    compute_text_stream_fingerprint, default_session_dir, utc_timestamp_rfc3339, IngestError,
    DEFAULT_PROFILE_ID,
};
use crate::ir::{
    BlockDiagnostic, BodyBlock, DiagnosticCode, DiagnosticSeverity, DocumentMetadata,
    EmbeddedFormulaBlock, EmbeddedImageBlock, EmbeddedTableBlock, ExportOptions, HeaderBlock,
    InlineSpan, InlineSpanKind, IntegrityPolicy, NumberingMeta, NumberingSourceFormat,
    OfficialDocumentIR, RawPassthroughBlock, SourceFingerprint, SourceType, UnrecognizedNodePolicy,
};
use crate::profile::get_builtin_profile;
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PassthroughRelMeta {
    pub old_rid: String,
    pub rel_type: String,
    pub original_target: String,
    pub session_asset_path: Option<String>,
    pub target_mode: Option<String>,
}

pub struct DocxIngestResult {
    pub ir: OfficialDocumentIR,
    pub session_dir: PathBuf,
}

pub fn ingest_docx_file(
    path: &Path,
    session_dir_override: Option<PathBuf>,
    profile_id: Option<&str>,
    allow_strip_leading_layout_indent: bool,
    incognito: bool,
) -> Result<DocxIngestResult, IngestError> {
    let profile = get_builtin_profile(profile_id.unwrap_or(DEFAULT_PROFILE_ID))?;
    ingest_docx_file_with_profile(
        path,
        session_dir_override,
        &profile,
        allow_strip_leading_layout_indent,
        incognito,
    )
}

pub fn ingest_docx_file_with_profile(
    path: &Path,
    session_dir_override: Option<PathBuf>,
    profile: &crate::profile::RegulationProfile,
    allow_strip_leading_layout_indent: bool,
    incognito: bool,
) -> Result<DocxIngestResult, IngestError> {
    let doc_id = Uuid::new_v4().to_string();
    let session_dir = session_dir_override.unwrap_or_else(|| default_session_dir(&doc_id));
    std::fs::create_dir_all(session_dir.join("assets").join("images"))?;
    std::fs::create_dir_all(session_dir.join("fragments"))?;

    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file).map_err(|e| IngestError::Parse(e.to_string()))?;

    let document_xml = read_zip_text(&mut archive, "word/document.xml")?
        .ok_or_else(|| IngestError::Parse("缺少 word/document.xml".to_string()))?;
    let rels_xml = read_zip_text(&mut archive, "word/_rels/document.xml.rels")?.unwrap_or_default();
    let rels = parse_relationships(&rels_xml)?;
    let numbering_xml = read_zip_text(&mut archive, "word/numbering.xml")?.unwrap_or_default();
    let mut num_resolver = NumberingResolver::from_xml(&numbering_xml);

    let raw_elements = extract_body_elements(&document_xml)?;
    let mut pending_items: Vec<PendingItem> = Vec::new();
    let mut image_asset_hashes: Vec<String> = Vec::new();
    let mut all_table_cells: Vec<String> = Vec::new();
    let mut table_count: usize = 0;
    let mut formula_count: usize = 0;
    let mut passthrough_node_count: usize = 0;
    let mut block_seq: usize = 0;

    for elem in raw_elements {
        match elem.local_name.as_str() {
            "tbl" => {
                block_seq += 1;
                let id = format!("blk_{block_seq:04}");
                let frag_rel = format!("fragments/tbl_{id}.xml");
                std::fs::write(session_dir.join(&frag_rel), &elem.raw_xml)?;
                let (rows, cols, cells, summary) = inspect_table_xml(&elem.raw_xml)?;
                all_table_cells.extend(cells);
                table_count += 1;
                pending_items.push(PendingItem::Fixed(BodyBlock::EmbeddedTable(
                    EmbeddedTableBlock {
                        id,
                        fragment_path: frag_rel,
                        rows: rows.max(1),
                        cols: cols.max(1),
                        preview_summary: summary,
                        normalize_style: true,
                        caption_block_id: None,
                    },
                )));
            }
            "oMathPara" | "oMath" => {
                block_seq += 1;
                let id = format!("blk_{block_seq:04}");
                let frag_rel = format!("fragments/omml_{id}.xml");
                std::fs::write(session_dir.join(&frag_rel), &elem.raw_xml)?;
                let preview = extract_omml_preview(&elem.raw_xml);
                formula_count += 1;
                pending_items.push(PendingItem::Fixed(BodyBlock::EmbeddedFormula(
                    EmbeddedFormulaBlock {
                        id,
                        fragment_path: frag_rel,
                        preview_text: if preview.is_empty() { None } else { Some(preview) },
                    },
                )));
            }
            "p" => {
                let kind = classify_paragraph_xml(&elem.raw_xml)?;
                match kind {
                    ParagraphXmlKind::Passthrough(tag_desc) => {
                        block_seq += 1;
                        let id = format!("blk_{block_seq:04}");
                        let block = build_passthrough_block(
                            &id,
                            &tag_desc,
                            &elem.raw_xml,
                            &rels,
                            &mut archive,
                            &session_dir,
                            &mut image_asset_hashes,
                        )?;
                        passthrough_node_count += 1;
                        pending_items.push(PendingItem::Fixed(BodyBlock::RawPassthrough(block)));
                    }
                    ParagraphXmlKind::FormulaOnly(omml_xml) => {
                        block_seq += 1;
                        let id = format!("blk_{block_seq:04}");
                        let frag_rel = format!("fragments/omml_{id}.xml");
                        std::fs::write(session_dir.join(&frag_rel), &omml_xml)?;
                        let preview = extract_omml_preview(&omml_xml);
                        formula_count += 1;
                        pending_items.push(PendingItem::Fixed(BodyBlock::EmbeddedFormula(
                            EmbeddedFormulaBlock {
                                id,
                                fragment_path: frag_rel,
                                preview_text: if preview.is_empty() { None } else { Some(preview) },
                            },
                        )));
                    }
                    ParagraphXmlKind::ImageOnly { rid, width_px, height_px } => {
                        block_seq += 1;
                        let id = format!("blk_{block_seq:04}");
                        let rel = rels.get(&rid).ok_or_else(|| IngestError::UnsafePassthrough {
                            block_id: id.clone(),
                            reason: format!("图片引用 {rid} 在关系表中缺失"),
                        })?;
                        let zip_member = normalize_word_target(&rel.target);
                        let bytes = read_zip_bytes(&mut archive, &zip_member)?.ok_or_else(|| {
                            IngestError::UnsafePassthrough {
                                block_id: id.clone(),
                                reason: format!("图片文件 {zip_member} 在源包中缺失"),
                            }
                        })?;
                        let hash = hex::encode(Sha256::digest(&bytes));
                        let ext = Path::new(&rel.target)
                            .extension()
                            .and_then(|s| s.to_str())
                            .unwrap_or("png");
                        let asset_rel = format!("assets/images/{hash}.{ext}");
                        std::fs::write(session_dir.join(&asset_rel), &bytes)?;
                        image_asset_hashes.push(hash);
                        pending_items.push(PendingItem::Fixed(BodyBlock::EmbeddedImage(
                            EmbeddedImageBlock {
                                id,
                                asset_path: asset_rel,
                                width_px: width_px.max(1),
                                height_px: height_px.max(1),
                                fit_to_text_width: true,
                                caption_block_id: None,
                            },
                        )));
                    }
                    ParagraphXmlKind::Text => {
                        if let Some(parsed) = parse_text_paragraph(
                            &elem.raw_xml,
                            &mut num_resolver,
                            allow_strip_leading_layout_indent,
                        )? {
                            block_seq += 1;
                            pending_items.push(PendingItem::Text(format!("blk_{block_seq:04}"), parsed));
                        }
                    }
                }
            }
            _ => {
                block_seq += 1;
                let id = format!("blk_{block_seq:04}");
                let block = build_passthrough_block(
                    &id,
                    &elem.full_name,
                    &elem.raw_xml,
                    &rels,
                    &mut archive,
                    &session_dir,
                    &mut image_asset_hashes,
                )?;
                passthrough_node_count += 1;
                pending_items.push(PendingItem::Fixed(BodyBlock::RawPassthrough(block)));
            }
        }
    }

    let text_entries: Vec<(usize, &ParsedTextParagraph)> = pending_items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match item {
            PendingItem::Text(_, p) => Some((i, p)),
            _ => None,
        })
        .collect();

    let canonical_paragraphs: Vec<String> = text_entries.iter().map(|(_, p)| p.content.clone()).collect();
    let (visible_char_sha256, visible_char_count) =
        compute_text_stream_fingerprint(&canonical_paragraphs);

    let total_text = text_entries.len();
    let hints: Vec<RawParagraphHint> = text_entries
        .iter()
        .enumerate()
        .map(|(idx, (_, p))| RawParagraphHint {
            raw_text: p.content.clone(),
            is_bold: p.all_bold,
            is_centered: p.is_centered,
            font_size_half_pt: p.font_size_half_pt,
            outline_lvl: p.outline_lvl,
            has_word_num_pr: p.word_numbering.is_some(),
            index_in_doc: idx,
            total_paragraphs: total_text,
        })
        .collect();

    let classifier = DeterministicClassifier::for_profile_spec(profile, false);
    let mut classified = classifier.classify(&hints);
    let mut id_remap: HashMap<String, String> = HashMap::new();
    let mut classified_iter = classified.blocks.into_iter();

    let mut body_blocks = Vec::with_capacity(pending_items.len());
    for item in pending_items {
        match item {
            PendingItem::Fixed(b) => body_blocks.push(b),
            PendingItem::Text(id, parsed) => {
                if let Some(BodyBlock::Text(mut tb)) = classified_iter.next() {
                    id_remap.insert(tb.id.clone(), id.clone());
                    tb.id = id;
                    tb.spans = parsed.spans;
                    if let Some(wn) = parsed.word_numbering {
                        tb.numbering = Some(wn);
                    }
                    if parsed.has_unaccepted_track_changes {
                        tb.diagnostics.push(BlockDiagnostic {
                            code: DiagnosticCode::UnacceptedTrackChanges,
                            severity: DiagnosticSeverity::Warning,
                            message: "检测到未接受的 Word 修订记录（w:ins/w:del），建议核对原稿后再定稿"
                                .to_string(),
                        });
                    }
                    body_blocks.push(BodyBlock::Text(tb));
                }
            }
        }
    }
    for fix in &mut classified.review_fixes {
        if let Some(mapped) = id_remap.get(&fix.block_id) {
            fix.block_id = mapped.clone();
        }
    }

    if body_blocks.is_empty() {
        return Err(IngestError::EmptyDocument);
    }

    image_asset_hashes.sort();
    let table_cell_text_sha256 = hex::encode(Sha256::digest(all_table_cells.join("\n").as_bytes()));
    let now = utc_timestamp_rfc3339();
    let original_file_name = path.file_name().map(|n| n.to_string_lossy().into_owned());

    let ir = OfficialDocumentIR {
        schema_version: "1.2.0".to_string(),
        doc_id,
        profile_id: profile.profile_id.clone(),
        incognito,
        integrity_policy: IntegrityPolicy {
            strict_no_content_mutation: true,
            allow_strip_leading_layout_indent,
            auto_apply_review_fixes: false,
            on_unrecognized_node: UnrecognizedNodePolicy::PassthroughOrBlock,
        },
        source_fingerprint: SourceFingerprint {
            visible_char_sha256,
            visible_char_count,
            image_asset_hashes,
            table_cell_text_sha256,
            table_count,
            formula_count,
            passthrough_node_count,
        },
        user_explicit_edits_count: 0,
        metadata: DocumentMetadata {
            source_type: SourceType::Docx,
            original_file_name,
            created_at: now.clone(),
            updated_at: now,
        },
        header_block: HeaderBlock {
            enabled: false,
            ..HeaderBlock::default()
        },
        body_blocks,
        review_fixes: classified.review_fixes,
        attachments: Vec::new(),
        export_options: ExportOptions {
            package_mode: "merged_single_doc".to_string(),
            emit_native_numbering: false,
            generate_pdf: false,
            com_engine_priority: "wps_first".to_string(),
        },
    };

    Ok(DocxIngestResult { ir, session_dir })
}

enum PendingItem {
    Fixed(BodyBlock),
    Text(String, ParsedTextParagraph),
}

struct ParsedTextParagraph {
    content: String,
    spans: Vec<InlineSpan>,
    all_bold: bool,
    is_centered: bool,
    font_size_half_pt: Option<u32>,
    outline_lvl: Option<u8>,
    word_numbering: Option<NumberingMeta>,
    has_unaccepted_track_changes: bool,
}

enum ParagraphXmlKind {
    Passthrough(String),
    FormulaOnly(String),
    ImageOnly {
        rid: String,
        width_px: u32,
        height_px: u32,
    },
    Text,
}

fn classify_paragraph_xml(xml: &str) -> Result<ParagraphXmlKind, IngestError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut has_text = false;
    let mut in_t = false;
    let mut blip_rid: Option<String> = None;
    let mut width_px: u32 = 600;
    let mut height_px: u32 = 400;
    let mut passthrough_tag: Option<String> = None;
    let mut omml_range: Option<(usize, usize)> = None;
    let mut omml_start: Option<usize> = None;
    let mut omml_depth: usize = 0;

    loop {
        let pos_before = reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                let loc = local_name(name.as_ref());
                match loc {
                    b"txbxContent" | b"AlternateContent" | b"pict" | b"chart" | b"relIds" => {
                        if passthrough_tag.is_none() {
                            passthrough_tag =
                                Some(String::from_utf8_lossy(e.name().as_ref()).into_owned());
                        }
                    }
                    b"oMathPara" | b"oMath" => {
                        if omml_depth == 0 && omml_range.is_none() {
                            omml_start = Some(pos_before);
                        }
                        omml_depth += 1;
                    }
                    b"t" if omml_depth == 0 => {
                        in_t = true;
                    }
                    b"extent" => {
                        if let Some(cx) = get_attr(&e, b"cx").and_then(|s| s.parse::<u64>().ok()) {
                            width_px = (cx / 9525).max(1) as u32;
                        }
                        if let Some(cy) = get_attr(&e, b"cy").and_then(|s| s.parse::<u64>().ok()) {
                            height_px = (cy / 9525).max(1) as u32;
                        }
                    }
                    b"blip" => {
                        if blip_rid.is_none() {
                            blip_rid = get_attr(&e, b"r:embed");
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.name();
                let loc = local_name(name.as_ref());
                match loc {
                    b"chart" | b"relIds" => {
                        if passthrough_tag.is_none() {
                            passthrough_tag =
                                Some(String::from_utf8_lossy(e.name().as_ref()).into_owned());
                        }
                    }
                    b"extent" => {
                        if let Some(cx) = get_attr(&e, b"cx").and_then(|s| s.parse::<u64>().ok()) {
                            width_px = (cx / 9525).max(1) as u32;
                        }
                        if let Some(cy) = get_attr(&e, b"cy").and_then(|s| s.parse::<u64>().ok()) {
                            height_px = (cy / 9525).max(1) as u32;
                        }
                    }
                    b"blip" => {
                        if blip_rid.is_none() {
                            blip_rid = get_attr(&e, b"r:embed");
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_t {
                    if let Ok(text) = e.unescape() {
                        if !text.trim().is_empty() {
                            has_text = true;
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                let loc = local_name(name.as_ref());
                if loc == b"t" {
                    in_t = false;
                } else if (loc == b"oMathPara" || loc == b"oMath") && omml_depth > 0 {
                    omml_depth -= 1;
                    if omml_depth == 0 {
                        if let Some(start) = omml_start.take() {
                            let end = reader.buffer_position() as usize;
                            omml_range = Some((start, end));
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IngestError::Parse(e.to_string())),
            _ => {}
        }
    }

    if let Some(tag) = passthrough_tag {
        return Ok(ParagraphXmlKind::Passthrough(tag));
    }
    if !has_text {
        if let Some((s, e)) = omml_range {
            return Ok(ParagraphXmlKind::FormulaOnly(xml[s..e].to_string()));
        }
        if let Some(rid) = blip_rid {
            return Ok(ParagraphXmlKind::ImageOnly {
                rid,
                width_px,
                height_px,
            });
        }
    }
    Ok(ParagraphXmlKind::Text)
}

fn parse_text_paragraph(
    xml: &str,
    num_resolver: &mut NumberingResolver,
    allow_strip_leading_layout_indent: bool,
) -> Result<Option<ParsedTextParagraph>, IngestError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut is_centered = false;
    let mut outline_lvl: Option<u8> = None;
    let mut font_size_half_pt: Option<u32> = None;
    let mut num_id: Option<String> = None;
    let mut ilvl: Option<String> = None;
    let mut in_num_pr = false;
    let mut has_unaccepted_track_changes = false;
    let mut del_depth: usize = 0;

    let mut in_r = false;
    let mut in_rpr = false;
    let mut in_t = false;
    let mut run_bold = false;
    let mut run_vert: Option<String> = None;

    let mut raw_content = String::new();
    let mut spans: Vec<InlineSpan> = Vec::new();
    let mut char_pos: usize = 0;
    let mut all_bold = true;
    let mut saw_non_empty_run = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                let loc = local_name(name.as_ref());
                match loc {
                    b"ins" => has_unaccepted_track_changes = true,
                    b"del" => {
                        has_unaccepted_track_changes = true;
                        del_depth += 1;
                    }
                    b"numPr" => in_num_pr = true,
                    b"r" if del_depth == 0 => {
                        in_r = true;
                        run_bold = false;
                        run_vert = None;
                    }
                    b"rPr" if in_r => in_rpr = true,
                    b"t" if in_r && del_depth == 0 => in_t = true,
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.name();
                let loc = local_name(name.as_ref());
                match loc {
                    b"jc" => {
                        if get_attr(&e, b"w:val").as_deref() == Some("center") {
                            is_centered = true;
                        }
                    }
                    b"outlineLvl" => {
                        outline_lvl = get_attr(&e, b"w:val").and_then(|s| s.parse().ok());
                    }
                    b"numId" if in_num_pr => num_id = get_attr(&e, b"w:val"),
                    b"ilvl" if in_num_pr => ilvl = get_attr(&e, b"w:val"),
                    b"b" if in_rpr => {
                        let val = get_attr(&e, b"w:val");
                        run_bold = val.as_deref() != Some("0") && val.as_deref() != Some("false");
                    }
                    b"vertAlign" if in_rpr => run_vert = get_attr(&e, b"w:val"),
                    b"sz" if in_rpr && font_size_half_pt.is_none() => {
                        font_size_half_pt = get_attr(&e, b"w:val").and_then(|s| s.parse().ok());
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) if in_t && del_depth == 0 => {
                let text = e
                    .unescape()
                    .map_err(|err| IngestError::Parse(err.to_string()))?;
                if !text.is_empty() {
                    let len = text.chars().count();
                    raw_content.push_str(&text);
                    if !text.trim().is_empty() {
                        saw_non_empty_run = true;
                        if !run_bold {
                            all_bold = false;
                        }
                    }
                    let kind = match run_vert.as_deref() {
                        Some("superscript") => Some(InlineSpanKind::Sup),
                        Some("subscript") => Some(InlineSpanKind::Sub),
                        _ if run_bold => Some(InlineSpanKind::InlineBold),
                        _ => None,
                    };
                    if let Some(k) = kind {
                        spans.push(InlineSpan {
                            start: char_pos,
                            end: char_pos + len,
                            kind: k,
                        });
                    }
                    char_pos += len;
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                let loc = local_name(name.as_ref());
                match loc {
                    b"del" => del_depth = del_depth.saturating_sub(1),
                    b"numPr" => in_num_pr = false,
                    b"rPr" => in_rpr = false,
                    b"t" => in_t = false,
                    b"r" => {
                        in_r = false;
                        in_rpr = false;
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IngestError::Parse(e.to_string())),
            _ => {}
        }
    }

    if raw_content.trim().is_empty() {
        return Ok(None);
    }

    let mut word_numbering = None;
    if let Some(nid) = num_id {
        if nid != "0" {
            let il = ilvl.as_deref().unwrap_or("0");
            let (marker, seq) = num_resolver.next_marker(&nid, il);
            let marker_chars = marker.chars().count();
            raw_content = format!("{marker}{raw_content}");
            for sp in &mut spans {
                sp.start += marker_chars;
                sp.end += marker_chars;
            }
            word_numbering = Some(NumberingMeta {
                marker,
                sequence_index: Some(seq),
                source_format: NumberingSourceFormat::WordNumPr,
            });
        }
    }

    let content = if allow_strip_leading_layout_indent {
        let stripped = strip_leading_layout_indent(&raw_content);
        let shift = raw_content.chars().count() - stripped.chars().count();
        if shift > 0 {
            spans = spans
                .into_iter()
                .filter_map(|sp| {
                    if sp.end <= shift {
                        None
                    } else {
                        Some(InlineSpan {
                            start: sp.start.saturating_sub(shift),
                            end: sp.end - shift,
                            kind: sp.kind,
                        })
                    }
                })
                .collect();
        }
        stripped.to_string()
    } else {
        raw_content
    };

    let total_chars = content.chars().count();
    for sp in &mut spans {
        if matches!(sp.kind, InlineSpanKind::InlineBold) && sp.start == 0 && sp.end < total_chars {
            sp.kind = InlineSpanKind::LeadBold;
        }
    }

    Ok(Some(ParsedTextParagraph {
        content,
        spans,
        all_bold: saw_non_empty_run && all_bold,
        is_centered,
        font_size_half_pt,
        outline_lvl,
        word_numbering,
        has_unaccepted_track_changes,
    }))
}

fn build_passthrough_block(
    id: &str,
    ooxml_tag: &str,
    raw_xml: &str,
    rels: &HashMap<String, RelEntry>,
    archive: &mut ZipArchive<File>,
    session_dir: &Path,
    image_asset_hashes: &mut Vec<String>,
) -> Result<RawPassthroughBlock, IngestError> {
    let referenced_rids = collect_xml_rids(raw_xml)?;
    let mut rel_metas = Vec::new();
    let mut related_assets = Vec::new();

    for rid in referenced_rids {
        let entry = rels.get(&rid).ok_or_else(|| IngestError::UnsafePassthrough {
            block_id: id.to_string(),
            reason: format!("引用关系 {rid} 在 word/_rels/document.xml.rels 中缺失"),
        })?;

        let session_asset_path = if entry.target_mode.as_deref() == Some("External") {
            None
        } else {
            let member = normalize_word_target(&entry.target);
            let bytes = read_zip_bytes(archive, &member)?.ok_or_else(|| {
                IngestError::UnsafePassthrough {
                    block_id: id.to_string(),
                    reason: format!("关联资源 {member} 在源包中缺失"),
                }
            })?;
            let hash = hex::encode(Sha256::digest(&bytes));
            if member.starts_with("word/media/") {
                image_asset_hashes.push(hash.clone());
            }
            let file_name = Path::new(&member)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("part.bin");
            let rel_path = format!("assets/images/{hash}_{file_name}");
            std::fs::write(session_dir.join(&rel_path), &bytes)?;
            related_assets.push(rel_path.clone());
            Some(rel_path)
        };

        rel_metas.push(PassthroughRelMeta {
            old_rid: rid,
            rel_type: entry.rel_type.clone(),
            original_target: entry.target.clone(),
            session_asset_path,
            target_mode: entry.target_mode.clone(),
        });
    }

    let frag_rel = format!("fragments/raw_{id}.xml");
    let rels_rel = format!("fragments/raw_{id}.rels.json");
    std::fs::write(session_dir.join(&frag_rel), raw_xml)?;
    std::fs::write(
        session_dir.join(&rels_rel),
        serde_json::to_string_pretty(&rel_metas).unwrap_or_else(|_| "[]".to_string()),
    )?;

    Ok(RawPassthroughBlock {
        id: id.to_string(),
        ooxml_tag: ooxml_tag.to_string(),
        fragment_path: frag_rel,
        related_assets,
        summary: Some(format!("原样保留复杂元素（{ooxml_tag}）")),
    })
}

fn inspect_table_xml(xml: &str) -> Result<(usize, usize, Vec<String>, Option<String>), IngestError> {
    let mut reader = Reader::from_str(xml);
    let mut rows: usize = 0;
    let mut cur_row_cols: usize = 0;
    let mut max_cols: usize = 0;
    let mut in_tc = false;
    let mut in_t = false;
    let mut cur_cell = String::new();
    let mut cells = Vec::new();
    let mut first_row_cells = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match local_name(e.name().as_ref()) {
                b"tr" => {
                    rows += 1;
                    cur_row_cols = 0;
                }
                b"tc" => {
                    cur_row_cols += 1;
                    in_tc = true;
                    cur_cell.clear();
                }
                b"t" if in_tc => in_t = true,
                _ => {}
            },
            Ok(Event::Text(e)) if in_t => {
                if let Ok(t) = e.unescape() {
                    cur_cell.push_str(&t);
                }
            }
            Ok(Event::End(e)) => match local_name(e.name().as_ref()) {
                b"t" => in_t = false,
                b"tc" => {
                    if in_tc {
                        let cell_text = std::mem::take(&mut cur_cell);
                        if rows == 1 {
                            first_row_cells.push(cell_text.clone());
                        }
                        cells.push(cell_text);
                        in_tc = false;
                    }
                }
                b"tr" => {
                    if cur_row_cols > max_cols {
                        max_cols = cur_row_cols;
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(IngestError::Parse(e.to_string())),
            _ => {}
        }
    }

    let summary = if first_row_cells.is_empty() {
        None
    } else {
        Some(first_row_cells.join(" | "))
    };
    Ok((rows, max_cols, cells, summary))
}

fn extract_omml_preview(xml: &str) -> String {
    let mut reader = Reader::from_str(xml);
    let mut in_mt = false;
    let mut out = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if local_name(e.name().as_ref()) == b"t" => in_mt = true,
            Ok(Event::Text(e)) if in_mt => {
                if let Ok(t) = e.unescape() {
                    out.push_str(&t);
                }
            }
            Ok(Event::End(e)) if local_name(e.name().as_ref()) == b"t" => in_mt = false,
            Ok(Event::Eof) => break,
            _ => {}
        }
    }
    out
}

fn normalize_word_target(target: &str) -> String {
    let clean = target.trim_start_matches('/').replace('\\', "/");
    if clean.starts_with("word/") {
        clean
    } else {
        format!("word/{clean}")
    }
}

fn read_zip_text(archive: &mut ZipArchive<File>, name: &str) -> Result<Option<String>, IngestError> {
    match archive.by_name(name) {
        Ok(mut f) => {
            let mut s = String::new();
            f.read_to_string(&mut s)?;
            Ok(Some(s))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(e) => Err(IngestError::Parse(e.to_string())),
    }
}

fn read_zip_bytes(archive: &mut ZipArchive<File>, name: &str) -> Result<Option<Vec<u8>>, IngestError> {
    match archive.by_name(name) {
        Ok(mut f) => {
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            Ok(Some(buf))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(e) => Err(IngestError::Parse(e.to_string())),
    }
}
