import React from 'react';
import type { BodyBlock, ReviewFix, TextBlock } from '../types';

const RULE_TITLES: Record<string, string> = {
  halfwidth_to_fullwidth_parens: '半角括号转全角',
  doc_year_brackets: '发文字号六角括号',
  strip_heading_trailing_punct: '移除标题末尾标点',
  merge_hard_wrap_line: '合并误断行段落',
  split_heading_and_body: '拆分标题与正文',
  renumber_sequence: '调整标题序号',
};

interface ReviewPanelProps {
  blocks: BodyBlock[];
  reviewFixes: ReviewFix[];
  disabled: boolean;
  onJumpToBlock: (blockId: string) => void;
  onHandleFix: (fixId: string, action: 'accept' | 'ignore') => void;
}

export function ReviewPanel({
  blocks,
  reviewFixes,
  disabled,
  onJumpToBlock,
  onHandleFix,
}: ReviewPanelProps) {
  const diagnosticItems = blocks
    .filter((b): b is TextBlock => b.kind === 'text' && (b.diagnostics?.length ?? 0) > 0)
    .flatMap((b) =>
      (b.diagnostics ?? []).map((diag, idx) => ({
        key: `${b.id}-${diag.code}-${idx}`,
        blockId: b.id,
        excerpt: b.content,
        diag,
      })),
    );

  if (diagnosticItems.length === 0 && reviewFixes.length === 0) {
    return (
      <div className="py-10 text-center text-xs text-[#64748B]">
        当前未发现版式异常或字面修改建议
      </div>
    );
  }

  return (
    <div className="space-y-4 overflow-y-auto pr-1">
      {diagnosticItems.length > 0 && (
        <section>
          <h3 className="mb-2 text-xs font-semibold text-[#1E293B]">
            结构与规范提醒（{diagnosticItems.length}）
          </h3>
          <div className="space-y-2">
            {diagnosticItems.map((item) => (
              <button
                key={item.key}
                type="button"
                data-testid={`diag-item-${item.diag.code}`}
                onClick={() => onJumpToBlock(item.blockId)}
                className="block w-full rounded border border-[#CBD5E1] bg-[#FAF9F6] p-2.5 text-left hover:border-[#1E293B]"
              >
                <div className="text-xs font-medium text-[#B91C1C]">{item.diag.message}</div>
                <div className="mt-1 truncate text-xs text-[#334155]">{item.excerpt}</div>
              </button>
            ))}
          </div>
        </section>
      )}

      {reviewFixes.length > 0 && (
        <section>
          <h3 className="mb-2 text-xs font-semibold text-[#1E293B]">
            字面修改建议（仅确认后生效）
          </h3>
          <div className="space-y-2.5">
            {reviewFixes.map((fix) => (
              <div
                key={fix.fixId}
                data-testid={`review-fix-${fix.fixId}`}
                className="rounded border border-[#CBD5E1] bg-white p-2.5 text-xs"
              >
                <div className="flex items-center justify-between gap-2">
                  <button
                    type="button"
                    onClick={() => onJumpToBlock(fix.blockId)}
                    className="font-semibold text-[#1E293B] hover:text-[#B91C1C]"
                  >
                    {RULE_TITLES[fix.ruleType] ?? '规范修改建议'}
                  </button>
                  {fix.status === 'accepted' && (
                    <span className="rounded bg-[#1E293B]/10 px-1.5 py-0.5 text-[11px] font-medium text-[#1E293B]">
                      已采纳
                    </span>
                  )}
                  {fix.status === 'ignored' && (
                    <span className="rounded bg-[#CBD5E1]/50 px-1.5 py-0.5 text-[11px] text-[#64748B]">
                      已忽略
                    </span>
                  )}
                </div>

                <div className="mt-2 space-y-1 rounded bg-[#FAF9F6] p-2 font-normal leading-5">
                  <div className="line-through text-[#64748B]">{fix.beforeText}</div>
                  <div className="font-medium text-[#1E293B]">{fix.afterText}</div>
                </div>

                {fix.status === 'pending' && (
                  <div className="mt-2 flex items-center justify-end gap-2">
                    <button
                      type="button"
                      disabled={disabled}
                      onClick={() => onHandleFix(fix.fixId, 'ignore')}
                      className="min-w-[56px] rounded border border-[#CBD5E1] bg-white px-2.5 py-1 text-xs text-[#334155] hover:bg-[#FAF9F6] disabled:opacity-50"
                    >
                      忽略
                    </button>
                    <button
                      type="button"
                      disabled={disabled}
                      onClick={() => onHandleFix(fix.fixId, 'accept')}
                      className="min-w-[56px] rounded bg-[#B91C1C] px-2.5 py-1 text-xs font-medium text-white hover:bg-[#991B1B] disabled:opacity-50"
                    >
                      采纳
                    </button>
                  </div>
                )}
              </div>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
