# 端文（Duanwen）· Monorepo 架构与 Rust 核心骨架

> 对应源码文件已同步保存在资源包的 `rust-skeleton/` 目录下，可直接复制到代码仓库启动开发。

## 一、Monorepo 与 Cargo Workspace 目录规划

```text
duanwen/
├── apps/
│   └── desktop/                         # Electron 外壳层
│       ├── main/                        # 主进程：GPU 退避、CSP 禁外联、Sidecar 托管、无痕清扫
│       ├── preload/                     # 最小白名单 contextBridge
│       └── renderer/                    # React + TS + Tailwind（纯净四栏 + 右纸双视图）
├── crates/                              # Rust Cargo Workspace
│   ├── duanwen-core/                    # 纯无头核心库（零平台 API 依赖，100% 可交叉编译与单测）
│   │   └── src/
│   │       ├── ir.rs                    # v1.2 语义 IR（含 RawPassthroughBlock 与可移动 FooterStampBlock）
│   │       ├── profile.rs               # 规范预设模型
│   │       ├── ingest/                  # .docx / .txt / .md 解析 + sourceFingerprint 计算
│   │       ├── classifier.rs            # BlockClassifier Trait + 确定性规则/树状层级状态机
│   │       ├── ooxml/                   # 洁净骨架 + quick-xml 声明式拼装
│   │       ├── integrity.rs             # 阶段 6.5 内容完整性守卫（Fail-Closed 四项核验）
│   │       └── storage.rs               # 自包含 .gdoc ZIP 工程包读写
│   ├── duanwen-daemon/                  # Electron 托管的常驻 Sidecar（stdin/stdout NDJSON）
│   ├── duanwen-win-worker/              # Windows 专用：DirectWrite 精确查字 + 免管理员装字 + 30s 超时 COM Worker
│   └── duanwen-linux-worker/            # 信创 Linux 专用：fontconfig 查字 + WPS Linux / LibreOffice 适配
├── profiles/
│   └── profiles.builtin.json
├── assets/
└── Cargo.toml
```

## 二、根目录 `Cargo.toml`

```toml
[workspace]
resolver = "2"
members = [
    "crates/duanwen-core",
    "crates/duanwen-daemon",
    "crates/duanwen-win-worker",
]

[workspace.package]
version = "0.1.0"
edition = "2021"

[workspace.dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
thiserror = "2"
zip = { version = "2", default-features = false, features = ["deflate"] }
quick-xml = "0.37"
calamine = "0.26"
sha2 = "0.10"
hex = "0.4"
uuid = { version = "1", features = ["v4", "serde"] }
```

## 三、核心语义 IR（`crates/duanwen-core/src/ir.rs`）

```rust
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
pub struct AttachmentItem {
    pub id: String,
    pub order_index: u32,
    pub title: String,
    pub file_type: String,
    pub asset_path: String,
    pub embed_mode: AttachmentEmbedMode,
    pub orientation: PageOrientation,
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
```

## 四、分类器扩展契约（`crates/duanwen-core/src/classifier.rs`）

```rust
use crate::ir::{BodyBlock, ReviewFix};

/// 输入给分类器的原始段落线索（含 .docx 原始视觉信号）
#[derive(Debug, Clone)]
pub struct RawParagraphHint {
    pub raw_text: String,
    pub is_bold: bool,
    pub is_centered: bool,
    pub font_size_half_pt: Option<u32>,
    pub outline_lvl: Option<u8>,
    pub has_word_num_pr: bool,
    pub index_in_doc: usize,
    pub total_paragraphs: usize,
}

pub struct ClassificationOutput {
    pub blocks: Vec<BodyBlock>,
    /// 严格只读体检建议，严禁在 classify 阶段改动 raw_text 字面
    pub review_fixes: Vec<ReviewFix>,
}

/// 分类引擎核心 Trait：v1.0 由纯确定性规则+状态机实现，预留未来扩展点
pub trait BlockClassifier: Send + Sync {
    fn classify(&self, hints: &[RawParagraphHint]) -> ClassificationOutput;
}
```

## 五、阶段 6.5 内容完整性守卫（`crates/duanwen-core/src/integrity.rs`）

```rust
use crate::ir::SourceFingerprint;
use std::path::Path;
use thiserror::Error;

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

#[derive(Debug, Clone)]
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

    if actual.visible_char_sha256 != expected.visible_char_sha256 {
        return Err(IntegrityViolation::TextMismatch {
            expected_chars: expected.visible_char_count,
            actual_chars: actual.visible_char_count,
            expected_hash: expected.visible_char_sha256.clone(),
            actual_hash: actual.visible_char_sha256,
        });
    }

    if actual.image_asset_hashes != expected.image_asset_hashes {
        return Err(IntegrityViolation::ImageMultisetMismatch {
            expected_count: expected.image_asset_hashes.len(),
            actual_count: actual.image_asset_hashes.len(),
        });
    }

    if actual.table_count != expected.table_count
        || actual.table_cell_text_sha256 != expected.table_cell_text_sha256
        || actual.formula_count != expected.formula_count
    {
        return Err(IntegrityViolation::StructuredElementMismatch {
            detail: format!(
                "tables: {}/{}, formulas: {}/{}",
                actual.table_count, expected.table_count,
                actual.formula_count, expected.formula_count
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

fn extract_docx_fingerprint(
    _path: &Path,
    _exclude_attachment_hashes: &[String],
) -> Result<SourceFingerprint, IntegrityViolation> {
    todo!("重解析刚生成的 word/document.xml、word/media/ 与脚注，排除新挂附件图片后计算真实指纹")
}

fn verify_no_dangling_rids(_path: &Path) -> Result<(), IntegrityViolation> {
    todo!("扫描 word/document.xml 与 word/_rels/document.xml.rels，确认透传节点的 rId 零悬空")
}
```
