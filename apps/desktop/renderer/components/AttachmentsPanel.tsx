import React from 'react';
import type { AttachmentItem, OfficialDocumentIR } from '../types';

interface AttachmentsPanelProps {
  ir: OfficialDocumentIR | null;
  disabled: boolean;
  onAddAttachment: () => void;
  onUpdateAttachment: (id: string, patch: Partial<AttachmentItem>) => void;
  onMoveAttachment: (id: string, dir: 'up' | 'down') => void;
  onRemoveAttachment: (id: string) => void;
  onChangePackageMode: (
    mode: 'merged_single_doc' | 'main_doc_plus_renamed_folder' | 'main_doc_plus_zip',
  ) => void;
}

export function AttachmentsPanel({
  ir,
  disabled,
  onAddAttachment,
  onUpdateAttachment,
  onMoveAttachment,
  onRemoveAttachment,
  onChangePackageMode,
}: AttachmentsPanelProps) {
  if (!ir) {
    return (
      <div className="flex flex-1 items-center justify-center text-center text-xs text-[#64748B]">
        请先导入或粘贴公文正文，再管理随文附件与交付打包方式
      </div>
    );
  }

  const attachments = ir.attachments ?? [];
  const packageMode =
    (ir.exportOptions?.packageMode as
      | 'merged_single_doc'
      | 'main_doc_plus_renamed_folder'
      | 'main_doc_plus_zip') ?? 'merged_single_doc';

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto pr-1 text-xs">
      <section className="rounded border border-[#CBD5E1] bg-[#FAF9F6] p-3">
        <div className="mb-2 font-semibold text-[#1E293B]">交付打包方式</div>
        <select
          aria-label="交付打包方式"
          value={packageMode}
          onChange={(e) =>
            onChangePackageMode(
              e.target.value as
                | 'merged_single_doc'
                | 'main_doc_plus_renamed_folder'
                | 'main_doc_plus_zip',
            )
          }
          className="w-full rounded border border-[#CBD5E1] bg-white px-2 py-1.5 text-xs text-[#1E293B]"
        >
          <option value="merged_single_doc">合并单文档（正文 + 分节附件）</option>
          <option value="main_doc_plus_renamed_folder">正文 + 同级规范命名附件目录</option>
          <option value="main_doc_plus_zip">正文 + 规范交付压缩包</option>
        </select>
      </section>

      <div className="flex items-center justify-between">
        <span className="font-semibold text-[#1E293B]">附件清单（{attachments.length}）</span>
        <button
          type="button"
          disabled={disabled}
          onClick={onAddAttachment}
          className="min-w-[84px] rounded bg-[#1E293B] px-2.5 py-1 text-xs font-medium text-white hover:bg-[#334155] disabled:opacity-50"
        >
          添加附件
        </button>
      </div>

      {attachments.length === 0 ? (
        <div className="rounded border border-dashed border-[#CBD5E1] bg-[#FAF9F6] p-4 text-center text-[11px] text-[#64748B]">
          暂无随文附件。添加表格或图片后，将自动与正文「附件说明」同步编号。
        </div>
      ) : (
        <div className="space-y-2.5">
          {attachments.map((item, idx) => (
            <div
              key={item.id}
              data-testid={`attachment-item-${item.id}`}
              className="rounded border border-[#CBD5E1] bg-white p-2.5"
            >
              <div className="flex items-center justify-between gap-2">
                <span className="font-semibold text-[#1E293B]">附件 {idx + 1}</span>
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    disabled={disabled || idx === 0}
                    onClick={() => onMoveAttachment(item.id, 'up')}
                    className="rounded border border-[#CBD5E1] px-1.5 py-0.5 text-[11px] text-[#334155] disabled:opacity-40"
                  >
                    上移
                  </button>
                  <button
                    type="button"
                    disabled={disabled || idx === attachments.length - 1}
                    onClick={() => onMoveAttachment(item.id, 'down')}
                    className="rounded border border-[#CBD5E1] px-1.5 py-0.5 text-[11px] text-[#334155] disabled:opacity-40"
                  >
                    下移
                  </button>
                  <button
                    type="button"
                    disabled={disabled}
                    onClick={() => onRemoveAttachment(item.id)}
                    className="rounded border border-[#CBD5E1] px-1.5 py-0.5 text-[11px] text-[#B91C1C]"
                  >
                    移除
                  </button>
                </div>
              </div>

              <input
                type="text"
                aria-label={`附件 ${idx + 1} 标题`}
                value={item.title}
                onChange={(e) => onUpdateAttachment(item.id, { title: e.target.value })}
                className="mt-1.5 w-full rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-1 text-xs text-[#1E293B]"
              />

              {item.excelMeta?.hasUncachedFormulas && (
                <div
                  data-testid="uncached-formula-warning"
                  className="mt-1.5 rounded border border-[#B91C1C] bg-[#FEF2F2] px-2 py-1 text-[11px] text-[#B91C1C]"
                >
                  表格含未缓存公式结果，建议改用「高清大图嵌入」或先在表格软件中保存结果
                </div>
              )}

              <div className="mt-2 grid grid-cols-2 gap-1.5">
                <label className="block">
                  <span className="text-[11px] text-[#64748B]">嵌入方式</span>
                  <select
                    aria-label={`附件 ${idx + 1} 嵌入方式`}
                    value={item.embedMode}
                    onChange={(e) =>
                      onUpdateAttachment(item.id, {
                        embedMode: e.target.value as AttachmentItem['embedMode'],
                      })
                    }
                    className="mt-0.5 w-full rounded border border-[#CBD5E1] bg-white px-1.5 py-1 text-[11px]"
                  >
                    <option value="native_word_table">原生公文表格</option>
                    <option value="com_hd_image">高清大图嵌入</option>
                    <option value="standalone_renamed_file">独立规范命名附件</option>
                  </select>
                </label>

                <label className="block">
                  <span className="text-[11px] text-[#64748B]">页面方向</span>
                  <select
                    aria-label={`附件 ${idx + 1} 页面方向`}
                    value={item.orientation}
                    onChange={(e) =>
                      onUpdateAttachment(item.id, {
                        orientation: e.target.value as AttachmentItem['orientation'],
                      })
                    }
                    className="mt-0.5 w-full rounded border border-[#CBD5E1] bg-white px-1.5 py-1 text-[11px]"
                  >
                    <option value="auto">自动适配</option>
                    <option value="portrait">纵向 A4</option>
                    <option value="landscape">横向 A4</option>
                  </select>
                </label>
              </div>

              <label className="mt-1.5 block">
                <span className="text-[11px] text-[#64748B]">横向页码样式</span>
                <select
                  aria-label={`附件 ${idx + 1} 横向页码样式`}
                  value={item.landscapePageNumberMode}
                  onChange={(e) =>
                    onUpdateAttachment(item.id, {
                      landscapePageNumberMode: e.target
                        .value as AttachmentItem['landscapePageNumberMode'],
                    })
                  }
                  className="mt-0.5 w-full rounded border border-[#CBD5E1] bg-white px-1.5 py-1 text-[11px]"
                >
                  <option value="profile_default">跟随公文规范预设</option>
                  <option value="gbt_rotated_90_margin">国标侧边旋转 90°</option>
                  <option value="standard_bottom_outer">常规底部外侧</option>
                </select>
              </label>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
