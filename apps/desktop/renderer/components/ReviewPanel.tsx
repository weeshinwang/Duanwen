import React from 'react';
import type { BlockDiagnostic, BodyBlock, ReviewFix, TextBlock } from '../types';

const RULE_TITLES: Record<string, string> = {
  halfwidth_to_fullwidth_parens: '半角括号转全角',
  doc_year_brackets: '发文字号六角括号',
  strip_heading_trailing_punct: '移除标题末尾标点',
  strip_attachment_trailing_punct: '移除附件名末尾标点',
  merge_hard_wrap_line: '合并误断行段落',
  split_heading_and_body: '拆分标题与正文',
  renumber_sequence: '调整层级序号',
  regulation_chapter_spacing: '规范章标题全角空格',
  regulation_section_spacing: '规范节标题全角空格',
  regulation_article_spacing: '规范条号后空一字',
  regulation_item_marker: '移除项序号后顿号',
  regulation_date_leading_zero: '去除日期月日虚位零',
};

const DIAG_COVERED_BY_FIX_RULE: Record<string, string> = {
  TRAILING_PUNCTUATION_ON_HEADING: 'strip_heading_trailing_punct',
  HEADING_BODY_MERGED: 'split_heading_and_body',
  SKIPPED_NUMBERING: 'renumber_sequence',
  DUPLICATE_NUMBERING: 'renumber_sequence',
};

export interface AdvisorySuggestion {
  kind: 'advisory';
  key: string;
  blockId: string;
  excerpt: string;
  diag: BlockDiagnostic;
}

export interface FixSuggestion {
  kind: 'fix';
  key: string;
  fix: ReviewFix;
}

export type UnifiedSuggestion = FixSuggestion | AdvisorySuggestion;

/** 将字面修改建议与结构规范诊断合并去重为单一「建议」列表 */
export function buildUnifiedSuggestions(
  blocks: BodyBlock[],
  reviewFixes: ReviewFix[],
): UnifiedSuggestion[] {
  const fixPairs = new Set(reviewFixes.map((f) => `${f.blockId}::${f.ruleType}`));

  const fixItems: UnifiedSuggestion[] = reviewFixes.map((fix) => ({
    kind: 'fix',
    key: `fix-${fix.fixId}`,
    fix,
  }));

  const advisoryItems: UnifiedSuggestion[] = blocks
    .filter((b): b is TextBlock => b.kind === 'text' && (b.diagnostics?.length ?? 0) > 0)
    .flatMap((b) =>
      (b.diagnostics ?? [])
        .filter((diag) => {
          const mappedRule = DIAG_COVERED_BY_FIX_RULE[diag.code];
          return !(mappedRule && fixPairs.has(`${b.id}::${mappedRule}`));
        })
        .map((diag, idx) => ({
          kind: 'advisory' as const,
          key: `diag-${b.id}-${diag.code}-${idx}`,
          blockId: b.id,
          excerpt: b.content,
          diag,
        })),
    );

  return [...fixItems, ...advisoryItems];
}

export function countPendingSuggestions(blocks: BodyBlock[], reviewFixes: ReviewFix[]): number {
  return buildUnifiedSuggestions(blocks, reviewFixes).filter((item) =>
    item.kind === 'fix' ? item.fix.status === 'pending' : true,
  ).length;
}

interface ReviewPanelProps {
  blocks: BodyBlock[];
  reviewFixes: ReviewFix[];
  activeBlockId: string | null;
  disabled: boolean;
  onJumpToBlock: (blockId: string, anchorClientY?: number) => void;
  onHandleFix: (fixId: string, action: 'accept' | 'ignore') => void;
}

export function ReviewPanel({
  blocks,
  reviewFixes,
  activeBlockId,
  disabled,
  onJumpToBlock,
  onHandleFix,
}: ReviewPanelProps) {
  const items = buildUnifiedSuggestions(blocks, reviewFixes);

  if (items.length === 0) {
    return (
      <div className="py-10 text-center text-xs text-[#64748B]">
        当前未发现需要处理的规范建议
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto pr-1">
      <h3 className="mb-2.5 text-xs font-semibold text-[#1E293B]">
        建议（{items.length}）
      </h3>
      <div className="space-y-2.5">
        {items.map((item) => {
          if (item.kind === 'advisory') {
            const isSelected = activeBlockId === item.blockId;
            return (
              <button
                key={item.key}
                type="button"
                data-testid={`diag-item-${item.diag.code}`}
                onClick={(e) =>
                  onJumpToBlock(item.blockId, e.currentTarget.getBoundingClientRect().top)
                }
                className={`block w-full rounded border p-2.5 text-left transition-colors ${
                  isSelected
                    ? 'border-[#B91C1C] bg-[#B91C1C]/[0.05]'
                    : 'border-[#CBD5E1] bg-[#FAF9F6] hover:border-[#1E293B]'
                }`}
              >
                <div className="text-xs font-medium text-[#B91C1C]">{item.diag.message}</div>
                <div className="mt-1 truncate text-xs text-[#334155]">{item.excerpt}</div>
              </button>
            );
          }

          const { fix } = item;
          const isSelected = activeBlockId === fix.blockId;
          return (
            <div
              key={item.key}
              data-testid={`review-fix-${fix.fixId}`}
              onClick={(e) =>
                onJumpToBlock(fix.blockId, e.currentTarget.getBoundingClientRect().top)
              }
              className={`cursor-pointer rounded border p-2.5 text-xs transition-colors ${
                isSelected
                  ? 'border-[#B91C1C] bg-[#B91C1C]/[0.04]'
                  : 'border-[#CBD5E1] bg-white hover:border-[#1E293B]'
              }`}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="font-semibold text-[#1E293B]">
                  {RULE_TITLES[fix.ruleType] ?? '规范建议'}
                </span>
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
                    onClick={(e) => {
                      e.stopPropagation();
                      onHandleFix(fix.fixId, 'ignore');
                    }}
                    className="min-w-[56px] rounded border border-[#CBD5E1] bg-white px-2.5 py-1 text-xs text-[#334155] hover:bg-[#FAF9F6] disabled:opacity-50"
                  >
                    忽略
                  </button>
                  <button
                    type="button"
                    disabled={disabled}
                    onClick={(e) => {
                      e.stopPropagation();
                      onHandleFix(fix.fixId, 'accept');
                    }}
                    className="min-w-[56px] rounded bg-[#B91C1C] px-2.5 py-1 text-xs font-medium text-white hover:bg-[#991B1B] disabled:opacity-50"
                  >
                    采纳
                  </button>
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
