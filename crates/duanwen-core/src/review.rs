use crate::ingest::compute_text_stream_fingerprint;
use crate::ir::{
    BlockRole, BodyBlock, OfficialDocumentIR, ReviewFixStatus, SourceFingerprint, TextBlock,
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
                } else {
                    tb.content = tb.content.replacen(&fix.before_text, &fix.after_text, 1);
                }
                tb.user_confirmed = true;
            }
        }
    }

    ir.review_fixes[fix_idx].status = ReviewFixStatus::Accepted;
    ir.user_explicit_edits_count += 1;
    Ok(())
}

/// 为阶段 6.5 构建预期指纹：
/// - userExplicitEditsCount == 0 时严格使用原始 sourceFingerprint（零差异红线）
/// - userExplicitEditsCount > 0 时仅针对显式编辑后的文本流计算预期指纹，其余非文本资产仍严格核对 sourceFingerprint
pub fn expected_fingerprint_for_export(ir: &OfficialDocumentIR) -> SourceFingerprint {
    if ir.user_explicit_edits_count == 0 {
        return ir.source_fingerprint.clone();
    }

    let text_paragraphs: Vec<String> = ir
        .body_blocks
        .iter()
        .filter_map(|b| match b {
            BodyBlock::Text(tb) => Some(tb.content.clone()),
            _ => None,
        })
        .collect();
    let (visible_char_sha256, visible_char_count) =
        compute_text_stream_fingerprint(&text_paragraphs);

    let mut expected = ir.source_fingerprint.clone();
    expected.visible_char_sha256 = visible_char_sha256;
    expected.visible_char_count = visible_char_count;
    expected
}
