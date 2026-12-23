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
