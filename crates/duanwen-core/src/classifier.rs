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
    pub regulation_mode: bool,
}

impl Default for DeterministicClassifier {
    fn default() -> Self {
        Self {
            allow_strip_leading_layout_indent: true,
            regulation_mode: false,
        }
    }
}

impl DeterministicClassifier {
    pub fn for_profile(profile_id: &str, allow_strip_leading_layout_indent: bool) -> Self {
        Self {
            allow_strip_leading_layout_indent,
            regulation_mode: profile_id == crate::profile::REGULATION_PROFILE_ID,
        }
    }

    pub fn for_profile_spec(
        profile: &crate::profile::RegulationProfile,
        allow_strip_leading_layout_indent: bool,
    ) -> Self {
        Self {
            allow_strip_leading_layout_indent,
            regulation_mode: profile.is_regulation_mode(),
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

        // 制度模式预扫描目录区范围：若存在“目录”标题且后续有章/节条目，目录区止于正文章/条起始行之前
        let toc_entry_range = if self.regulation_mode {
            detect_regulation_toc_range(hints)
        } else {
            None
        };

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

            let (role, numbering, confidence, mut diagnostics) = if self.regulation_mode {
                let in_toc = toc_entry_range.is_some_and(|(s, e)| idx >= s && idx < e);
                classify_regulation_one(probe, next_probe, idx, hint, &mut ctx, in_toc)
            } else {
                classify_one(probe, next_probe, idx, hint, &mut ctx)
            };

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

        let review_fixes = if self.regulation_mode {
            crate::classifier_fixes::run_regulation_hierarchy_and_review_checks(&mut text_blocks)
        } else {
            crate::classifier_fixes::run_hierarchy_and_review_checks(&mut text_blocks)
        };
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

/// 判断“目录”标题行（兼容“目录”“目 录”“目　录”）
pub fn is_toc_heading(s: &str) -> bool {
    let compact: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{3000}')
        .collect();
    compact == "目录"
}

/// 识别制度章标题前缀：`第一章`、`第十章` 等
pub fn parse_chapter_marker(s: &str) -> Option<(String, Option<u32>)> {
    parse_di_unit_marker(s, '章')
}

/// 识别制度节标题前缀：`第一节`、`第二节` 等
pub fn parse_section_marker(s: &str) -> Option<(String, Option<u32>)> {
    parse_di_unit_marker(s, '节')
}

/// 识别制度条文前缀：`第一条`、`第一百二十条` 等（排除“第一条至第五条”这类引用句）
pub fn parse_article_marker(s: &str) -> Option<(String, Option<u32>)> {
    let (marker, seq) = parse_di_unit_marker(s, '条')?;
    let rest = &s[marker.len()..];
    if rest.starts_with("至第")
        || rest.starts_with("、第")
        || rest.starts_with("和第")
        || rest.starts_with("或第")
        || rest.starts_with("规定")
    {
        return None;
    }
    Some((marker, seq))
}

fn parse_di_unit_marker(s: &str, unit: char) -> Option<(String, Option<u32>)> {
    let rest = s.strip_prefix('第')?;
    let unit_pos = rest.find(unit)?;
    let num_str = &rest[..unit_pos];
    if num_str.is_empty() || !num_str.chars().all(is_cn_numeral) {
        return None;
    }
    let num = parse_cn_numeral(num_str)?;
    let marker = format!("第{num_str}{unit}");
    Some((marker, Some(num)))
}

/// 预扫描制度文本中的目录条目区间 `[start, end)`（位于“目录”之后、正文章/条起始行之前）
fn detect_regulation_toc_range(hints: &[RawParagraphHint]) -> Option<(usize, usize)> {
    let toc_idx = hints
        .iter()
        .position(|h| is_toc_heading(strip_leading_layout_indent(&h.raw_text)))?;
    let start = toc_idx + 1;
    let mut end = start;
    let mut seen_ch1 = false;
    for (i, h) in hints.iter().enumerate().skip(start) {
        let p = strip_leading_layout_indent(&h.raw_text);
        if parse_article_marker(p).is_some() {
            break;
        }
        if let Some((_, seq)) = parse_chapter_marker(p) {
            if seq == Some(1) && seen_ch1 {
                break;
            }
            if seq == Some(1) {
                seen_ch1 = true;
            }
            end = i + 1;
            continue;
        }
        if parse_section_marker(p).is_some() {
            end = i + 1;
            continue;
        }
        break;
    }
    (end > start).then_some((start, end))
}

fn classify_regulation_one(
    probe: &str,
    next_probe: Option<&str>,
    idx: usize,
    hint: &RawParagraphHint,
    ctx: &mut ClassifierState,
    in_toc_entries: bool,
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

    // 2. “目录”二字及目录条目（章顶格、节缩进2字；不计入正文编号与 Word 目录级别）
    if !ctx.seen_body_or_heading && is_toc_heading(probe) {
        return (BlockRole::DocType, None, 0.97, Vec::new());
    }
    if in_toc_entries {
        return (BlockRole::Body, None, 0.95, Vec::new());
    }

    // 3. 文末成文日期与署名单位
    if near_end && is_cn_date(probe) {
        return (BlockRole::SignatureDate, None, 0.95, Vec::new());
    }
    if near_end
        && ctx.seen_body_or_heading
        && next_probe.is_some_and(is_cn_date)
        && char_len <= 36
        && !ends_with_sentence_punct(probe)
        && parse_chapter_marker(probe).is_none()
        && parse_section_marker(probe).is_none()
        && parse_article_marker(probe).is_none()
        && parse_h2_marker(probe).is_none()
        && parse_h3_marker(probe).is_none()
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

    // 5. 制度体例核心层级：章 -> H1，节 -> H2，条 -> NumberedPoint，项（一） -> H3，目 1. -> H4
    if let Some((marker, seq)) = parse_chapter_marker(probe) {
        ctx.seen_body_or_heading = true;
        return (
            BlockRole::H1,
            Some(NumberingMeta {
                marker,
                sequence_index: seq,
                source_format,
            }),
            0.98,
            Vec::new(),
        );
    }
    if let Some((marker, seq)) = parse_section_marker(probe) {
        ctx.seen_body_or_heading = true;
        return (
            BlockRole::H2,
            Some(NumberingMeta {
                marker,
                sequence_index: seq,
                source_format,
            }),
            0.97,
            Vec::new(),
        );
    }
    if let Some((marker, seq)) = parse_article_marker(probe) {
        ctx.seen_body_or_heading = true;
        return (
            BlockRole::NumberedPoint,
            Some(NumberingMeta {
                marker,
                sequence_index: seq,
                source_format,
            }),
            0.98,
            Vec::new(),
        );
    }

    // 6. 文首区域：制度名称（主标题）与正下方圆括号题注（审议通过日期、发布文号）
    if near_start {
        if !ctx.has_main_title
            && char_len <= 60
            && !ends_with_sentence_punct(probe)
            && !is_postscript(probe)
        {
            ctx.has_main_title = true;
            ctx.main_title_idx = Some(idx);
            return (BlockRole::MainTitle, None, 0.96, Vec::new());
        }
        if ctx.has_main_title
            && ctx.main_title_idx.is_some_and(|t| idx <= t + 2)
            && (is_postscript(probe) || probe.starts_with("——") || probe.starts_with('—'))
            && char_len <= 80
        {
            return (BlockRole::Subtitle, None, 0.96, Vec::new());
        }
    }

    // 7. 项（一）（二）-> H3（楷体_GB2312、3号、缩进2字、不列入目录）
    if let Some((marker, seq)) = parse_h2_marker(probe) {
        ctx.seen_body_or_heading = true;
        return (
            BlockRole::H3,
            Some(NumberingMeta {
                marker,
                sequence_index: seq,
                source_format,
            }),
            0.95,
            Vec::new(),
        );
    }

    // 8. 目 1. 2. -> H4（仿宋_GB2312、3号、缩进2字、不列入目录）
    if let Some((marker, seq)) = parse_h3_marker(probe) {
        ctx.seen_body_or_heading = true;
        return (
            BlockRole::H4,
            Some(NumberingMeta {
                marker,
                sequence_index: seq,
                source_format,
            }),
            0.94,
            Vec::new(),
        );
    }

    // 9. 款 / 正文自然段（不编号）
    ctx.seen_body_or_heading = true;
    (BlockRole::Body, None, 0.92, Vec::new())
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
    matches!(
        c,
        '零' | '〇' | '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十' | '百'
    )
}

fn cn_digit(c: char) -> Option<u32> {
    match c {
        '零' | '〇' => Some(0),
        '一' => Some(1),
        '二' => Some(2),
        '三' => Some(3),
        '四' => Some(4),
        '五' => Some(5),
        '六' => Some(6),
        '七' => Some(7),
        '八' => Some(8),
        '九' => Some(9),
        _ => None,
    }
}

/// 解析中文数字（支持 1..=999，如“一”“十二”“三十五”“一百零八”“二百二十”）
pub(crate) fn parse_cn_numeral(s: &str) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    let mut total: u32 = 0;
    let mut current: Option<u32> = None;
    for c in s.chars() {
        match c {
            '百' => {
                let d = current.take().unwrap_or(1);
                if d == 0 {
                    return None;
                }
                total += d * 100;
            }
            '十' => {
                let d = current.take().unwrap_or(1);
                if d == 0 {
                    return None;
                }
                total += d * 10;
            }
            '零' | '〇' => {
                current = Some(0);
            }
            _ => {
                let d = cn_digit(c)?;
                if current.is_some_and(|v| v > 0) {
                    return None;
                }
                current = Some(d);
            }
        }
    }
    total += current.unwrap_or(0);
    (total >= 1).then_some(total)
}

/// 格式化中文数字（支持 1..=999）
pub(crate) fn to_cn_numeral(n: u32) -> String {
    const DIGITS: [&str; 10] = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    if n == 0 || n > 999 {
        return n.to_string();
    }
    let hundreds = (n / 100) as usize;
    let tens = ((n % 100) / 10) as usize;
    let ones = (n % 10) as usize;
    let mut out = String::new();
    if hundreds > 0 {
        out.push_str(DIGITS[hundreds]);
        out.push('百');
        if tens == 0 && ones > 0 {
            out.push('零');
        }
    }
    if tens > 0 {
        if !(hundreds == 0 && tens == 1) {
            out.push_str(DIGITS[tens]);
        }
        out.push('十');
    }
    if ones > 0 {
        out.push_str(DIGITS[ones]);
    }
    out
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
