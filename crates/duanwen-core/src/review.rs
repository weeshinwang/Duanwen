use crate::ingest::compute_text_stream_fingerprint;
use crate::ir::{
    BlockRole, BodyBlock, FooterStampBlock, HeaderBlock, OfficialDocumentIR, ReviewFixStatus,
    SourceFingerprint, TextBlock,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReviewFixError {
    #[error("未找到编号为 {0} 的体检建议")]
    FixNotFound(String),
    #[error("体检建议 {0} 已处理，不能重复操作")]
    AlreadyHandled(String),
    #[error("目标段落 {0} 不存在或不是文本段落")]
    BlockNotFound(String),
}

/// 显式处理单条只读体检建议：仅在 accept=true 时改动字面并递增 userExplicitEditsCount
pub fn apply_review_fix(
    ir: &mut OfficialDocumentIR,
    fix_id: &str,
    accept: bool,
) -> Result<(), ReviewFixError> {
    let fix_idx = ir
        .review_fixes
        .iter()
        .position(|f| f.fix_id == fix_id)
        .ok_or_else(|| ReviewFixError::FixNotFound(fix_id.to_string()))?;

    if !matches!(ir.review_fixes[fix_idx].status, ReviewFixStatus::Pending) {
        return Err(ReviewFixError::AlreadyHandled(fix_id.to_string()));
    }

    if !accept {
        ir.review_fixes[fix_idx].status = ReviewFixStatus::Ignored;
        return Ok(());
    }

    let fix = ir.review_fixes[fix_idx].clone();
    let block_pos = ir
        .body_blocks
        .iter()
        .position(|b| matches!(b, BodyBlock::Text(tb) if tb.id == fix.block_id))
        .ok_or_else(|| ReviewFixError::BlockNotFound(fix.block_id.clone()))?;

    match fix.rule_type.as_str() {
        "split_heading_and_body" => {
            if let Some((head, tail)) = fix.after_text.split_once('\n') {
                if let BodyBlock::Text(ref mut tb) = ir.body_blocks[block_pos] {
                    tb.content = head.to_string();
                    tb.diagnostics.clear();
                }
                let new_body = TextBlock {
                    id: format!("{}_split", fix.block_id),
                    role: BlockRole::Body,
                    numbering: None,
                    content: tail.to_string(),
                    spans: Vec::new(),
                    confidence: 0.95,
                    user_confirmed: true,
                    diagnostics: Vec::new(),
                };
                ir.body_blocks.insert(block_pos + 1, BodyBlock::Text(new_body));
            }
        }
        "merge_hard_wrap_line" => {
            if let BodyBlock::Text(ref mut tb) = ir.body_blocks[block_pos] {
                tb.content = fix.after_text.clone();
                tb.user_confirmed = true;
            }
            if block_pos + 1 < ir.body_blocks.len()
                && matches!(ir.body_blocks[block_pos + 1], BodyBlock::Text(_))
            {
                ir.body_blocks.remove(block_pos + 1);
            }
        }
        _ => {
            if let BodyBlock::Text(ref mut tb) = ir.body_blocks[block_pos] {
                if tb.content == fix.before_text {
                    tb.content = fix.after_text.clone();
                } else if tb.content.contains(&fix.before_text) {
                    tb.content = tb.content.replacen(&fix.before_text, &fix.after_text, 1);
                } else {
                    tb.content =
                        apply_minimal_text_diff(&tb.content, &fix.before_text, &fix.after_text);
                }
                tb.user_confirmed = true;
            }
        }
    }

    ir.review_fixes[fix_idx].status = ReviewFixStatus::Accepted;
    ir.user_explicit_edits_count += 1;
    Ok(())
}

/// 当同一段落上连续采纳多条不同规则建议时，按 before_text -> after_text 的最小差异补丁应用
fn apply_minimal_text_diff(current: &str, before: &str, after: &str) -> String {
    let b_chars: Vec<char> = before.chars().collect();
    let a_chars: Vec<char> = after.chars().collect();

    let mut prefix = 0usize;
    while prefix < b_chars.len() && prefix < a_chars.len() && b_chars[prefix] == a_chars[prefix] {
        prefix += 1;
    }

    let mut b_end = b_chars.len();
    let mut a_end = a_chars.len();
    while b_end > prefix && a_end > prefix && b_chars[b_end - 1] == a_chars[a_end - 1] {
        b_end -= 1;
        a_end -= 1;
    }

    let removed: String = b_chars[prefix..b_end].iter().collect();
    let inserted: String = a_chars[prefix..a_end].iter().collect();

    // 纯后缀变更（如去标题末尾句号）
    if b_end == b_chars.len() && !removed.is_empty() && current.ends_with(&removed) {
        let base = &current[..current.len() - removed.len()];
        return format!("{base}{inserted}");
    }
    // 纯前缀变更（如半角括号、编号、章号空格）
    if prefix == 0 && !removed.is_empty() && current.starts_with(&removed) {
        return format!("{inserted}{}", &current[removed.len()..]);
    }
    // 一般局部替换
    if !removed.is_empty() && current.contains(&removed) {
        return current.replacen(&removed, &inserted, 1);
    }
    current.to_string()
}

/// 原子批量处理多条只读体检建议（如分类一键「采纳本类」或框选区域批量采纳）
pub fn apply_review_fixes_batch(
    ir: &mut OfficialDocumentIR,
    fix_ids: &[String],
    accept: bool,
) -> usize {
    let mut applied = 0usize;
    for fix_id in fix_ids {
        match apply_review_fix(ir, fix_id, accept) {
            Ok(()) => applied += 1,
            Err(ReviewFixError::AlreadyHandled(_)) => {}
            Err(ReviewFixError::BlockNotFound(_)) => {
                // 若前序合并建议已合并并移除目标段落，优雅忽略该关联建议
                if let Some(f) = ir.review_fixes.iter_mut().find(|f| f.fix_id == *fix_id) {
                    if matches!(f.status, ReviewFixStatus::Pending) {
                        f.status = ReviewFixStatus::Ignored;
                    }
                }
            }
            Err(ReviewFixError::FixNotFound(_)) => {}
        }
    }
    applied
}

pub fn header_block_rendered_lines(header: &HeaderBlock) -> Vec<String> {
    if !header.enabled {
        return Vec::new();
    }
    let mut lines = Vec::new();
    if let Some(v) = non_empty(&header.copy_number) {
        lines.push(v);
    }
    if let Some(v) = non_empty(&header.security_level) {
        lines.push(v);
    }
    if let Some(v) = non_empty(&header.urgency) {
        lines.push(v);
    }
    if let Some(v) = non_empty(&header.issuing_org_banner) {
        lines.push(v);
    }
    match (non_empty(&header.doc_number), non_empty(&header.signatory)) {
        (Some(num), Some(sig)) => lines.push(format!("{num}    签发人：{sig}")),
        (Some(num), None) => lines.push(num),
        (None, Some(sig)) => lines.push(format!("签发人：{sig}")),
        (None, None) => {}
    }
    lines
}

pub fn footer_stamp_rendered_lines(footer: &FooterStampBlock) -> Vec<String> {
    if !footer.enabled {
        return Vec::new();
    }
    let mut lines = Vec::new();
    if let Some(cc) = non_empty(&footer.cc_org) {
        lines.push(format!("抄送：{cc}。"));
    }
    match (non_empty(&footer.printing_org), non_empty(&footer.printing_date)) {
        (Some(org), Some(date)) => lines.push(format!("{org}    {date}印发")),
        (Some(org), None) => lines.push(format!("{org}印发")),
        (None, Some(date)) => lines.push(format!("{date}印发")),
        (None, None) => {}
    }
    lines
}

fn non_empty(opt: &Option<String>) -> Option<String> {
    opt.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// 为阶段 6.5 构建预期指纹：
/// - 未启用版头/版记且 userExplicitEditsCount == 0 时严格使用原始 sourceFingerprint（零差异红线）
/// - 存在显式编辑或用户主动启用的版头/版记时，对预期文本流做确定性核验，非文本资产仍严格核对 sourceFingerprint
pub fn expected_fingerprint_for_export(ir: &OfficialDocumentIR) -> SourceFingerprint {
    let header_lines = header_block_rendered_lines(&ir.header_block);
    let has_active_footer_stamp = ir.body_blocks.iter().any(|b| {
        matches!(b, BodyBlock::FooterStamp(fs) if !footer_stamp_rendered_lines(fs).is_empty())
    });

    if ir.user_explicit_edits_count == 0 && header_lines.is_empty() && !has_active_footer_stamp {
        return ir.source_fingerprint.clone();
    }

    let mut text_paragraphs: Vec<String> = Vec::new();
    text_paragraphs.extend(header_lines);
    for b in &ir.body_blocks {
        match b {
            BodyBlock::Text(tb) => text_paragraphs.push(tb.content.clone()),
            BodyBlock::FooterStamp(fs) => text_paragraphs.extend(footer_stamp_rendered_lines(fs)),
            _ => {}
        }
    }

    let (visible_char_sha256, visible_char_count) =
        compute_text_stream_fingerprint(&text_paragraphs);

    let mut expected = ir.source_fingerprint.clone();
    expected.visible_char_sha256 = visible_char_sha256;
    expected.visible_char_count = visible_char_count;
    expected
}
