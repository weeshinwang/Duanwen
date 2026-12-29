import React, { useEffect, useRef, useState } from 'react';
import {
  computeSignatureRightEm,
  getRoleLabelForProfile,
  isRegulationStructure,
  isRegulationTocHeading,
  paperClassForRole,
  splitRegulationArticlePrefix,
} from '../roles';
import type {
  BlockRole,
  BodyBlock,
  InlineSpan,
  OfficialDocumentIR,
  PreviewPagesResult,
  TextBlock,
} from '../types';
import { RoleCapsule } from './RoleCapsule';

function renderInlineSpans(content: string, spans?: InlineSpan[]): React.ReactNode {
  if (!spans || spans.length === 0) {
    return content;
  }
  const chars = Array.from(content);
  const points = new Set<number>([0, chars.length]);
  for (const sp of spans) {
    const s = Math.max(0, Math.min(chars.length, sp.start));
    const e = Math.max(0, Math.min(chars.length, sp.end));
    if (s < e) {
      points.add(s);
      points.add(e);
    }
  }
  const sorted = Array.from(points).sort((a, b) => a - b);
  const nodes: React.ReactNode[] = [];
  for (let i = 0; i < sorted.length - 1; i++) {
    const s = sorted[i];
    const e = sorted[i + 1];
    const slice = chars.slice(s, e).join('');
    let bold = false;
    let sup = false;
    let sub = false;
    for (const sp of spans) {
      if (sp.start <= s && e <= sp.end) {
        if (sp.kind === 'leadBold' || sp.kind === 'inlineBold') bold = true;
        if (sp.kind === 'sup') sup = true;
        if (sp.kind === 'sub') sub = true;
      }
    }
    let node: React.ReactNode = slice;
    if (bold) node = <strong className="font-bold">{node}</strong>;
    if (sup) node = <sup>{node}</sup>;
    if (sub) node = <sub>{node}</sub>;
    nodes.push(<React.Fragment key={`${s}-${e}`}>{node}</React.Fragment>);
  }
  return nodes;
}

function renderRegulationTextContent(
  block: TextBlock,
  profileId?: string,
  structureMode?: string,
): React.ReactNode {
  if (isRegulationStructure(profileId, structureMode) && block.role === 'numbered_point') {
    const split = splitRegulationArticlePrefix(block.content);
    if (split) {
      const [marker, rest] = split;
      const prefixChars = Array.from(marker).length;
      const shiftedSpans = (block.spans ?? [])
        .filter((sp) => sp.end > prefixChars)
        .map((sp) => ({
          ...sp,
          start: Math.max(0, sp.start - prefixChars),
          end: Math.max(0, sp.end - prefixChars),
        }));
      return (
        <>
          <span className="paper-article-marker">{marker}</span>
          {renderInlineSpans(rest, shiftedSpans)}
        </>
      );
    }
  }
  return renderInlineSpans(block.content, block.spans);
}

interface PaperCanvasProps {
  ir: OfficialDocumentIR | null;
  blocks: BodyBlock[];
  activeBlockId: string | null;
  selectedBlockIds?: string[];
  multiSelectMode?: boolean;
  structureMode?: string;
  draftText: string;
  busy: boolean;
  viewMode: 'flow' | 'paginated';
  previewMeta: PreviewPagesResult | null;
  onChangeDraftText: (text: string) => void;
  onIngestText: () => void;
  onOpenFile: () => void;
  onSelectBlock: (blockId: string, event?: React.MouseEvent) => void;
  onRoleChange: (blockId: string, role: BlockRole) => void;
  onEditBlockContent: (blockId: string, nextContent: string) => void;
  onMoveFooterStamp: (direction: 'up' | 'down') => void;
  onEditingChange?: (editing: boolean) => void;
}

export function PaperCanvas({
  ir,
  blocks,
  activeBlockId,
  selectedBlockIds = [],
  multiSelectMode = false,
  structureMode,
  draftText,
  busy,
  viewMode,
  previewMeta,
  onChangeDraftText,
  onIngestText,
  onOpenFile,
  onSelectBlock,
  onRoleChange,
  onEditBlockContent,
  onMoveFooterStamp,
  onEditingChange,
}: PaperCanvasProps) {
  const [editingBlockId, setEditingBlockId] = useState<string | null>(null);
  const [editingValue, setEditingValue] = useState('');
  const editorRef = useRef<HTMLTextAreaElement | null>(null);
  const profileId = ir?.profileId;
  const selectedSet = new Set(selectedBlockIds);
  const selectedTextCount = blocks.filter(
    (b) => b.kind === 'text' && selectedSet.has(b.id),
  ).length;

  const tocEntryIndices = new Set<number>();
  if (isRegulationStructure(profileId, structureMode)) {
    let inToc = false;
    for (let i = 0; i < blocks.length; i++) {
      const b = blocks[i];
      if (b.kind !== 'text') {
        inToc = false;
        continue;
      }
      if (b.role === 'doc_type' && isRegulationTocHeading(b.content)) {
        inToc = true;
      } else if (inToc && b.role === 'body') {
        tocEntryIndices.add(i);
      } else {
        inToc = false;
      }
    }
  }

  useEffect(() => {
    onEditingChange?.(Boolean(editingBlockId));
  }, [editingBlockId, onEditingChange]);

  useEffect(() => {
    if (multiSelectMode && editingBlockId) {
      setEditingBlockId(null);
    }
  }, [multiSelectMode, editingBlockId]);

  useEffect(() => {
    if (editingBlockId && editorRef.current) {
      const el = editorRef.current;
      el.focus();
      el.style.height = 'auto';
      el.style.height = `${el.scrollHeight}px`;
    }
  }, [editingBlockId]);

  function startInlineEdit(block: TextBlock) {
    if (multiSelectMode) return;
    onSelectBlock(block.id);
    setEditingBlockId(block.id);
    setEditingValue(block.content);
  }

  function commitInlineEdit() {
    if (!editingBlockId) return;
    const cleaned = editingValue.replace(/\r?\n/g, '');
    const id = editingBlockId;
    setEditingBlockId(null);
    onEditBlockContent(id, cleaned);
  }

  function cancelInlineEdit() {
    setEditingBlockId(null);
  }

  function renderBlock(block: BodyBlock, idx: number) {
    const isSelected = selectedSet.has(block.id) || block.id === activeBlockId;
    const isMultiSelected = multiSelectMode || selectedTextCount > 1;
    const activeRing = isSelected
      ? isMultiSelected
        ? 'rounded bg-[#B91C1C]/[0.07] border-l-2 border-l-[#B91C1C]'
        : 'rounded bg-[#B91C1C]/[0.05] ring-1 ring-[#B91C1C]/30'
      : '';
    const prevBlock = idx > 0 ? blocks[idx - 1] : undefined;
    const nextBlock = blocks[idx + 1];
    const prevText =
      prevBlock?.kind === 'text' ? { role: prevBlock.role, content: prevBlock.content } : undefined;
    const nextText =
      nextBlock?.kind === 'text' ? { role: nextBlock.role, content: nextBlock.content } : undefined;
    const prevRole = prevText?.role;
    const nextRole = nextText?.role;

    switch (block.kind) {
      case 'text': {
        const isEditing = editingBlockId === block.id;
        const isTocEntry = tocEntryIndices.has(idx);
        const hasTrackChange = (block.diagnostics ?? []).some(
          (d) => d.code === 'UNACCEPTED_TRACK_CHANGES',
        );
        const signatureRightEm = computeSignatureRightEm(
          block.role,
          block.content,
          prevText,
          nextText,
        );
        const signatureStyle =
          signatureRightEm !== undefined ? { paddingRight: `${signatureRightEm}em` } : undefined;
        const paperCls = paperClassForRole(
          block.role,
          nextRole,
          prevRole,
          profileId,
          isTocEntry,
          block.content,
          structureMode,
        );
        const roleLabel = getRoleLabelForProfile(block.role, profileId, structureMode);
        return (
          <div
            key={block.id}
            data-block-id={block.id}
            data-selectable-block="true"
            data-selected={isSelected ? 'true' : 'false'}
            data-testid={`block-${block.role}`}
            onClick={(e) => {
              e.stopPropagation();
              onSelectBlock(block.id, e);
            }}
            onDoubleClick={(e) => {
              e.stopPropagation();
              startInlineEdit(block);
            }}
            className={`group relative cursor-pointer px-1 py-0.5 transition-colors ${activeRing}`}
          >
            {multiSelectMode ? (
              <div
                data-no-marquee="true"
                className="absolute -left-24 top-0.5 flex w-20 items-center justify-end gap-1.5"
                onClick={(e) => e.stopPropagation()}
              >
                <button
                  type="button"
                  data-testid={`select-checkbox-${block.id}`}
                  aria-label={isSelected ? `取消勾选 ${roleLabel}` : `勾选 ${roleLabel}`}
                  aria-pressed={isSelected}
                  onClick={(e) => {
                    e.stopPropagation();
                    onSelectBlock(block.id, e);
                  }}
                  className="flex items-center gap-1"
                >
                  <span
                    className={`max-w-[52px] truncate rounded border px-1 py-0.5 text-[10px] ${
                      isSelected
                        ? 'border-[#B91C1C]/40 bg-[#B91C1C]/10 font-medium text-[#B91C1C]'
                        : 'border-[#CBD5E1] bg-white text-[#64748B]'
                    }`}
                  >
                    {roleLabel}
                  </span>
                  <span
                    className={`flex h-4 w-4 shrink-0 items-center justify-center rounded-[3px] border text-[10px] font-bold transition-colors ${
                      isSelected
                        ? 'border-[#B91C1C] bg-[#B91C1C] text-white'
                        : 'border-[#CBD5E1] bg-white text-transparent hover:border-[#B91C1C]'
                    }`}
                  >
                    ✓
                  </span>
                </button>
              </div>
            ) : (
              <RoleCapsule
                blockId={block.id}
                role={block.role}
                profileId={profileId}
                structureMode={structureMode}
                isActive={isSelected}
                batchCount={isSelected && selectedTextCount > 1 ? selectedTextCount : 1}
                onSelectRole={(nextRoleVal) => onRoleChange(block.id, nextRoleVal)}
              />
            )}
            {isEditing ? (
              <div className="relative">
                <textarea
                  ref={editorRef}
                  aria-label="编辑段落文字"
                  data-testid="inline-block-editor"
                  rows={1}
                  value={editingValue}
                  onChange={(e) => {
                    setEditingValue(e.target.value);
                    e.target.style.height = 'auto';
                    e.target.style.height = `${e.target.scrollHeight}px`;
                  }}
                  onBlur={commitInlineEdit}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && !e.shiftKey) {
                      e.preventDefault();
                      commitInlineEdit();
                    } else if (e.key === 'Escape') {
                      e.preventDefault();
                      cancelInlineEdit();
                    }
                  }}
                  style={signatureStyle}
                  className={`w-full resize-none overflow-hidden rounded border border-[#B91C1C] bg-[#FAF9F6] px-1 text-[#1E293B] focus:outline-none ${paperCls}`}
                />
                <div className="mt-0.5 text-right text-[11px] text-[#64748B]">
                  按 Enter 保存修改 · Esc 取消
                </div>
              </div>
            ) : (
              <p
                title="双击可编辑文字"
                style={signatureStyle}
                className={`text-[#1E293B] ${paperCls}`}
              >
                {renderRegulationTextContent(block, profileId, structureMode)}
              </p>
            )}
            {hasTrackChange && (
              <span
                data-testid="track-changes-warning"
                className="mt-1 inline-block rounded bg-[#B91C1C]/10 px-2 py-0.5 text-xs font-medium text-[#B91C1C]"
              >
                含未接受修订记录，建议先在原文档中确认
              </span>
            )}
          </div>
        );
      }
      case 'embedded_table':
        return (
          <div
            key={block.id}
            data-block-id={block.id}
            data-testid="card-embedded-table"
            className={`my-2 rounded border border-[#CBD5E1] bg-[#FAF9F6] px-4 py-2.5 text-xs text-[#1E293B] ${activeRing}`}
          >
            <div className="font-semibold">
              内嵌表格 · {block.rows} 行 × {block.cols} 列（只读保护，原样保留全部单元格内容）
            </div>
            {block.previewSummary && (
              <div className="mt-1 truncate text-[#334155]">{block.previewSummary}</div>
            )}
          </div>
        );
      case 'embedded_image':
        return (
          <div
            key={block.id}
            data-block-id={block.id}
            data-testid="card-embedded-image"
            className={`my-2 rounded border border-[#CBD5E1] bg-[#FAF9F6] px-4 py-2.5 text-xs text-[#1E293B] ${activeRing}`}
          >
            <div className="font-semibold">
              内嵌插图 · {block.widthPx} × {block.heightPx} 像素（只读保留，导出按版心居中适配）
            </div>
          </div>
        );
      case 'embedded_formula':
        return (
          <div
            key={block.id}
            data-block-id={block.id}
            data-testid="card-embedded-formula"
            className={`my-2 rounded border border-[#CBD5E1] bg-[#FAF9F6] px-4 py-2.5 text-xs text-[#1E293B] ${activeRing}`}
          >
            <div className="font-semibold">数学公式（只读原样保留）</div>
            {block.previewText && (
              <div className="mt-1 font-mono text-[#334155]">{block.previewText}</div>
            )}
          </div>
        );
      case 'raw_passthrough':
        return (
          <div
            key={block.id}
            data-block-id={block.id}
            data-testid="card-raw-passthrough"
            className={`my-2 rounded border border-[#CBD5E1] bg-[#FAF9F6] px-4 py-2.5 text-xs text-[#1E293B] ${activeRing}`}
          >
            <div className="font-semibold">复杂排版元素（原样保留，不修改内容）</div>
            {block.relatedAssets.length > 0 && (
              <div className="mt-1 text-[#334155]">
                已完整保留 {block.relatedAssets.length} 项关联图文素材
              </div>
            )}
          </div>
        );
      case 'footer_stamp': {
        if (!block.enabled) return null;
        const hasFollowing = idx >= 0 && idx + 1 < blocks.length;
        return (
          <div
            key={block.id}
            data-block-id={block.id}
            data-testid="block-footer-stamp"
            className="my-4"
          >
            <div className="border-y-2 border-[#1E293B] py-2 text-xs text-[#1E293B]">
              <div className="mb-1 flex items-center justify-between text-[11px] text-[#64748B]">
                <span>版记区域（可上下移动）</span>
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    onClick={() => onMoveFooterStamp('up')}
                    className="rounded border border-[#CBD5E1] bg-white px-1.5 py-0.5 hover:border-[#1E293B]"
                  >
                    上移
                  </button>
                  <button
                    type="button"
                    onClick={() => onMoveFooterStamp('down')}
                    className="rounded border border-[#CBD5E1] bg-white px-1.5 py-0.5 hover:border-[#1E293B]"
                  >
                    下移
                  </button>
                </div>
              </div>
              {block.ccOrg?.trim() && (
                <div className="border-b border-[#CBD5E1] py-1">抄送：{block.ccOrg}。</div>
              )}
              <div className="flex justify-between pt-1">
                <span>{block.printingOrg?.trim() || '（待填写印发机关）'}</span>
                <span>
                  {block.printingDate?.trim() ? `${block.printingDate}印发` : '（待填写印发日期）'}
                </span>
              </div>
            </div>
            {hasFollowing && block.insertSectionBreakAfter && (
              <div
                data-testid="footer-section-break-hint"
                className="mt-2 flex items-center gap-2 text-[11px] text-[#B91C1C]"
              >
                <span className="h-px flex-1 border-t border-dashed border-[#B91C1C]" />
                <span>下一页分节 · 所附文件另起一页</span>
                <span className="h-px flex-1 border-t border-dashed border-[#B91C1C]" />
              </div>
            )}
          </div>
        );
      }
      default:
        return null;
    }
  }

  const [pdfBlobUrl, setPdfBlobUrl] = useState<string | null>(null);

  useEffect(() => {
    if (viewMode !== 'paginated' || !previewMeta?.pdfBytes || previewMeta.pdfBytes.length === 0) {
      setPdfBlobUrl(null);
      return;
    }
    if (typeof URL === 'undefined' || typeof URL.createObjectURL !== 'function') {
      setPdfBlobUrl(null);
      return;
    }
    const blob = new Blob([new Uint8Array(previewMeta.pdfBytes)], { type: 'application/pdf' });
    const nextUrl = URL.createObjectURL(blob);
    setPdfBlobUrl(nextUrl);
    return () => {
      URL.revokeObjectURL(nextUrl);
    };
  }, [viewMode, previewMeta?.pdfBytes, previewMeta?.pdfPath]);

  if (viewMode === 'paginated' && previewMeta) {
    const normalizedPath = previewMeta.pdfPath.replace(/\\/g, '/').replace(/^\/+/, '');
    const fallbackFileUrl = encodeURI(`file:///${normalizedPath}`).replace(/#/g, '%23');
    const pdfSrc = pdfBlobUrl ?? previewMeta.pdfUrl ?? fallbackFileUrl;
    return (
      <div
        data-testid="paginated-pdf-view"
        className="mx-auto flex h-full min-h-[760px] w-full max-w-[960px] flex-col overflow-hidden rounded border border-[#CBD5E1] bg-white"
      >
        <iframe
          key={pdfSrc}
          title="真实分页预览"
          src={pdfSrc}
          className="h-full w-full flex-1 border-0 bg-[#525659]"
        />
      </div>
    );
  }

  if (!ir || blocks.length === 0) {
    return (
      <div
        data-testid="a4-paper"
        className="mx-auto flex min-h-[720px] max-w-[794px] flex-col border border-[#CBD5E1] bg-white px-12 py-10"
      >
        <div className="mb-6 flex items-center gap-5 border-b border-[#CBD5E1] pb-5">
          <img
            src="./brand/duanwen-splash-dark-16x9.png"
            alt="端文（Duanwen）离线公文排版启动横幅"
            className="h-24 w-auto rounded border border-[#CBD5E1] object-contain"
          />
          <div className="space-y-1">
            <h2 className="text-base font-semibold text-[#1E293B]">新建或打开公文</h2>
            <p className="text-xs leading-5 text-[#64748B]">
              左侧「版式」栏已默认载入党政机关公文格式（GB/T 9704-2012），可提前设置红头与版记；在下方粘贴正文或直接打开文档/项目即可开始排版。
            </p>
          </div>
        </div>

        <textarea
          aria-label="待排版文稿"
          value={draftText}
          onChange={(e) => onChangeDraftText(e.target.value)}
          placeholder="在此粘贴公文正文，然后点击「开始智能排版」；或点击下方「打开文件」导入 Word / Markdown / 文本 / 端文项目…"
          className="min-h-[360px] flex-1 resize-none rounded border border-[#CBD5E1] bg-[#FAF9F6] p-4 text-sm leading-7 text-[#1E293B] focus:border-[#1E293B] focus:outline-none"
        />

        <div className="mt-4 flex items-center justify-between gap-3">
          <button
            type="button"
            disabled={busy}
            onClick={onOpenFile}
            className="min-w-[120px] rounded border border-[#CBD5E1] bg-white px-4 py-2 text-sm font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-50"
          >
            打开文件
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={onIngestText}
            className="min-w-[140px] rounded bg-[#1E293B] px-5 py-2 text-sm font-medium text-white hover:bg-[#334155] disabled:opacity-50"
          >
            {busy ? '正在解析…' : '开始智能排版'}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div
      data-testid="a4-paper"
      className="mx-auto min-h-[780px] max-w-[794px] border border-[#CBD5E1] bg-white px-16 py-14"
    >
      {ir.headerBlock?.enabled && (
        <div
          data-testid="red-head-preview"
          className="mb-6 border-b-2 border-[#B91C1C] pb-3 text-center"
        >
          {ir.headerBlock.issuingOrgBanner?.trim() && (
            <div className="text-2xl font-bold tracking-widest text-[#B91C1C]">
              {ir.headerBlock.issuingOrgBanner}
            </div>
          )}
          {ir.headerBlock.docNumber?.trim() && (
            <div className="mt-1.5 text-sm text-[#1E293B]">{ir.headerBlock.docNumber}</div>
          )}
        </div>
      )}
      <div className="space-y-1">{blocks.map((block, idx) => renderBlock(block, idx))}</div>
    </div>
  );
}
