use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficialDocumentIR {
    pub schema_version: String, // "1.2.0"
    pub doc_id: String,
    pub profile_id: String,
    pub incognito: bool,
    pub integrity_policy: IntegrityPolicy,
    pub source_fingerprint: SourceFingerprint,
    pub user_explicit_edits_count: u64,
    pub metadata: DocumentMetadata,
    pub header_block: HeaderBlock,
    pub body_blocks: Vec<BodyBlock>,
    pub review_fixes: Vec<ReviewFix>,
    pub attachments: Vec<AttachmentItem>,
    pub export_options: ExportOptions,
}

/// P0 强制架构不变量配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityPolicy {
    pub strict_no_content_mutation: bool,     // 恒为 true
    pub allow_strip_leading_layout_indent: bool,
    pub auto_apply_review_fixes: bool,        // 恒为 false（严禁静默改字面）
    pub on_unrecognized_node: UnrecognizedNodePolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnrecognizedNodePolicy {
    PassthroughOrBlock,
}

/// 源文件导入瞬间的内容指纹，用于阶段 6.5 Fail-Closed 校验
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceFingerprint {
    pub visible_char_sha256: String,
    pub visible_char_count: usize,
    pub image_asset_hashes: Vec<String>,
    pub table_cell_text_sha256: String,
    pub table_count: usize,
    pub formula_count: usize,
    pub passthrough_node_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMetadata {
    pub source_type: SourceType,
    pub original_file_name: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    Docx,
    DocConverted,
    Txt,
    Md,
    Clipboard,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HeaderBlock {
    pub enabled: bool,
    pub template_id: Option<String>,
    pub copy_number: Option<String>,
    pub security_level: Option<String>,
    pub urgency: Option<String>,
    pub issuing_org_banner: Option<String>,
    pub doc_number: Option<String>,
    pub signatory: Option<String>,
}

/// 文档流主体块（支持正文文本、非文本锚点、未知节点透传以及可移动版记）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BodyBlock {
    Text(TextBlock),
    EmbeddedTable(EmbeddedTableBlock),
    EmbeddedImage(EmbeddedImageBlock),
    EmbeddedFormula(EmbeddedFormulaBlock),
    RawPassthrough(RawPassthroughBlock),
    FooterStamp(FooterStampBlock),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextBlock {
    pub id: String,
    pub role: BlockRole,
    pub numbering: Option<NumberingMeta>,
    pub content: String,
    pub spans: Vec<InlineSpan>,
    pub confidence: f32,
    pub user_confirmed: bool,
    #[serde(default)]
    pub diagnostics: Vec<BlockDiagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockRole {
    Body,
    H1,
    H2,
    H3,
    H4,
    NumberedPoint,
    DashPoint,
    AttachmentList,
    FigureCaption,
    TableCaption,
    DocType,
    MainTitle,
    Subtitle,
    AuthorOrg,
    DocDateHeader,
    Addressee,
    SignatureOrg,
    SignatureDate,
    Postscript,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NumberingMeta {
    pub marker: String,
    pub sequence_index: Option<u32>,
    pub source_format: NumberingSourceFormat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberingSourceFormat {
    PlainText,
    #[serde(rename = "word_numPr")]
    WordNumPr,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineSpan {
    pub start: usize,
    pub end: usize,
    pub kind: InlineSpanKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InlineSpanKind {
    LeadBold,
    InlineBold,
    Sup,
    Sub,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockDiagnostic {
    pub code: DiagnosticCode,
    pub severity: DiagnosticSeverity,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DiagnosticCode {
    LowConfidenceRole,
    SkippedNumbering,
    DuplicateNumbering,
    HierarchyJump,
    HeadingBodyMerged,
    TrailingPunctuationOnHeading,
    UncachedExcelFormula,
    UnacceptedTrackChanges,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Warning,
    Info,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedTableBlock {
    pub id: String,
    pub fragment_path: String,
    pub rows: usize,
    pub cols: usize,
    pub preview_summary: Option<String>,
    pub normalize_style: bool,
    pub caption_block_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedImageBlock {
    pub id: String,
    pub asset_path: String,
    pub width_px: u32,
    pub height_px: u32,
    pub fit_to_text_width: bool,
    pub caption_block_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedFormulaBlock {
    pub id: String,
    pub fragment_path: String,
    pub preview_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawPassthroughBlock {
    pub id: String,
    pub ooxml_tag: String,
    pub fragment_path: String,
    pub related_assets: Vec<String>,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FooterStampBlock {
    pub id: String,
    pub enabled: bool,
    pub cc_org: Option<String>,
    pub printing_org: Option<String>,
    pub printing_date: Option<String>,
    pub insert_section_break_after: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewFix {
    pub fix_id: String,
    pub block_id: String,
    pub rule_type: String,
    pub before_text: String,
    pub after_text: String,
    pub status: ReviewFixStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewFixStatus {
    Pending,
    Accepted,
    Ignored,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcelAttachmentMeta {
    pub selected_sheets: Vec<String>,
    pub max_cols: usize,
    pub has_charts_or_drawings: bool,
    pub has_uncached_formulas: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentItem {
    pub id: String,
    pub order_index: u32,
    pub title: String,
    pub file_type: String,
    pub asset_path: String,
    pub embed_mode: AttachmentEmbedMode,
    pub orientation: PageOrientation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excel_meta: Option<ExcelAttachmentMeta>,
    pub landscape_page_number_mode: LandscapePageNumberMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentEmbedMode {
    NativeWordTable,
    ComHdImage,
    StandaloneRenamedFile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageOrientation {
    Auto,
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandscapePageNumberMode {
    ProfileDefault,
    GbtRotated90Margin,
    StandardBottomOuter,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    pub package_mode: String,
    pub emit_native_numbering: bool,
    pub generate_pdf: bool,
    pub com_engine_priority: String,
}
