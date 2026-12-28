use crate::classifier::{make_pending_fix, to_cn_numeral};
use crate::ir::{
    BlockDiagnostic, BlockRole, DiagnosticCode, DiagnosticSeverity, ReviewFix, TextBlock,
};

/// 树状层级状态机 + 全部 6 类严格只读体检建议生成（绝不修改 TextBlock.content）
pub fn run_hierarchy_and_review_checks(blocks: &mut [TextBlock]) -> Vec<ReviewFix> {
    let mut fixes: Vec<ReviewFix> = Vec::new();
    let mut fix_seq: usize = 0;

    let mut last_h1: Option<u32> = None;
    let mut last_h2: Option<u32> = None;
    let mut last_h3: Option<u32> = None;
    let mut last_h4: Option<u32> = None;

    for i in 0..blocks.len() {
        let role = blocks[i].role;
        let id = blocks[i].id.clone();
        let content = blocks[i].content.clone();
        let seq = blocks[i].numbering.as_ref().and_then(|n| n.sequence_index);
        let marker = blocks[i].numbering.as_ref().map(|n| n.marker.clone());

        // 1. 树状层级与跳号/重号检查
        match role {
            BlockRole::H1 => {
                check_sequence(
                    &mut blocks[i],
                    &mut fixes,
                    &mut fix_seq,
                    seq,
                    marker.as_deref(),
                    &mut last_h1,
                    |n| format!("{}、", to_cn_numeral(n)),
                );
                last_h2 = None;
                last_h3 = None;
                last_h4 = None;
            }
            BlockRole::H2 => {
                if last_h1.is_none() {
                    blocks[i].diagnostics.push(BlockDiagnostic {
                        code: DiagnosticCode::HierarchyJump,
                        severity: DiagnosticSeverity::Warning,
                        message: "二级标题前缺少一级标题，存在层级跳跃".to_string(),
                    });
                }
                check_sequence(
                    &mut blocks[i],
                    &mut fixes,
                    &mut fix_seq,
                    seq,
                    marker.as_deref(),
                    &mut last_h2,
                    |n| format!("（{}）", to_cn_numeral(n)),
                );
                last_h3 = None;
                last_h4 = None;
            }
            BlockRole::H3 => {
                if last_h2.is_none() {
                    blocks[i].diagnostics.push(BlockDiagnostic {
                        code: DiagnosticCode::HierarchyJump,
                        severity: DiagnosticSeverity::Warning,
                        message: "三级标题前缺少二级标题，存在层级跳跃".to_string(),
                    });
                }
                check_sequence(
                    &mut blocks[i],
                    &mut fixes,
                    &mut fix_seq,
                    seq,
                    marker.as_deref(),
                    &mut last_h3,
                    |n| format!("{n}."),
                );
                last_h4 = None;
            }
            BlockRole::H4 => {
                if last_h3.is_none() {
                    blocks[i].diagnostics.push(BlockDiagnostic {
                        code: DiagnosticCode::HierarchyJump,
                        severity: DiagnosticSeverity::Warning,
                        message: "四级标题前缺少三级标题，存在层级跳跃".to_string(),
                    });
                }
                check_sequence(
                    &mut blocks[i],
                    &mut fixes,
                    &mut fix_seq,
                    seq,
                    marker.as_deref(),
                    &mut last_h4,
                    |n| format!("（{n}）"),
                );
            }
            _ => {}
        }

        // 2. 标题正文混排（split_heading_and_body）与标题末标点（strip_heading_trailing_punct）
        let is_heading = matches!(
            role,
            BlockRole::MainTitle | BlockRole::H1 | BlockRole::H2 | BlockRole::H3 | BlockRole::H4
        );
        if is_heading {
            if let Some(split_after) = detect_heading_body_merge(&content, role) {
                blocks[i].diagnostics.push(BlockDiagnostic {
                    code: DiagnosticCode::HeadingBodyMerged,
                    severity: DiagnosticSeverity::Warning,
                    message: "标题与正文似乎合并在同一段，建议拆分为独立标题与正文".to_string(),
                });
                fix_seq += 1;
                fixes.push(make_pending_fix(
                    fix_seq,
                    &id,
                    "split_heading_and_body",
                    content.clone(),
                    split_after,
                ));
            } else if let Some(stripped) = detect_trailing_heading_punct(&content) {
                blocks[i].diagnostics.push(BlockDiagnostic {
                    code: DiagnosticCode::TrailingPunctuationOnHeading,
                    severity: DiagnosticSeverity::Warning,
                    message: "标题末尾不应保留句号或逗号等标点".to_string(),
                });
                fix_seq += 1;
                fixes.push(make_pending_fix(
                    fix_seq,
                    &id,
                    "strip_heading_trailing_punct",
                    content.clone(),
                    stripped,
                ));
            }
        }

        // 3. 发文字号年份括号规范（doc_year_brackets）
        if let Some(fixed_year) = detect_doc_year_brackets(&content) {
            fix_seq += 1;
            fixes.push(make_pending_fix(
                fix_seq,
                &id,
                "doc_year_brackets",
                content.clone(),
                fixed_year,
            ));
        }

        // 4. 半角括号转全角括号（halfwidth_to_fullwidth_parens）
        if let Some(fixed_parens) = detect_halfwidth_parens(&content) {
            fix_seq += 1;
            fixes.push(make_pending_fix(
                fix_seq,
                &id,
                "halfwidth_to_fullwidth_parens",
                content.clone(),
                fixed_parens,
            ));
        }

        // 5. 硬回车断行合并建议（merge_hard_wrap_line）
        if role == BlockRole::Body && i + 1 < blocks.len() && blocks[i + 1].role == BlockRole::Body
        {
            let next_content = &blocks[i + 1].content;
            if is_likely_hard_wrap(&content, next_content) {
                fix_seq += 1;
                fixes.push(make_pending_fix(
                    fix_seq,
                    &id,
                    "merge_hard_wrap_line",
                    format!("{content}\n{next_content}"),
                    format!("{content}{next_content}"),
                ));
            }
        }
    }

    fixes
}

/// 制度编写规范专属层级状态机与只读体检建议（严格零字面改动）：
/// - 章（H1）全篇连续、章号与章名间空一全角空格、两字章名中间空一全角空格（如“总　则”）
/// - 节（H2）章内连续、节号与节名间空一全角空格
/// - 条（NumberedPoint）全篇连续编号（跨章不重起）、条号后空一全角空格
/// - 项（H3：（一））与目（H4：1.）条/款内连续、目只能在项下、项不加顿号
/// - 款不编号、引用条文不写“第X章第Y条”、日期月日不编虚位、附件名后不加标点
pub fn run_regulation_hierarchy_and_review_checks(blocks: &mut [TextBlock]) -> Vec<ReviewFix> {
    let mut fixes: Vec<ReviewFix> = Vec::new();
    let mut fix_seq: usize = 0;

    let mut last_chapter: Option<u32> = None;
    let mut last_section: Option<u32> = None;
    let mut last_article: Option<u32> = None; // 全篇连续，跨章不重置
    let mut last_item: Option<u32> = None;
    let mut last_subitem: Option<u32> = None;

    for i in 0..blocks.len() {
        let role = blocks[i].role;
        let id = blocks[i].id.clone();
        let content = blocks[i].content.clone();
        let seq = blocks[i].numbering.as_ref().and_then(|n| n.sequence_index);
        let marker = blocks[i].numbering.as_ref().map(|n| n.marker.clone());

        match role {
            BlockRole::H1 => {
                check_sequence(
                    &mut blocks[i],
                    &mut fixes,
                    &mut fix_seq,
                    seq,
                    marker.as_deref(),
                    &mut last_chapter,
                    |n| format!("第{}章", to_cn_numeral(n)),
                );
                last_section = None;
                last_item = None;
                last_subitem = None;
                if let Some(fixed) = detect_regulation_chapter_spacing(&content, marker.as_deref()) {
                    fix_seq += 1;
                    fixes.push(make_pending_fix(
                        fix_seq,
                        &id,
                        "regulation_chapter_spacing",
                        content.clone(),
                        fixed,
                    ));
                }
            }
            BlockRole::H2 => {
                if last_chapter.is_none() {
                    blocks[i].diagnostics.push(BlockDiagnostic {
                        code: DiagnosticCode::HierarchyJump,
                        severity: DiagnosticSeverity::Warning,
                        message: "节标题仅设在章内，前文缺少章标题".to_string(),
                    });
                }
                check_sequence(
                    &mut blocks[i],
                    &mut fixes,
                    &mut fix_seq,
                    seq,
                    marker.as_deref(),
                    &mut last_section,
                    |n| format!("第{}节", to_cn_numeral(n)),
                );
                last_item = None;
                last_subitem = None;
                if let Some(fixed) = detect_regulation_unit_spacing(&content, marker.as_deref()) {
                    fix_seq += 1;
                    fixes.push(make_pending_fix(
                        fix_seq,
                        &id,
                        "regulation_section_spacing",
                        content.clone(),
                        fixed,
                    ));
                }
            }
            BlockRole::NumberedPoint => {
                if let Some(ref m) = marker {
                    if m.ends_with('条') {
                        check_continuous_article_sequence(
                            &mut blocks[i],
                            &mut fixes,
                            &mut fix_seq,
                            seq,
                            m,
                            &mut last_article,
                        );
                        last_item = None;
                        last_subitem = None;
                        if let Some(fixed) = detect_regulation_unit_spacing(&content, Some(m)) {
                            fix_seq += 1;
                            fixes.push(make_pending_fix(
                                fix_seq,
                                &id,
                                "regulation_article_spacing",
                                content.clone(),
                                fixed,
                            ));
                        }
                    }
                }
            }
            BlockRole::H3 => {
                check_sequence(
                    &mut blocks[i],
                    &mut fixes,
                    &mut fix_seq,
                    seq,
                    marker.as_deref(),
                    &mut last_item,
                    |n| format!("（{}）", to_cn_numeral(n)),
                );
                last_subitem = None;
                if let Some(fixed) = detect_regulation_item_dunhao(&content, marker.as_deref()) {
                    fix_seq += 1;
                    fixes.push(make_pending_fix(
                        fix_seq,
                        &id,
                        "regulation_item_marker",
                        content.clone(),
                        fixed,
                    ));
                }
            }
            BlockRole::H4 => {
                if last_item.is_none() {
                    blocks[i].diagnostics.push(BlockDiagnostic {
                        code: DiagnosticCode::HierarchyJump,
                        severity: DiagnosticSeverity::Warning,
                        message: "目（1. 2.）只能设在项（（一）（二））下面".to_string(),
                    });
                }
                check_sequence(
                    &mut blocks[i],
                    &mut fixes,
                    &mut fix_seq,
                    seq,
                    marker.as_deref(),
                    &mut last_subitem,
                    |n| format!("{n}."),
                );
            }
            BlockRole::Body => {
                last_item = None;
                last_subitem = None;
                if starts_with_numbered_kuan(&content) {
                    blocks[i].diagnostics.push(BlockDiagnostic {
                        code: DiagnosticCode::HierarchyJump,
                        severity: DiagnosticSeverity::Warning,
                        message: "制度体例中“款”不编号（一段即一款），不应写“第X款”".to_string(),
                    });
                }
            }
            _ => {}
        }

        // 标题末标点仅检查主标题、章标题（H1）、节标题（H2）；项（H3）/目（H4）为条文句末可带分号/句号
        if matches!(role, BlockRole::MainTitle | BlockRole::H1 | BlockRole::H2) {
            if let Some(stripped) = detect_trailing_heading_punct(&content) {
                blocks[i].diagnostics.push(BlockDiagnostic {
                    code: DiagnosticCode::TrailingPunctuationOnHeading,
                    severity: DiagnosticSeverity::Warning,
                    message: "标题末尾不应保留句号或逗号等标点".to_string(),
                });
                fix_seq += 1;
                fixes.push(make_pending_fix(
                    fix_seq,
                    &id,
                    "strip_heading_trailing_punct",
                    content.clone(),
                    stripped,
                ));
            }
        }

        // 附件说明名称后不加标点
        if role == BlockRole::AttachmentList {
            if let Some(stripped) = detect_trailing_heading_punct(&content) {
                fix_seq += 1;
                fixes.push(make_pending_fix(
                    fix_seq,
                    &id,
                    "strip_attachment_trailing_punct",
                    content.clone(),
                    stripped,
                ));
            }
        }

        // 违规跨章条文引用（“第X章第Y条”）提醒
        if contains_chapter_article_ref(&content) {
            blocks[i].diagnostics.push(BlockDiagnostic {
                code: DiagnosticCode::HierarchyJump,
                severity: DiagnosticSeverity::Info,
                message: "引用条文只写“第X条”“本条”“前款”“第（一）项”，不写章号".to_string(),
            });
        }

        // 日期月、日不编虚位零（如 2026年12月08日 -> 2026年12月8日）
        if let Some(fixed_date) = detect_date_leading_zero(&content) {
            fix_seq += 1;
            fixes.push(make_pending_fix(
                fix_seq,
                &id,
                "regulation_date_leading_zero",
                content.clone(),
                fixed_date,
            ));
        }

        if let Some(fixed_year) = detect_doc_year_brackets(&content) {
            fix_seq += 1;
            fixes.push(make_pending_fix(
                fix_seq,
                &id,
                "doc_year_brackets",
                content.clone(),
                fixed_year,
            ));
        }

        if let Some(fixed_parens) = detect_halfwidth_parens(&content) {
            fix_seq += 1;
            fixes.push(make_pending_fix(
                fix_seq,
                &id,
                "halfwidth_to_fullwidth_parens",
                content.clone(),
                fixed_parens,
            ));
        }
    }

    fixes
}

fn check_continuous_article_sequence(
    block: &mut TextBlock,
    fixes: &mut Vec<ReviewFix>,
    fix_seq: &mut usize,
    seq: Option<u32>,
    marker: &str,
    last_article: &mut Option<u32>,
) {
    let Some(curr) = seq else {
        return;
    };
    let expected = last_article.map(|p| p + 1).unwrap_or(1);
    if curr != expected {
        let is_restart = last_article.is_some() && curr <= last_article.unwrap();
        let (code, msg) = if is_restart {
            (
                DiagnosticCode::DuplicateNumbering,
                format!(
                    "条号应全篇连续编号、跨章不重起（预期第{}条，实际为第{}条）",
                    to_cn_numeral(expected),
                    to_cn_numeral(curr)
                ),
            )
        } else {
            (
                DiagnosticCode::SkippedNumbering,
                format!(
                    "条号跳号（预期第{}条，实际为第{}条），建议核对编号",
                    to_cn_numeral(expected),
                    to_cn_numeral(curr)
                ),
            )
        };
        block.diagnostics.push(BlockDiagnostic {
            code,
            severity: DiagnosticSeverity::Warning,
            message: msg,
        });
        let suggested = format!("第{}条", to_cn_numeral(expected));
        let after = block.content.replacen(marker, &suggested, 1);
        if after != block.content {
            *fix_seq += 1;
            fixes.push(make_pending_fix(
                *fix_seq,
                &block.id,
                "renumber_sequence",
                block.content.clone(),
                after,
            ));
        }
    }
    *last_article = Some(expected.max(curr));
}

/// 章号与章名间空一全角空格；章名恰为两字时中间空一全角空格（如“第一章　总　则”）
fn detect_regulation_chapter_spacing(content: &str, marker: Option<&str>) -> Option<String> {
    let m = marker?;
    let rest = content.strip_prefix(m)?;
    let title_compact: String = rest
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{3000}')
        .collect();
    if title_compact.is_empty() {
        return None;
    }
    let title_chars: Vec<char> = title_compact.chars().collect();
    let expected = if title_chars.len() == 2 {
        format!("{m}\u{3000}{}\u{3000}{}", title_chars[0], title_chars[1])
    } else {
        let trimmed = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{3000}');
        format!("{m}\u{3000}{trimmed}")
    };
    (expected != content).then_some(expected)
}

/// 节号/条号后空一全角空格（如“第一条　为规范……”）
fn detect_regulation_unit_spacing(content: &str, marker: Option<&str>) -> Option<String> {
    let m = marker?;
    let rest = content.strip_prefix(m)?;
    let trimmed = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{3000}');
    if trimmed.is_empty() {
        return None;
    }
    let expected = format!("{m}\u{3000}{trimmed}");
    (expected != content).then_some(expected)
}

/// 项序号（一）（二）后不加顿号
fn detect_regulation_item_dunhao(content: &str, marker: Option<&str>) -> Option<String> {
    let m = marker?;
    let rest = content.strip_prefix(m)?;
    if let Some(after) = rest.strip_prefix('、') {
        return Some(format!("{m}{after}"));
    }
    None
}

fn starts_with_numbered_kuan(content: &str) -> bool {
    let Some(rest) = content.strip_prefix('第') else {
        return false;
    };
    let Some(pos) = rest.find('款') else {
        return false;
    };
    let num = &rest[..pos];
    !num.is_empty() && num.chars().all(crate::classifier::is_cn_numeral)
}

fn contains_chapter_article_ref(content: &str) -> bool {
    let mut search = content;
    while let Some(pos) = search.find("章第") {
        let before = &search[..pos];
        let after = &search[pos + "章第".len()..];
        let has_di_before = before
            .rfind('第')
            .map(|d| {
                let mid = &before[d + '第'.len_utf8()..];
                !mid.is_empty() && mid.chars().all(crate::classifier::is_cn_numeral)
            })
            .unwrap_or(false);
        let has_tiao_after = after
            .find('条')
            .map(|t| {
                let mid = &after[..t];
                !mid.is_empty() && mid.chars().all(crate::classifier::is_cn_numeral)
            })
            .unwrap_or(false);
        if has_di_before && has_tiao_after {
            return true;
        }
        search = after;
    }
    false
}

/// 去除中文日期中的虚位零（如 2026年03月08日 -> 2026年3月8日）
fn detect_date_leading_zero(content: &str) -> Option<String> {
    if !content.contains('年') || !content.contains('月') {
        return None;
    }
    let chars: Vec<char> = content.chars().collect();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    let mut changed = false;
    while i < chars.len() {
        // 匹配 `年0[1-9]月` 或 `月0[1-9]日`
        if (chars[i] == '年' || chars[i] == '月')
            && i + 3 < chars.len()
            && chars[i + 1] == '0'
            && ('1'..='9').contains(&chars[i + 2])
            && ((chars[i] == '年' && chars[i + 3] == '月')
                || (chars[i] == '月' && chars[i + 3] == '日'))
        {
            out.push(chars[i]);
            out.push(chars[i + 2]);
            out.push(chars[i + 3]);
            i += 4;
            changed = true;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    changed.then_some(out)
}

fn check_sequence<F>(
    block: &mut TextBlock,
    fixes: &mut Vec<ReviewFix>,
    fix_seq: &mut usize,
    seq: Option<u32>,
    marker: Option<&str>,
    last_seq: &mut Option<u32>,
    format_marker: F,
) where
    F: Fn(u32) -> String,
{
    let Some(curr) = seq else {
        return;
    };
    let expected = last_seq.map(|p| p + 1).unwrap_or(1);
    if let Some(prev) = *last_seq {
        if curr == prev {
            block.diagnostics.push(BlockDiagnostic {
                code: DiagnosticCode::DuplicateNumbering,
                severity: DiagnosticSeverity::Warning,
                message: format!("序号重复（与前一项同为第 {curr} 项），建议核对编号"),
            });
            if let Some(m) = marker {
                let suggested_marker = format_marker(expected);
                let after = block.content.replacen(m, &suggested_marker, 1);
                if after != block.content {
                    *fix_seq += 1;
                    fixes.push(make_pending_fix(
                        *fix_seq,
                        &block.id,
                        "renumber_sequence",
                        block.content.clone(),
                        after,
                    ));
                }
            }
            *last_seq = Some(curr);
            return;
        }
    }
    if curr > expected {
        block.diagnostics.push(BlockDiagnostic {
            code: DiagnosticCode::SkippedNumbering,
            severity: DiagnosticSeverity::Warning,
            message: format!("序号跳号（预期第 {expected} 项，实际为第 {curr} 项），建议核对编号"),
        });
        if let Some(m) = marker {
            let suggested_marker = format_marker(expected);
            let after = block.content.replacen(m, &suggested_marker, 1);
            if after != block.content {
                *fix_seq += 1;
                fixes.push(make_pending_fix(
                    *fix_seq,
                    &block.id,
                    "renumber_sequence",
                    block.content.clone(),
                    after,
                ));
            }
        }
    }
    *last_seq = Some(curr);
}

fn detect_heading_body_merge(content: &str, role: BlockRole) -> Option<String> {
    if role == BlockRole::MainTitle {
        return None;
    }
    let pos = content.find('。')?;
    let head = &content[..pos];
    let tail = content[pos + '。'.len_utf8()..].trim_start();
    if !tail.is_empty() && head.chars().count() <= 30 && tail.chars().count() >= 6 {
        return Some(format!("{head}\n{tail}"));
    }
    None
}

fn detect_trailing_heading_punct(content: &str) -> Option<String> {
    let trimmed = content.trim_end();
    if let Some(stripped) = trimmed.strip_suffix(['。', '，', '；', '、', '：']) {
        if !stripped.is_empty() {
            return Some(stripped.to_string());
        }
    }
    None
}

fn detect_doc_year_brackets(content: &str) -> Option<String> {
    let chars: Vec<char> = content.chars().collect();
    if chars.len() < 7 {
        return None;
    }
    let mut out = String::new();
    let mut i = 0;
    let mut changed = false;
    while i < chars.len() {
        let is_open = matches!(chars[i], '[' | '(' | '【' | '（');
        if is_open && i + 6 < chars.len() {
            let is_4_digits = chars[i + 1..i + 5].iter().all(|c| c.is_ascii_digit());
            let is_close = matches!(chars[i + 5], ']' | ')' | '】' | '）');
            let followed_by_num_hao = chars[i + 6..].iter().take(6).any(|&c| c == '号');
            if is_4_digits && is_close && followed_by_num_hao {
                out.push('〔');
                for &d in &chars[i + 1..i + 5] {
                    out.push(d);
                }
                out.push('〕');
                i += 6;
                changed = true;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    changed.then_some(out)
}

fn detect_halfwidth_parens(content: &str) -> Option<String> {
    if !content.contains('(') && !content.contains(')') {
        return None;
    }
    // Skip doc-number year brackets handled by doc_year_brackets when those are the only parens
    let candidate = content.replace('(', "（").replace(')', "）");
    if candidate != content && content.chars().any(|c| !c.is_ascii()) {
        Some(candidate)
    } else {
        None
    }
}

fn is_likely_hard_wrap(curr: &str, next: &str) -> bool {
    let curr_trim = curr.trim_end();
    let curr_len = curr_trim.chars().count();
    let next_len = next.trim().chars().count();
    if curr_len < 12 || next_len < 4 {
        return false;
    }
    let ends_complete = curr_trim.ends_with([
        '。', '！', '？', '：', '；', '”', '’', '）', '》', '.', '!', '?', ':', ';',
    ]);
    !ends_complete
}
