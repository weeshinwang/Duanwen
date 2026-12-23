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
