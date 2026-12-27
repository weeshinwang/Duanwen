import React from 'react';
import type { EnvInspectResult, OfficialDocumentIR } from '../types';

export type PackageMode =
  | 'merged_single_doc'
  | 'main_doc_plus_renamed_folder'
  | 'main_doc_plus_zip';

interface ExportModalProps {
  open: boolean;
  ir: OfficialDocumentIR | null;
  envInfo: EnvInspectResult | null;
  busy: boolean;
  onClose: () => void;
  onUpdateExportOptions: (patch: {
    generatePdf?: boolean;
    packageMode?: PackageMode;
    emitNativeNumbering?: boolean;
  }) => void;
  onOpenFontSettings: () => void;
  onConfirmExport: () => void;
}

export function ExportModal({
  open,
  ir,
  envInfo,
  busy,
  onClose,
  onUpdateExportOptions,
  onOpenFontSettings,
  onConfirmExport,
}: ExportModalProps) {
  if (!open || !ir) {
    return null;
  }

  const generatePdf = Boolean(ir.exportOptions?.generatePdf);
  const emitNativeNumbering = Boolean(ir.exportOptions?.emitNativeNumbering);
  const packageMode: PackageMode =
    (ir.exportOptions?.packageMode as PackageMode) ?? 'merged_single_doc';
  const attachmentCount = ir.attachments?.length ?? 0;
  const missingFonts = envInfo && !envInfo.allRequiredFontsInstalled
    ? envInfo.fonts.filter((f) => !f.installed).map((f) => f.familyName)
    : [];

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="导出公文"
      className="fixed inset-0 z-30 flex items-center justify-center bg-[#1E293B]/45 p-6"
    >
      <div className="w-full max-w-md rounded border border-[#CBD5E1] bg-white p-5 text-xs">
        <div className="mb-4 flex items-center justify-between border-b border-[#CBD5E1] pb-3">
          <h2 className="text-sm font-semibold text-[#1E293B]">导出设置</h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded px-1.5 py-0.5 text-[#64748B] hover:bg-[#FAF9F6] hover:text-[#1E293B]"
          >
            关闭
          </button>
        </div>

        <div className="space-y-4">
          <section className="space-y-2">
            <div className="font-semibold text-[#1E293B]">输出格式</div>
            <div className="rounded border border-[#CBD5E1] bg-[#FAF9F6] px-3 py-2 text-[#1E293B]">
              Word 文档（.docx）· 必选，导出前自动执行内容零增删强校验
            </div>
            <label className="flex cursor-pointer items-center gap-2 text-[#1E293B]">
              <input
                type="checkbox"
                aria-label="同时导出 PDF"
                checked={generatePdf}
                onChange={(e) => onUpdateExportOptions({ generatePdf: e.target.checked })}
              />
              <span>同时导出 PDF（需本机齐全国标字体与 WPS/Office）</span>
            </label>
            {generatePdf && missingFonts.length > 0 && (
              <div className="flex items-center justify-between gap-2 rounded border border-[#B91C1C] bg-[#FEF2F2] px-2.5 py-2 text-[11px] text-[#B91C1C]">
                <span>缺少国标字体：{missingFonts.join('、')}</span>
                <button
                  type="button"
                  onClick={onOpenFontSettings}
                  className="shrink-0 rounded bg-[#B91C1C] px-2 py-0.5 font-medium text-white hover:bg-[#991B1B]"
                >
                  去安装字库
                </button>
              </div>
            )}
          </section>

          <section className="space-y-1.5">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-[#1E293B]">交付打包方式</span>
              <span className="text-[11px] text-[#64748B]">当前随文附件：{attachmentCount} 项</span>
            </div>
            <select
              aria-label="交付打包方式"
              value={packageMode}
              onChange={(e) =>
                onUpdateExportOptions({ packageMode: e.target.value as PackageMode })
              }
              className="w-full rounded border border-[#CBD5E1] bg-white px-2.5 py-1.5 text-xs text-[#1E293B]"
            >
              <option value="merged_single_doc">合并单文档（正文 + 分节附件）</option>
              <option value="main_doc_plus_renamed_folder">正文 + 同级规范命名附件目录</option>
              <option value="main_doc_plus_zip">正文 + 规范交付压缩包</option>
            </select>
          </section>

          <section className="space-y-1.5 border-t border-[#CBD5E1] pt-3">
            <div className="font-semibold text-[#1E293B]">排版增强</div>
            <label className="flex cursor-pointer items-center gap-2 text-[#334155]">
              <input
                type="checkbox"
                aria-label="导出使用 Word 自动编号"
                checked={emitNativeNumbering}
                onChange={(e) =>
                  onUpdateExportOptions({ emitNativeNumbering: e.target.checked })
                }
              />
              <span>导出使用 Word 原生自动编号（序号一致时启用）</span>
            </label>
          </section>
        </div>

        <div className="mt-5 flex items-center justify-end gap-2 border-t border-[#CBD5E1] pt-3">
          <button
            type="button"
            disabled={busy}
            onClick={onClose}
            className="min-w-[72px] rounded border border-[#CBD5E1] bg-white px-3 py-1.5 text-xs font-medium text-[#334155] hover:bg-[#FAF9F6] disabled:opacity-50"
          >
            取消
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={onConfirmExport}
            className="min-w-[128px] rounded bg-[#B91C1C] px-4 py-1.5 text-xs font-medium text-white hover:bg-[#991B1B] disabled:opacity-50"
          >
            {busy ? '正在导出…' : '选择位置并导出'}
          </button>
        </div>
      </div>
    </div>
  );
}
