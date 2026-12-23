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
