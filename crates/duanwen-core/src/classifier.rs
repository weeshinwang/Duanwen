use crate::ir::{
    BlockDiagnostic, BlockRole, BodyBlock, DiagnosticCode, DiagnosticSeverity, NumberingMeta,
    NumberingSourceFormat, ReviewFix, ReviewFixStatus, TextBlock,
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

/// 完整 19 角色确定性分类器：严守内容零增删，仅在允许时剥离段首纯布局缩进符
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
        let mut text_blocks: Vec<TextBlock> = Vec::with_capacity(hints.len());
        let mut ctx = ClassifierState::new(hints.len());

        for (idx, hint) in hints.iter().enumerate() {
            let content = if self.allow_strip_leading_layout_indent {
                strip_leading_layout_indent(&hint.raw_text).to_string()
            } else {
                hint.raw_text.clone()
            };
            let probe = strip_leading_layout_indent(&content);
            let next_probe = hints
                .get(idx + 1)
                .map(|h| strip_leading_layout_indent(&h.raw_text));

            let (role, numbering, confidence, mut diagnostics) =
                classify_one(probe, next_probe, idx, hint, &mut ctx);

            if confidence < 0.75 {
                diagnostics.push(BlockDiagnostic {
                    code: DiagnosticCode::LowConfidenceRole,
                    severity: DiagnosticSeverity::Warning,
                    message: "该段落角色判定把握较低，请人工核对".to_string(),
                });
            }

            text_blocks.push(TextBlock {
                id: format!("blk_{:04}", idx + 1),
                role,
                numbering,
                content,
                spans: Vec::new(),
                confidence,
                user_confirmed: false,
                diagnostics,
            });
        }

        let review_fixes = crate::classifier_fixes::run_hierarchy_and_review_checks(&mut text_blocks);
        let blocks = text_blocks.into_iter().map(BodyBlock::Text).collect();
        ClassificationOutput {
            blocks,
            review_fixes,
        }
    }
}

struct ClassifierState {
    total: usize,
    has_main_title: bool,
    main_title_idx: Option<usize>,
    seen_body_or_heading: bool,
    in_attachment_list: bool,
}

impl ClassifierState {
    fn new(total: usize) -> Self {
        Self {
            total,
            has_main_title: false,
            main_title_idx: None,
            seen_body_or_heading: false,
            in_attachment_list: false,
        }
    }
}

fn classify_one(
    probe: &str,
    next_probe: Option<&str>,
    idx: usize,
    hint: &RawParagraphHint,
    ctx: &mut ClassifierState,
) -> (BlockRole, Option<NumberingMeta>, f32, Vec<BlockDiagnostic>) {
    let source_format = if hint.has_word_num_pr {
        NumberingSourceFormat::WordNumPr
    } else {
        NumberingSourceFormat::PlainText
    };
    let char_len = probe.chars().count();
    let near_start = idx <= 6 && !ctx.seen_body_or_heading;
    let near_end = ctx.total >= 3 && idx + 3 >= ctx.total;

    // 1. 附件说明及后续附件条目
    if is_attachment_header(probe) {
        ctx.in_attachment_list = true;
        ctx.seen_body_or_heading = true;
        return (BlockRole::AttachmentList, None, 0.96, Vec::new());
    }
    if ctx.in_attachment_list {
        if parse_h3_marker(probe).is_some() && char_len <= 60 && !probe.ends_with('。') {
            return (BlockRole::AttachmentList, None, 0.91, Vec::new());
        }
        ctx.in_attachment_list = false;
    }

    // 2. 文末附注（如（此件公开发布）、（联系人：...））
    if near_end && is_postscript(probe) {
        return (BlockRole::Postscript, None, 0.94, Vec::new());
    }

    // 3. 成文日期与落款单位（文末）
    if near_end && is_cn_date(probe) {
        return (BlockRole::SignatureDate, None, 0.95, Vec::new());
    }
    if near_end
        && ctx.seen_body_or_heading
        && next_probe.is_some_and(is_cn_date)
        && char_len <= 36
        && !ends_with_sentence_punct(probe)
        && parse_h1_marker(probe).is_none()
        && parse_h2_marker(probe).is_none()
        && parse_h3_marker(probe).is_none()
        && parse_h4_marker(probe).is_none()
    {
        return (BlockRole::SignatureOrg, None, 0.93, Vec::new());
    }

    // 4. 图题 / 表题
    if is_figure_caption(probe) {
        ctx.seen_body_or_heading = true;
        return (BlockRole::FigureCaption, None, 0.93, Vec::new());
    }
    if is_table_caption(probe) {
        ctx.seen_body_or_heading = true;
        return (BlockRole::TableCaption, None, 0.93, Vec::new());
    }

    // 5. 四级结构标题
    if let Some((marker, seq)) = parse_h1_marker(probe) {
        ctx.seen_body_or_heading = true;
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
        ctx.seen_body_or_heading = true;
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
        ctx.seen_body_or_heading = true;
        // 带序号的点（以分号结尾，或含句末标点且为长句/多从句）：按规范不加粗，归入 numbered_point
        let is_sentence_point = probe.ends_with('；')
            || (ends_with_sentence_punct(probe)
                && (char_len > 28 || probe.contains('，') || probe.contains('。')));
        if is_sentence_point {
            return (
                BlockRole::NumberedPoint,
                Some(NumberingMeta {
                    marker,
                    sequence_index: seq,
                    source_format,
                }),
                0.92,
                Vec::new(),
            );
        }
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
        ctx.seen_body_or_heading = true;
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

    // 6. 文首区域：文种 / 主标题 / 副标题 / 署名单位 / 文首日期 / 主送机关
    if near_start {
        if !ctx.has_main_title && idx == 0 && is_doc_type_label(probe, next_probe) {
            return (BlockRole::DocType, None, 0.94, Vec::new());
        }
        if !ctx.has_main_title
            && char_len <= 56
            && (!ends_with_sentence_punct(probe) || probe.ends_with('。') && char_len <= 32 && hint.is_centered)
            && !is_addressee(probe)
        {
            ctx.has_main_title = true;
            ctx.main_title_idx = Some(idx);
            let conf = if probe.contains("关于") || hint.is_centered || idx == 0 {
                0.94
            } else {
                0.82
            };
            return (BlockRole::MainTitle, None, conf, Vec::new());
        }
        if ctx.has_main_title && (probe.starts_with("——") || probe.starts_with('—')) && char_len <= 48
        {
            return (BlockRole::Subtitle, None, 0.94, Vec::new());
        }
        if ctx.has_main_title && is_cn_date(probe) {
            return (BlockRole::DocDateHeader, None, 0.94, Vec::new());
        }
        if is_addressee(probe) {
            ctx.seen_body_or_heading = true;
            return (BlockRole::Addressee, None, 0.95, Vec::new());
        }
        if ctx.has_main_title
            && ctx.main_title_idx.is_some_and(|t| idx <= t + 2)
            && char_len <= 24
            && !ends_with_sentence_punct(probe)
            && (hint.is_centered || is_org_or_author_line(probe))
        {
            return (BlockRole::AuthorOrg, None, 0.88, Vec::new());
        }
    }

    // 7. 非标题条款要点与破折号要点
    ctx.seen_body_or_heading = true;
    if is_dash_point(probe) {
        return (BlockRole::DashPoint, None, 0.91, Vec::new());
    }
    if is_numbered_point(probe) {
        return (BlockRole::NumberedPoint, None, 0.90, Vec::new());
    }

    // 8. 短无标点孤立行降置信度提醒人工确认，否则归正文
    if char_len <= 18 && !ends_with_sentence_punct(probe) && !probe.contains('，') {
        return (BlockRole::Body, None, 0.68, Vec::new());
    }

    (BlockRole::Body, None, 0.90, Vec::new())
}

pub(crate) fn parse_h1_marker(s: &str) -> Option<(String, Option<u32>)> {
    let pos = s.find('、')?;
    let prefix = &s[..pos];
    if !prefix.is_empty() && prefix.chars().all(is_cn_numeral) {
        let marker = format!("{prefix}、");
        return Some((marker, parse_cn_numeral(prefix)));
    }
    None
}

pub(crate) fn parse_h2_marker(s: &str) -> Option<(String, Option<u32>)> {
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

pub(crate) fn parse_h3_marker(s: &str) -> Option<(String, Option<u32>)> {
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

pub(crate) fn parse_h4_marker(s: &str) -> Option<(String, Option<u32>)> {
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

pub(crate) fn is_cn_numeral(c: char) -> bool {
    matches!(c, '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十')
}

pub(crate) fn parse_cn_numeral(s: &str) -> Option<u32> {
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
        "十一" => Some(11),
        "十二" => Some(12),
        _ => None,
    }
}

pub(crate) fn to_cn_numeral(n: u32) -> String {
    match n {
        1 => "一".into(),
        2 => "二".into(),
        3 => "三".into(),
        4 => "四".into(),
        5 => "五".into(),
        6 => "六".into(),
        7 => "七".into(),
        8 => "八".into(),
        9 => "九".into(),
        10 => "十".into(),
        11 => "十一".into(),
        12 => "十二".into(),
        _ => n.to_string(),
    }
}

fn ends_with_sentence_punct(s: &str) -> bool {
    s.ends_with('。')
        || s.ends_with('；')
        || s.ends_with('：')
        || s.ends_with('！')
        || s.ends_with('？')
        || s.ends_with(':')
}

fn is_doc_type_label(s: &str, next_probe: Option<&str>) -> bool {
    if matches!(
        s,
        "内部报告" | "专题报告" | "专题汇报" | "工作简报" | "技术讲义" | "培训讲义" | "会议纪要"
    ) {
        return true;
    }
    let looks_like_type = s.chars().count() <= 24
        && !s.contains("关于")
        && (s.ends_with("讲义")
            || s.ends_with("报告")
            || s.ends_with("汇报")
            || s.ends_with("简报")
            || s.ends_with("纪要"));
    if !looks_like_type {
        return false;
    }
    next_probe.is_some_and(|n| {
        let nlen = n.chars().count();
        nlen > 0
            && nlen <= 56
            && !ends_with_sentence_punct(n)
            && !is_addressee(n)
            && parse_h1_marker(n).is_none()
    })
}

fn is_addressee(s: &str) -> bool {
    let len = s.chars().count();
    len <= 42 && (s.ends_with('：') || s.ends_with(':')) && !s.starts_with("附件")
}

fn ends_with_org_suffix(token: &str) -> bool {
    token.ends_with('部')
        || token.ends_with('处')
        || token.ends_with('科')
        || token.ends_with("办公室")
        || token.ends_with("委员会")
        || token.ends_with("中心")
        || token.ends_with("公司")
        || token.ends_with("集团")
        || token.ends_with("车间")
        || token.ends_with("研究院")
        || token.ends_with('局')
        || token.ends_with('厅')
}

fn is_org_or_author_line(s: &str) -> bool {
    if ends_with_org_suffix(s) {
        return true;
    }
    s.split_whitespace()
        .next()
        .is_some_and(ends_with_org_suffix)
}

fn is_cn_date(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.chars().count() > 20 || !trimmed.contains('年') || !trimmed.contains('月') {
        return false;
    }
    trimmed.ends_with('日') || trimmed.ends_with('月')
}

fn is_postscript(s: &str) -> bool {
    (s.starts_with('（') && s.ends_with('）')) || (s.starts_with('(') && s.ends_with(')'))
}

fn is_attachment_header(s: &str) -> bool {
    s.starts_with("附件：") || s.starts_with("附件:") || s.starts_with("附件1") || s.starts_with("附件 1")
}

fn is_figure_caption(s: &str) -> bool {
    (s.starts_with('图') || s.starts_with("附图"))
        && s.chars().count() <= 45
        && s.chars().any(|c| c.is_ascii_digit())
}

fn is_table_caption(s: &str) -> bool {
    (s.starts_with('表') || s.starts_with("附表"))
        && s.chars().count() <= 45
        && s.chars().any(|c| c.is_ascii_digit())
}

fn is_dash_point(s: &str) -> bool {
    s.starts_with("——")
        || s.starts_with("— ")
        || s.starts_with("- ")
        || s.starts_with("• ")
        || s.starts_with("· ")
}

fn is_numbered_point(s: &str) -> bool {
    let starts_cn_shi = s.starts_with("一是")
        || s.starts_with("二是")
        || s.starts_with("三是")
        || s.starts_with("四是")
        || s.starts_with("五是")
        || s.starts_with("第一，")
        || s.starts_with("第二，")
        || s.starts_with("第三，");
    let starts_circled = s.starts_with(|c: char| ('①'..='⑳').contains(&c));
    starts_cn_shi || starts_circled
}

pub fn make_pending_fix(
    fix_idx: usize,
    block_id: &str,
    rule_type: &str,
    before_text: String,
    after_text: String,
) -> ReviewFix {
    ReviewFix {
        fix_id: format!("fix_{fix_idx:04}"),
        block_id: block_id.to_string(),
        rule_type: rule_type.to_string(),
        before_text,
        after_text,
        status: ReviewFixStatus::Pending,
    }
}
