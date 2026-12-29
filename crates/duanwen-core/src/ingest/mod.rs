pub mod docx;
pub(crate) mod docx_xml;
pub mod markdown;

use crate::classifier::{
    strip_leading_layout_indent, BlockClassifier, DeterministicClassifier, RawParagraphHint,
};
use crate::ir::{
    DocumentMetadata, ExportOptions, HeaderBlock, IntegrityPolicy, OfficialDocumentIR,
    SourceFingerprint, SourceType, UnrecognizedNodePolicy,
};
use crate::profile::{get_builtin_profile, ProfileError};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;
use uuid::Uuid;

pub const DEFAULT_PROFILE_ID: &str = "gbt-9704-2012";

#[derive(Debug, Error)]
pub enum IngestError {
    #[error("读取源文件失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("规范预设无效：{0}")]
    Profile(#[from] ProfileError),
    #[error("解析源文档失败：{0}")]
    Parse(String),
    #[error("无法安全透传未建模元素（{block_id}）：{reason}")]
    UnsafePassthrough { block_id: String, reason: String },
    #[error("源文档不包含任何可见内容")]
    EmptyDocument,
}

#[derive(Debug, Clone)]
pub struct PlainTextIngestOptions {
    pub source_type: SourceType,
    pub original_file_name: Option<String>,
    pub profile_id: String,
    pub allow_strip_leading_layout_indent: bool,
    pub incognito: bool,
}

impl Default for PlainTextIngestOptions {
    fn default() -> Self {
        Self {
            source_type: SourceType::Clipboard,
            original_file_name: None,
            profile_id: DEFAULT_PROFILE_ID.to_string(),
            allow_strip_leading_layout_indent: true,
            incognito: false,
        }
    }
}

/// 根据规范化后的段落文本列表计算可见字符流 SHA-256 与字数
pub fn compute_text_stream_fingerprint(paragraphs: &[String]) -> (String, usize) {
    let joined = paragraphs.join("\n");
    let visible_char_count: usize = paragraphs.iter().map(|p| p.chars().count()).sum();
    let digest = Sha256::digest(joined.as_bytes());
    (hex::encode(digest), visible_char_count)
}

pub fn empty_table_cell_hash() -> String {
    hex::encode(Sha256::digest(b""))
}

pub fn default_session_dir(doc_id: &str) -> PathBuf {
    std::env::temp_dir()
        .join("duanwen-sessions")
        .join(doc_id)
}

pub fn ingest_txt_file(
    path: &Path,
    profile_id: Option<&str>,
    allow_strip_leading_layout_indent: bool,
    incognito: bool,
) -> Result<OfficialDocumentIR, IngestError> {
    let profile = get_builtin_profile(profile_id.unwrap_or(DEFAULT_PROFILE_ID))?;
    ingest_txt_file_with_profile(path, &profile, allow_strip_leading_layout_indent, incognito)
}

pub fn ingest_txt_file_with_profile(
    path: &Path,
    profile: &crate::profile::RegulationProfile,
    allow_strip_leading_layout_indent: bool,
    incognito: bool,
) -> Result<OfficialDocumentIR, IngestError> {
    let raw = std::fs::read_to_string(path)?;
    let original_file_name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    ingest_plain_text_with_profile(
        &raw,
        profile,
        PlainTextIngestOptions {
            source_type: SourceType::Txt,
            original_file_name,
            profile_id: profile.profile_id.clone(),
            allow_strip_leading_layout_indent,
            incognito,
        },
    )
}

pub fn ingest_plain_text(
    text: &str,
    options: PlainTextIngestOptions,
) -> Result<OfficialDocumentIR, IngestError> {
    let profile = get_builtin_profile(&options.profile_id)?;
    ingest_plain_text_with_profile(text, &profile, options)
}

pub fn ingest_plain_text_with_profile(
    text: &str,
    profile: &crate::profile::RegulationProfile,
    options: PlainTextIngestOptions,
) -> Result<OfficialDocumentIR, IngestError> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");

    let raw_paragraphs: Vec<String> = normalized
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.to_string())
        .collect();

    if raw_paragraphs.is_empty() {
        return Err(IngestError::EmptyDocument);
    }

    let canonical_paragraphs: Vec<String> = raw_paragraphs
        .iter()
        .map(|p| {
            if options.allow_strip_leading_layout_indent {
                strip_leading_layout_indent(p).to_string()
            } else {
                p.clone()
            }
        })
        .collect();

    let (visible_char_sha256, visible_char_count) =
        compute_text_stream_fingerprint(&canonical_paragraphs);

    let total = raw_paragraphs.len();
    let hints: Vec<RawParagraphHint> = raw_paragraphs
        .into_iter()
        .enumerate()
        .map(|(index_in_doc, raw_text)| RawParagraphHint {
            raw_text,
            is_bold: false,
            is_centered: false,
            font_size_half_pt: None,
            outline_lvl: None,
            has_word_num_pr: false,
            index_in_doc,
            total_paragraphs: total,
        })
        .collect();

    let classifier = DeterministicClassifier::for_profile_spec(
        profile,
        options.allow_strip_leading_layout_indent,
    );
    let classified = classifier.classify(&hints);

    let now = utc_timestamp_rfc3339();
    Ok(OfficialDocumentIR {
        schema_version: "1.2.0".to_string(),
        doc_id: Uuid::new_v4().to_string(),
        profile_id: profile.profile_id.clone(),
        incognito: options.incognito,
        integrity_policy: IntegrityPolicy {
            strict_no_content_mutation: true,
            allow_strip_leading_layout_indent: options.allow_strip_leading_layout_indent,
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
            source_type: options.source_type,
            original_file_name: options.original_file_name,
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

pub(crate) fn utc_timestamp_rfc3339() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}
