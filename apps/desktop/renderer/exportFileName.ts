import type { OfficialDocumentIR } from './types';

export const EXPORT_FILE_SUFFIX = '端文排版';
const FALLBACK_EXPORT_STEM = '未命名文档';
const MAX_TITLE_STEM_LENGTH = 60;

function sanitizeFileStem(raw: string): string {
  return raw
    .replace(/[<>:"/\\|?*\u0000-\u001F]/g, '')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(/[. ]+$/g, '');
}

function stripExtension(fileName: string): string {
  const baseName = fileName.replace(/^.*[\\/]/, '');
  const dotIdx = baseName.lastIndexOf('.');
  if (dotIdx > 0) {
    return baseName.slice(0, dotIdx);
  }
  return baseName;
}

function stripExistingSuffix(stem: string): string {
  return stem.replace(/(?:[_-]?端文排版)+$/u, '').trim();
}

/**
 * 统一生成排版成品默认文件名：`{原文件名}_端文排版.docx`
 * - 导入文件：取原文件名（去扩展名）
 * - 粘贴文本无原文件名时：回退到主标题，再无则使用「未命名文档」
 * - 避免重复追加「_端文排版」后缀
 */
export function buildDefaultExportFileName(ir: OfficialDocumentIR): string {
  const original = ir.metadata?.originalFileName?.trim();
  let stem = original ? sanitizeFileStem(stripExtension(original)) : '';

  if (!stem) {
    const titleBlock = ir.bodyBlocks.find(
      (b) => b.kind === 'text' && b.role === 'main_title' && b.content.trim().length > 0,
    );
    if (titleBlock && titleBlock.kind === 'text') {
      stem = sanitizeFileStem(titleBlock.content).slice(0, MAX_TITLE_STEM_LENGTH).trim();
    }
  }

  stem = stripExistingSuffix(stem);
  if (!stem) {
    stem = FALLBACK_EXPORT_STEM;
  }

  return `${stem}_${EXPORT_FILE_SUFFIX}.docx`;
}
