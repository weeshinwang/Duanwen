import React, { useMemo, useState } from 'react';
import type { BlockDiagnostic, BodyBlock, ReviewFix, TextBlock } from '../types';

export type SuggestionCategoryId = 'structure' | 'punctuation' | 'layout_wrap' | 'numbering';

export interface SuggestionCategoryMeta {
  id: SuggestionCategoryId;
  name: string;
  mutatesText: boolean;
  badge: string;
}

export const SUGGESTION_CATEGORIES: SuggestionCategoryMeta[] = [
  {
    id: 'structure',
    name: '结构与层级识别',
    mutatesText: false,
    badge: '仅提示·不改字',
  },
  {
    id: 'punctuation',
    name: '标点与符号规范',
    mutatesText: true,
    badge: '涉及字面·需确认',
  },
  {
    id: 'layout_wrap',
    name: '断行与排版粘连',
    mutatesText: true,
    badge: '涉及字面·需确认',
  },
  {
    id: 'numbering',
    name: '序号与大纲校验',
    mutatesText: true,
    badge: '涉及字面·需确认',
  },
];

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

const FIX_RULE_TO_CATEGORY: Record<string, SuggestionCategoryId> = {
  halfwidth_to_fullwidth_parens: 'punctuation',
  doc_year_brackets: 'punctuation',
  strip_heading_trailing_punct: 'punctuation',
  strip_attachment_trailing_punct: 'punctuation',
  regulation_chapter_spacing: 'punctuation',
  regulation_section_spacing: 'punctuation',
  regulation_article_spacing: 'punctuation',
  regulation_item_marker: 'punctuation',
  regulation_date_leading_zero: 'punctuation',
  merge_hard_wrap_line: 'layout_wrap',
  split_heading_and_body: 'layout_wrap',
  renumber_sequence: 'numbering',
};

const DIAG_CODE_TO_CATEGORY: Record<string, SuggestionCategoryId> = {
  LOW_CONFIDENCE_ROLE: 'structure',
  HIERARCHY_JUMP: 'structure',
  UNACCEPTED_TRACK_CHANGES: 'structure',
  UNCACHED_EXCEL_FORMULA: 'structure',
  TRAILING_PUNCTUATION_ON_HEADING: 'punctuation',
  HEADING_BODY_MERGED: 'layout_wrap',
  SKIPPED_NUMBERING: 'numbering',
  DUPLICATE_NUMBERING: 'numbering',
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
  categoryId: SuggestionCategoryId;
  blockId: string;
  excerpt: string;
  diag: BlockDiagnostic;
}

export interface FixSuggestion {
  kind: 'fix';
  key: string;
  categoryId: SuggestionCategoryId;
  fix: ReviewFix;
}

export type UnifiedSuggestion = FixSuggestion | AdvisorySuggestion;

export function categorizeFixRule(ruleType: string): SuggestionCategoryId {
  return FIX_RULE_TO_CATEGORY[ruleType] ?? 'punctuation';
}

export function categorizeDiagnosticCode(code: string): SuggestionCategoryId {
  return DIAG_CODE_TO_CATEGORY[code] ?? 'structure';
}

/** 将字面修改建议与结构规范诊断合并去重为单一「建议」列表，并标注所属分类 */
export function buildUnifiedSuggestions(
  blocks: BodyBlock[],
  reviewFixes: ReviewFix[],
): UnifiedSuggestion[] {
  const fixPairs = new Set(reviewFixes.map((f) => `${f.blockId}::${f.ruleType}`));

  const fixItems: UnifiedSuggestion[] = reviewFixes.map((fix) => ({
    kind: 'fix',
    key: `fix-${fix.fixId}`,
    categoryId: categorizeFixRule(fix.ruleType),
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
          categoryId: categorizeDiagnosticCode(diag.code),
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
  userExplicitEditsCount?: number;
  activeBlockId: string | null;
  disabled: boolean;
  onJumpToBlock: (blockId: string, anchorClientY?: number) => void;
  onHandleFix: (fixId: string, action: 'accept' | 'ignore') => void;
  onAcceptCategoryFixes?: (categoryId: SuggestionCategoryId, fixIds: string[]) => void;
}

export function ReviewPanel({
  blocks,
  reviewFixes,
  userExplicitEditsCount = 0,
  activeBlockId,
  disabled,
  onJumpToBlock,
  onHandleFix,
  onAcceptCategoryFixes,
}: ReviewPanelProps) {
  const [filterMode, setFilterMode] = useState<'pending' | 'all'>('pending');
  const [collapsedCats, setCollapsedCats] = useState<Record<string, boolean>>({});

  const items = useMemo(
    () => buildUnifiedSuggestions(blocks, reviewFixes),
    [blocks, reviewFixes],
  );

  const pendingTotal = useMemo(
    () =>
      items.filter((item) => (item.kind === 'fix' ? item.fix.status === 'pending' : true)).length,
    [items],
  );

  const nonEmptyCategories = useMemo(
    () =>
      SUGGESTION_CATEGORIES.map((cat) => {
        const allCatItems = items.filter((item) => item.categoryId === cat.id);
        const pendingCatItems = allCatItems.filter((item) =>
          item.kind === 'fix' ? item.fix.status === 'pending' : true,
        );
        const pendingFixIds = allCatItems
          .filter(
            (item): item is FixSuggestion =>
              item.kind === 'fix' && item.fix.status === 'pending',
          )
          .map((item) => item.fix.fixId);
        const visibleItems = filterMode === 'pending' ? pendingCatItems : allCatItems;
        return {
          cat,
          allCatItems,
          pendingCatItems,
          pendingFixIds,
          visibleItems,
        };
      }).filter((group) => group.allCatItems.length > 0),
    [items, filterMode],
  );

  if (items.length === 0) {
    return (
      <div className="py-10 text-center text-xs text-[#64748B]">
        当前未发现需要处理的规范建议
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto pr-1">
      {/* 顶部汇总与待处理/全部筛选 */}
      <div className="mb-3 flex items-center justify-between border-b border-[#CBD5E1] pb-2 text-[11px]">
        <div className="text-[#475569]">
          待处理 <strong className="text-[#1E293B]">{pendingTotal}</strong> 项
          <span className="mx-1.5 text-[#CBD5E1]">|</span>
          显式改字 <strong className="text-[#1E293B]">{userExplicitEditsCount}</strong> 处
        </div>
        <div className="flex items-center rounded bg-[#F1F5F9] p-0.5 text-[11px]">
          <button
            type="button"
            onClick={() => setFilterMode('pending')}
            className={`rounded px-2 py-0.5 ${
              filterMode === 'pending'
                ? 'bg-white font-medium text-[#1E293B]'
                : 'text-[#64748B] hover:text-[#1E293B]'
            }`}
          >
            待处理
          </button>
          <button
            type="button"
            onClick={() => setFilterMode('all')}
            className={`rounded px-2 py-0.5 ${
              filterMode === 'all'
                ? 'bg-white font-medium text-[#1E293B]'
                : 'text-[#64748B] hover:text-[#1E293B]'
            }`}
          >
            全部
          </button>
        </div>
      </div>

      {/* 按分类折叠分组 + 分类一键采纳 */}
      <div className="space-y-2.5">
        {nonEmptyCategories.map(({ cat, pendingCatItems, pendingFixIds, visibleItems }) => {
          const isCollapsed = Boolean(collapsedCats[cat.id]);
          const hasActionablePending = pendingFixIds.length > 0;
          return (
            <section
              key={cat.id}
              data-testid={`suggestion-category-${cat.id}`}
              className="overflow-hidden rounded border border-[#CBD5E1] bg-white"
            >
              <div className="flex items-center justify-between gap-1.5 bg-[#FAF9F6] px-2.5 py-2">
                <button
                  type="button"
                  onClick={() =>
                    setCollapsedCats((prev) => ({ ...prev, [cat.id]: !prev[cat.id] }))
                  }
                  className="flex min-w-0 flex-1 items-start gap-1 text-left"
                >
                  <span className="mt-0.5 w-3 shrink-0 text-[10px] text-[#64748B]">
                    {isCollapsed ? '▸' : '▾'}
                  </span>
                  <div className="min-w-0">
                    <div className="flex items-center gap-1">
                      <span className="truncate text-xs font-semibold text-[#1E293B]">
                        {cat.name}
                      </span>
                      <span className="font-mono text-[10px] text-[#64748B]">
                        ({pendingCatItems.length})
                      </span>
                    </div>
                    <div
                      className={`mt-0.5 text-[10px] ${
                        cat.mutatesText ? 'text-amber-700' : 'text-emerald-700'
                      }`}
                    >
                      {cat.badge}
                    </div>
                  </div>
                </button>

                {hasActionablePending && onAcceptCategoryFixes ? (
                  <button
                    type="button"
                    disabled={disabled}
                    data-testid={`accept-category-${cat.id}`}
                    onClick={() => onAcceptCategoryFixes(cat.id, pendingFixIds)}
                    className="shrink-0 rounded border border-[#CBD5E1] bg-white px-2 py-1 text-[11px] font-medium text-[#1E293B] hover:border-[#B91C1C] hover:text-[#B91C1C] disabled:opacity-40"
                  >
                    采纳本类
                  </button>
                ) : pendingCatItems.length === 0 ? (
                  <span
                    data-testid={`category-cleared-${cat.id}`}
                    className="shrink-0 text-[10px] font-medium text-emerald-700"
                  >
                    ✓ 已清空
                  </span>
                ) : null}
              </div>

              {!isCollapsed && (
                <div className="divide-y divide-[#E2E8F0]">
                  {visibleItems.length === 0 ? (
                    <div className="px-3 py-2.5 text-center text-[11px] text-[#94A3B8]">
                      本分类无待处理项
                    </div>
                  ) : (
                    visibleItems.map((item) => {
                      if (item.kind === 'advisory') {
                        const isSelected = activeBlockId === item.blockId;
                        return (
                          <button
                            key={item.key}
                            type="button"
                            data-testid={`diag-item-${item.diag.code}`}
                            onClick={(e) =>
                              onJumpToBlock(
                                item.blockId,
                                e.currentTarget.getBoundingClientRect().top,
                              )
                            }
                            className={`block w-full p-2.5 text-left transition-colors ${
                              isSelected
                                ? 'bg-[#B91C1C]/[0.05]'
                                : 'bg-white hover:bg-[#FAF9F6]'
                            }`}
                          >
                            <div className="text-xs font-medium text-[#B91C1C]">
                              {item.diag.message}
                            </div>
                            <div className="mt-1 truncate text-xs text-[#334155]">
                              {item.excerpt}
                            </div>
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
                            onJumpToBlock(
                              fix.blockId,
                              e.currentTarget.getBoundingClientRect().top,
                            )
                          }
                          className={`cursor-pointer p-2.5 text-xs transition-colors ${
                            fix.status !== 'pending'
                              ? 'bg-[#FAF9F6]/70 opacity-65'
                              : isSelected
                                ? 'bg-[#B91C1C]/[0.04]'
                                : 'bg-white hover:bg-[#FAF9F6]/80'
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

                          <div className="mt-1.5 space-y-0.5 rounded border border-[#E2E8F0] bg-[#FAF9F6] p-2 font-normal leading-5 break-all">
                            <div className="line-through text-[#B91C1C]">{fix.beforeText}</div>
                            <div className="font-medium text-emerald-800">{fix.afterText}</div>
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
                    })
                  )}
                </div>
              )}
            </section>
          );
        })}
      </div>
    </div>
  );
}
