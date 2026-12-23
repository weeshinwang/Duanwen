use crate::ir::{
    BlockDiagnostic, BlockRole, BodyBlock, DiagnosticCode, DiagnosticSeverity, NumberingMeta,
    NumberingSourceFormat, ReviewFix, TextBlock,
};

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

/// T1 基础确定性分类器：严守内容零增删，仅在允许时剥离段首纯布局缩进符
#[derive(Debug, Clone)]
pub struct DeterministicClassifier {
    pub allow_strip_leading_layout_indent: bool,
}

impl Default for DeterministicClassifier {
    fn default() -> Self {
        Self {
            allow_strip_leading_layout_indent: true,
        }
    }
}

pub fn strip_leading_layout_indent(text: &str) -> &str {
    text.trim_start_matches(|c| c == ' ' || c == '\u{3000}' || c == '\t')
}

impl BlockClassifier for DeterministicClassifier {
    fn classify(&self, hints: &[RawParagraphHint]) -> ClassificationOutput {
        let mut blocks = Vec::with_capacity(hints.len());
        let mut has_main_title = false;

        for (idx, hint) in hints.iter().enumerate() {
            let content = if self.allow_strip_leading_layout_indent {
                strip_leading_layout_indent(&hint.raw_text).to_string()
            } else {
                hint.raw_text.clone()
            };

            let probe = strip_leading_layout_indent(&content);
            let (role, numbering, confidence, mut diagnostics) =
                classify_paragraph(probe, idx, &mut has_main_title, hint.has_word_num_pr);

            if confidence < 0.75 {
                diagnostics.push(BlockDiagnostic {
                    code: DiagnosticCode::LowConfidenceRole,
                    severity: DiagnosticSeverity::Warning,
                    message: "该段落角色判定把握较低，请核对层级".to_string(),
                });
            }

            blocks.push(BodyBlock::Text(TextBlock {
                id: format!("blk_{:04}", idx + 1),
                role,
                numbering,
                content,
                spans: Vec::new(),
                confidence,
                user_confirmed: false,
                diagnostics,
            }));
        }

        ClassificationOutput {
            blocks,
            review_fixes: Vec::new(),
        }
    }
}

fn classify_paragraph(
    probe: &str,
    idx: usize,
    has_main_title: &mut bool,
    has_word_num_pr: bool,
) -> (BlockRole, Option<NumberingMeta>, f32, Vec<BlockDiagnostic>) {
    let source_format = if has_word_num_pr {
        NumberingSourceFormat::WordNumPr
    } else {
        NumberingSourceFormat::PlainText
    };

    if let Some((marker, seq)) = parse_h1_marker(probe) {
        return (
            BlockRole::H1,
            Some(NumberingMeta {
                marker,
                sequence_index: seq,
                source_format,
            }),
            0.96,
            Vec::new(),
        );
    }

    if let Some((marker, seq)) = parse_h2_marker(probe) {
        return (
            BlockRole::H2,
            Some(NumberingMeta {
                marker,
                sequence_index: seq,
                source_format,
            }),
            0.95,
            Vec::new(),
        );
    }

    if let Some((marker, seq)) = parse_h3_marker(probe) {
        return (
            BlockRole::H3,
            Some(NumberingMeta {
                marker,
                sequence_index: seq,
                source_format,
            }),
            0.92,
            Vec::new(),
        );
    }

    if let Some((marker, seq)) = parse_h4_marker(probe) {
        return (
            BlockRole::H4,
            Some(NumberingMeta {
                marker,
                sequence_index: seq,
                source_format,
            }),
            0.92,
            Vec::new(),
        );
    }

    let char_len = probe.chars().count();
    let ends_with_sentence_punct = probe.ends_with('。')
        || probe.ends_with('；')
        || probe.ends_with('：')
        || probe.ends_with('！')
        || probe.ends_with('？');

    if !*has_main_title && idx == 0 && char_len <= 50 && !ends_with_sentence_punct {
        *has_main_title = true;
        return (BlockRole::MainTitle, None, 0.94, Vec::new());
    }

    (BlockRole::Body, None, 0.90, Vec::new())
}

fn parse_h1_marker(s: &str) -> Option<(String, Option<u32>)> {
    let pos = s.find('、')?;
    let prefix = &s[..pos];
    if !prefix.is_empty() && prefix.chars().all(is_cn_numeral) {
        let marker = format!("{prefix}、");
        return Some((marker, parse_cn_numeral(prefix)));
    }
    None
}

fn parse_h2_marker(s: &str) -> Option<(String, Option<u32>)> {
    let (open, close) = if s.starts_with('（') {
        ('（', '）')
    } else if s.starts_with('(') {
        ('(', ')')
    } else {
        return None;
    };
    let rest = &s[open.len_utf8()..];
    let end = rest.find(close)?;
    let inner = &rest[..end];
    if !inner.is_empty() && inner.chars().all(is_cn_numeral) {
        let marker = format!("{open}{inner}{close}");
        return Some((marker, parse_cn_numeral(inner)));
    }
    None
}

fn parse_h3_marker(s: &str) -> Option<(String, Option<u32>)> {
    let digits_len = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len == 0 || digits_len > 3 {
        return None;
    }
    let after = &s[digits_len..];
    let sep = if after.starts_with('.') {
        "."
    } else if after.starts_with('、') {
        "、"
    } else {
        return None;
    };
    let rest = &after[sep.len()..];
    if rest.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let num = s[..digits_len].parse::<u32>().ok().filter(|&n| n >= 1);
    Some((format!("{}{}", &s[..digits_len], sep), num))
}

fn parse_h4_marker(s: &str) -> Option<(String, Option<u32>)> {
    let (open, close) = if s.starts_with('（') {
        ('（', '）')
    } else if s.starts_with('(') {
        ('(', ')')
    } else {
        return None;
    };
    let rest = &s[open.len_utf8()..];
    let end = rest.find(close)?;
    let inner = &rest[..end];
    if !inner.is_empty() && inner.len() <= 3 && inner.bytes().all(|b| b.is_ascii_digit()) {
        let num = inner.parse::<u32>().ok().filter(|&n| n >= 1);
        return Some((format!("{open}{inner}{close}"), num));
    }
    None
}

fn is_cn_numeral(c: char) -> bool {
    matches!(c, '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十')
}

fn parse_cn_numeral(s: &str) -> Option<u32> {
    match s {
        "一" => Some(1),
        "二" => Some(2),
        "三" => Some(3),
        "四" => Some(4),
        "五" => Some(5),
        "六" => Some(6),
        "七" => Some(7),
        "八" => Some(8),
        "九" => Some(9),
        "十" => Some(10),
        _ => None,
    }
}
