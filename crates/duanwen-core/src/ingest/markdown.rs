use crate::classifier::{
    strip_leading_layout_indent, BlockClassifier, DeterministicClassifier, RawParagraphHint,
};
use crate::ingest::{
    compute_text_stream_fingerprint, empty_table_cell_hash, utc_timestamp_rfc3339, IngestError,
    DEFAULT_PROFILE_ID,
};
use crate::ir::{
    BodyBlock, DocumentMetadata, ExportOptions, HeaderBlock, InlineSpan, InlineSpanKind,
    IntegrityPolicy, OfficialDocumentIR, SourceFingerprint, SourceType, UnrecognizedNodePolicy,
};
use crate::profile::get_builtin_profile;
use std::path::Path;
use uuid::Uuid;

pub fn ingest_markdown_file(
    path: &Path,
    profile_id: Option<&str>,
    allow_strip_leading_layout_indent: bool,
    incognito: bool,
) -> Result<OfficialDocumentIR, IngestError> {
    let profile = get_builtin_profile(profile_id.unwrap_or(DEFAULT_PROFILE_ID))?;
    ingest_markdown_file_with_profile(path, &profile, allow_strip_leading_layout_indent, incognito)
}

pub fn ingest_markdown_file_with_profile(
    path: &Path,
    profile: &crate::profile::RegulationProfile,
    allow_strip_leading_layout_indent: bool,
    incognito: bool,
) -> Result<OfficialDocumentIR, IngestError> {
    let raw = std::fs::read_to_string(path)?;
    let original_file_name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    ingest_markdown_str_with_profile(
        &raw,
        original_file_name,
        profile,
        allow_strip_leading_layout_indent,
        incognito,
    )
}

pub fn ingest_markdown_str(
    markdown: &str,
    original_file_name: Option<String>,
    profile_id: &str,
    allow_strip_leading_layout_indent: bool,
    incognito: bool,
) -> Result<OfficialDocumentIR, IngestError> {
    let profile = get_builtin_profile(profile_id)?;
    ingest_markdown_str_with_profile(
        markdown,
        original_file_name,
        &profile,
        allow_strip_leading_layout_indent,
        incognito,
    )
}

pub fn ingest_markdown_str_with_profile(
    markdown: &str,
    original_file_name: Option<String>,
    profile: &crate::profile::RegulationProfile,
    allow_strip_leading_layout_indent: bool,
    incognito: bool,
) -> Result<OfficialDocumentIR, IngestError> {
    let normalized = markdown.replace("\r\n", "\n").replace('\r', "\n");

    let mut parsed_lines: Vec<(String, Vec<InlineSpan>, Option<u8>)> = Vec::new();
    for line in normalized.split('\n') {
        if line.trim().is_empty() {
            continue;
        }
        let (outline_lvl, body_part) = parse_heading_prefix(line);
        let (plain_raw, mut spans) = parse_inline_markdown(body_part);
        let (plain, shift_chars) = if allow_strip_leading_layout_indent {
            let stripped = strip_leading_layout_indent(&plain_raw);
            let removed = plain_raw.chars().count() - stripped.chars().count();
            (stripped.to_string(), removed)
        } else {
            (plain_raw, 0)
        };
        if plain.is_empty() {
            continue;
        }
        if shift_chars > 0 {
            spans = shift_spans(spans, shift_chars);
        }
        // Mark leading bold span as LeadBold when starting at index 0 and ending before paragraph end
        let total_chars = plain.chars().count();
        for sp in &mut spans {
            if matches!(sp.kind, InlineSpanKind::InlineBold) && sp.start == 0 && sp.end < total_chars
            {
                sp.kind = InlineSpanKind::LeadBold;
            }
        }
        parsed_lines.push((plain, spans, outline_lvl));
    }

    if parsed_lines.is_empty() {
        return Err(IngestError::EmptyDocument);
    }

    let canonical_paragraphs: Vec<String> = parsed_lines.iter().map(|(t, _, _)| t.clone()).collect();
    let (visible_char_sha256, visible_char_count) =
        compute_text_stream_fingerprint(&canonical_paragraphs);

    let total = parsed_lines.len();
    let hints: Vec<RawParagraphHint> = parsed_lines
        .iter()
        .enumerate()
        .map(|(index_in_doc, (text, _, outline_lvl))| RawParagraphHint {
            raw_text: text.clone(),
            is_bold: false,
            is_centered: *outline_lvl == Some(0),
            font_size_half_pt: None,
            outline_lvl: *outline_lvl,
            has_word_num_pr: false,
            index_in_doc,
            total_paragraphs: total,
        })
        .collect();

    let classifier = DeterministicClassifier::for_profile_spec(profile, false);
    let mut classified = classifier.classify(&hints);

    for (block, (_, spans, _)) in classified.blocks.iter_mut().zip(parsed_lines.into_iter()) {
        if let BodyBlock::Text(ref mut tb) = block {
            tb.spans = spans;
        }
    }

    let now = utc_timestamp_rfc3339();
    Ok(OfficialDocumentIR {
        schema_version: "1.2.0".to_string(),
        doc_id: Uuid::new_v4().to_string(),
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
            image_asset_hashes: Vec::new(),
            table_cell_text_sha256: empty_table_cell_hash(),
            table_count: 0,
            formula_count: 0,
            passthrough_node_count: 0,
        },
        user_explicit_edits_count: 0,
        metadata: DocumentMetadata {
            source_type: SourceType::Md,
            original_file_name,
            created_at: now.clone(),
            updated_at: now,
        },
        header_block: HeaderBlock {
            enabled: false,
            ..HeaderBlock::default()
        },
        body_blocks: classified.blocks,
        review_fixes: classified.review_fixes,
        attachments: Vec::new(),
        export_options: ExportOptions {
            package_mode: "merged_single_doc".to_string(),
            emit_native_numbering: false,
            generate_pdf: false,
            com_engine_priority: "wps_first".to_string(),
        },
    })
}

fn parse_heading_prefix(line: &str) -> (Option<u8>, &str) {
    let trimmed = line.trim_start();
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=5).contains(&hashes) {
        let rest = &trimmed[hashes..];
        if let Some(after_space) = rest.strip_prefix(' ') {
            return (Some((hashes - 1) as u8), after_space);
        }
    }
    (None, line)
}

/// 解析受限行内语法：**粗体**、<sup>上标</sup>、<sub>下标</sub>（按字符偏移计算 Span）
fn parse_inline_markdown(input: &str) -> (String, Vec<InlineSpan>) {
    let mut out = String::new();
    let mut spans = Vec::new();
    let mut rest = input;
    let mut char_pos: usize = 0;

    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end_idx) = after.find("**") {
                if end_idx > 0 {
                    let inner = &after[..end_idx];
                    let len = inner.chars().count();
                    out.push_str(inner);
                    spans.push(InlineSpan {
                        start: char_pos,
                        end: char_pos + len,
                        kind: InlineSpanKind::InlineBold,
                    });
                    char_pos += len;
                    rest = &after[end_idx + 2..];
                    continue;
                }
            }
        }
        if let Some(after) = rest.strip_prefix("<sup>") {
            if let Some(end_idx) = after.find("</sup>") {
                if end_idx > 0 {
                    let inner = &after[..end_idx];
                    let len = inner.chars().count();
                    out.push_str(inner);
                    spans.push(InlineSpan {
                        start: char_pos,
                        end: char_pos + len,
                        kind: InlineSpanKind::Sup,
                    });
                    char_pos += len;
                    rest = &after[end_idx + 6..];
                    continue;
                }
            }
        }
        if let Some(after) = rest.strip_prefix("<sub>") {
            if let Some(end_idx) = after.find("</sub>") {
                if end_idx > 0 {
                    let inner = &after[..end_idx];
                    let len = inner.chars().count();
                    out.push_str(inner);
                    spans.push(InlineSpan {
                        start: char_pos,
                        end: char_pos + len,
                        kind: InlineSpanKind::Sub,
                    });
                    char_pos += len;
                    rest = &after[end_idx + 6..];
                    continue;
                }
            }
        }

        let ch = rest.chars().next().unwrap();
        out.push(ch);
        char_pos += 1;
        rest = &rest[ch.len_utf8()..];
    }

    (out, spans)
}

fn shift_spans(spans: Vec<InlineSpan>, shift: usize) -> Vec<InlineSpan> {
    spans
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
        .collect()
}
