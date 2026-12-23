import React, { useState } from 'react';
import { OutlinePanel } from './components/OutlinePanel';
import { ReviewPanel } from './components/ReviewPanel';
import type { BlockRole, BodyBlock, InlineSpan, OfficialDocumentIR } from './types';

const ROLE_LABELS: Record<BlockRole, string> = {
  body: '正文',
  h1: '一级标题',
  h2: '二级标题',
  h3: '三级标题',
  h4: '四级标题',
  numbered_point: '条款要点',
  dash_point: '条目要点',
  attachment_list: '附件说明',
  figure_caption: '图题',
  table_caption: '表题',
  doc_type: '文种',
  main_title: '主标题',
  subtitle: '副标题',
  author_org: '署名单位',
  doc_date_header: '文首日期',
  addressee: '主送机关',
  signature_org: '落款单位',
  signature_date: '成文日期',
  postscript: '附注',
};

function paperClassForRole(role: BlockRole): string {
  switch (role) {
    case 'main_title':
      return 'paper-main-title';
    case 'subtitle':
    case 'author_org':
    case 'doc_date_header':
      return 'paper-h2 text-center !indent-0 !font-normal';
    case 'h1':
      return 'paper-h1';
    case 'h2':
      return 'paper-h2';
    case 'h3':
      return 'paper-h3';
    case 'h4':
      return 'paper-h4';
    case 'addressee':
    case 'doc_type':
      return 'paper-body !indent-0';
    case 'signature_org':
    case 'signature_date':
      return 'paper-body text-right !indent-0';
    default:
      return 'paper-body';
  }
}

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

function renderBodyBlock(block: BodyBlock, activeBlockId: string | null): React.ReactNode {
  const isActive = block.id === activeBlockId;
  const activeRing = isActive ? 'rounded bg-[#B91C1C]/[0.05] ring-1 ring-[#B91C1C]/30' : '';

  switch (block.kind) {
    case 'text': {
      const hasTrackChange = (block.diagnostics ?? []).some(
        (d) => d.code === 'UNACCEPTED_TRACK_CHANGES',
      );
      return (
        <div
          key={block.id}
          data-block-id={block.id}
          data-testid={`block-${block.role}`}
          className={`group relative flex items-baseline gap-3 px-1 py-0.5 ${activeRing}`}
        >
          <span className="w-16 shrink-0 select-none text-right text-xs text-[#64748B]">
            {ROLE_LABELS[block.role] ?? '正文'}
          </span>
          <div className="flex-1">
            <p className={`text-[#1E293B] ${paperClassForRole(block.role)}`}>
              {renderInlineSpans(block.content, block.spans)}
            </p>
            {hasTrackChange && (
              <span
                data-testid="track-changes-warning"
                className="mt-1 inline-block rounded bg-[#B91C1C]/10 px-2 py-0.5 text-xs font-medium text-[#B91C1C]"
              >
                含未接受修订记录，建议先在原文档中确认
              </span>
            )}
          </div>
        </div>
      );
    }
    case 'embedded_table':
      return (
        <div
          key={block.id}
          data-block-id={block.id}
          data-testid="card-embedded-table"
          className={`my-2 flex items-start gap-3 px-1 ${activeRing}`}
        >
          <span className="w-16 shrink-0 select-none text-right text-xs text-[#64748B]">表格</span>
          <div className="flex-1 rounded border border-[#CBD5E1] bg-[#FAF9F6] px-4 py-2.5 text-xs text-[#1E293B]">
            <div className="font-semibold">
              内嵌表格 · {block.rows} 行 × {block.cols} 列（只读保留，导出自动适配版心）
            </div>
            {block.previewSummary && (
              <div className="mt-1 truncate text-[#334155]">表头摘要：{block.previewSummary}</div>
            )}
          </div>
        </div>
      );
    case 'embedded_image':
      return (
        <div
          key={block.id}
          data-block-id={block.id}
          data-testid="card-embedded-image"
          className={`my-2 flex items-start gap-3 px-1 ${activeRing}`}
        >
          <span className="w-16 shrink-0 select-none text-right text-xs text-[#64748B]">插图</span>
          <div className="flex-1 rounded border border-[#CBD5E1] bg-[#FAF9F6] px-4 py-2.5 text-xs text-[#1E293B]">
            <div className="font-semibold">
              内嵌插图 · {block.widthPx} × {block.heightPx} 像素（只读保留，导出按版心居中适配）
            </div>
          </div>
        </div>
      );
    case 'embedded_formula':
      return (
        <div
          key={block.id}
          data-block-id={block.id}
          data-testid="card-embedded-formula"
          className={`my-2 flex items-start gap-3 px-1 ${activeRing}`}
        >
          <span className="w-16 shrink-0 select-none text-right text-xs text-[#64748B]">公式</span>
          <div className="flex-1 rounded border border-[#CBD5E1] bg-[#FAF9F6] px-4 py-2.5 text-xs text-[#1E293B]">
            <div className="font-semibold">数学公式（只读原样保留）</div>
            {block.previewText && (
              <div className="mt-1 font-mono text-[#334155]">{block.previewText}</div>
            )}
          </div>
        </div>
      );
    case 'raw_passthrough':
      return (
        <div
          key={block.id}
          data-block-id={block.id}
          data-testid="card-raw-passthrough"
          className={`my-2 flex items-start gap-3 px-1 ${activeRing}`}
        >
          <span className="w-16 shrink-0 select-none text-right text-xs text-[#64748B]">
            复杂元素
          </span>
          <div className="flex-1 rounded border border-[#CBD5E1] bg-[#FAF9F6] px-4 py-2.5 text-xs text-[#1E293B]">
            <div className="font-semibold">复杂排版元素（原样保留，不修改内容）</div>
            {block.relatedAssets.length > 0 && (
              <div className="mt-1 text-[#334155]">
                已完整保留 {block.relatedAssets.length} 项关联图文素材
              </div>
            )}
          </div>
        </div>
      );
    default:
      return null;
  }
}

type LeftTab = 'import' | 'outline' | 'review';
type StatusTone = 'idle' | 'ok' | 'error';

export function App() {
  const [leftTab, setLeftTab] = useState<LeftTab>('import');
  const [draftText, setDraftText] = useState('');
  const [stripLeadingIndent, setStripLeadingIndent] = useState(true);
  const [ir, setIr] = useState<OfficialDocumentIR | null>(null);
  const [sessionDir, setSessionDir] = useState<string | undefined>(undefined);
  const [activeBlockId, setActiveBlockId] = useState<string | null>(null);
  const [busyLabel, setBusyLabel] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState('就绪 · 仅在本地离线运行');
  const [statusTone, setStatusTone] = useState<StatusTone>('idle');

  const api = window.duanwenApi;
  const blocks = ir?.bodyBlocks ?? [];
  const reviewFixes = ir?.reviewFixes ?? [];

  const pendingReviewCount =
    reviewFixes.filter((f) => f.status === 'pending').length +
    blocks.reduce(
      (sum, b) => sum + (b.kind === 'text' ? (b.diagnostics?.length ?? 0) : 0),
      0,
    );

  function handleJumpToBlock(blockId: string) {
    setActiveBlockId(blockId);
    const el = document.querySelector(`[data-block-id="${blockId}"]`);
    if (el && typeof el.scrollIntoView === 'function') {
      el.scrollIntoView({ behavior: 'smooth', block: 'center' });
    }
  }

  async function handleIngestText() {
    if (!api) {
      setStatusTone('error');
      setStatusMessage('未检测到本地排版服务');
      return;
    }
    if (!draftText.trim()) {
      setStatusTone('error');
      setStatusMessage('请先粘贴公文正文或选择文档文件');
      return;
    }
    setBusyLabel('正在解析文档…');
    try {
      const res = await api.ingestText(draftText, stripLeadingIndent);
      setIr(res.ir);
      setSessionDir(res.sessionDir);
      setStatusTone('ok');
      setStatusMessage(
        `已完成识别：共 ${res.ir.bodyBlocks.length} 项内容，${res.ir.sourceFingerprint.visibleCharCount} 字`,
      );
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '导入失败');
    } finally {
      setBusyLabel(null);
    }
  }

  async function handlePickSourceFile() {
    if (!api) {
      setStatusTone('error');
      setStatusMessage('未检测到本地排版服务');
      return;
    }
    const picker = api.pickSourceFile ?? api.pickTxtFile;
    const filePath = await picker();
    if (!filePath) {
      return;
    }
    setBusyLabel('正在读取文件…');
    try {
      const ingestFn = api.ingestFile ?? api.ingestTxtFile;
      const res = await ingestFn(filePath, stripLeadingIndent);
      setIr(res.ir);
      setSessionDir(res.sessionDir);
      setStatusTone('ok');
      setStatusMessage(
        `已导入文件：共 ${res.ir.bodyBlocks.length} 项内容，${res.ir.sourceFingerprint.visibleCharCount} 字`,
      );
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '读取文件失败');
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleReviewFix(fixId: string, action: 'accept' | 'ignore') {
    if (!api?.applyReviewFix || !ir) {
      return;
    }
    setBusyLabel(action === 'accept' ? '正在应用修改建议…' : '正在更新体检列表…');
    try {
      const res = await api.applyReviewFix(ir, fixId, action);
      setIr(res.ir);
      setStatusTone('ok');
      setStatusMessage(action === 'accept' ? '已采纳该条修改建议' : '已忽略该条修改建议');
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '处理建议失败');
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleExportDocx() {
    if (!api || !ir) {
      return;
    }
    setBusyLabel('正在排版并校验内容完整性…');
    try {
      const res = await api.exportDocx(ir, undefined, sessionDir);
      if (!res) {
        setStatusTone('idle');
        setStatusMessage('已取消导出');
        return;
      }
      setStatusTone('ok');
      const r = res.integrityReport;
      setStatusMessage(
        `导出成功（内容零增删校验通过：${r.visibleCharCount} 字、${r.verifiedTables} 表、${r.verifiedImages} 图、${r.verifiedFormulas} 公式）`,
      );
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '导出已阻断');
    } finally {
      setBusyLabel(null);
    }
  }

  return (
    <div className="flex h-screen flex-col bg-[#FAF9F6] text-[#1E293B]">
      <header className="flex h-14 shrink-0 items-center justify-between border-b border-[#CBD5E1] bg-white px-5">
        <div className="flex items-center gap-3">
          <div className="flex h-8 w-8 items-center justify-center rounded bg-[#B91C1C] text-xs font-bold text-white">
            端
          </div>
          <span className="text-base font-semibold tracking-wide text-[#1E293B]">端文</span>
          <span className="border-l border-[#CBD5E1] pl-3 text-xs text-[#334155]">
            公司内部报告（BY/XZ-41-A-2020）
          </span>
        </div>

        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={handlePickSourceFile}
            disabled={Boolean(busyLabel)}
            className="min-w-[116px] rounded border border-[#CBD5E1] bg-white px-3 py-1.5 text-sm font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-50"
          >
            选择文档文件
          </button>
          <button
            type="button"
            onClick={handleExportDocx}
            disabled={!ir || Boolean(busyLabel)}
            className="min-w-[128px] rounded bg-[#B91C1C] px-4 py-1.5 text-sm font-medium text-white hover:bg-[#991B1B] disabled:opacity-40"
          >
            {busyLabel === '正在排版并校验内容完整性…' ? '正在导出…' : '导出 Word 文档'}
          </button>
        </div>
      </header>

      <div className="relative flex min-h-0 flex-1">
        <aside className="flex w-80 shrink-0 flex-col border-r border-[#CBD5E1] bg-white">
          <div role="tablist" aria-label="左侧控制栏" className="grid grid-cols-3 border-b border-[#CBD5E1]">
            <button
              type="button"
              role="tab"
              aria-selected={leftTab === 'import'}
              onClick={() => setLeftTab('import')}
              className={`py-2.5 text-xs font-medium ${
                leftTab === 'import'
                  ? 'border-b-2 border-[#B91C1C] text-[#B91C1C]'
                  : 'text-[#334155] hover:bg-[#FAF9F6]'
              }`}
            >
              导入
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={leftTab === 'outline'}
              onClick={() => setLeftTab('outline')}
              className={`py-2.5 text-xs font-medium ${
                leftTab === 'outline'
                  ? 'border-b-2 border-[#B91C1C] text-[#B91C1C]'
                  : 'text-[#334155] hover:bg-[#FAF9F6]'
              }`}
            >
              大纲
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={leftTab === 'review'}
              onClick={() => setLeftTab('review')}
              className={`flex items-center justify-center gap-1 py-2.5 text-xs font-medium ${
                leftTab === 'review'
                  ? 'border-b-2 border-[#B91C1C] text-[#B91C1C]'
                  : 'text-[#334155] hover:bg-[#FAF9F6]'
              }`}
            >
              <span>体检</span>
              <span
                className={`inline-flex min-w-[18px] justify-center rounded-full px-1 text-[10px] ${
                  pendingReviewCount > 0
                    ? 'bg-[#B91C1C] text-white'
                    : 'invisible'
                }`}
              >
                {pendingReviewCount}
              </span>
            </button>
          </div>

          <div className="flex min-h-0 flex-1 flex-col p-4">
            {leftTab === 'import' && (
              <>
                <h2 className="mb-2 text-sm font-semibold text-[#1E293B]">粘贴待排版文稿</h2>
                <textarea
                  aria-label="待排版文稿"
                  value={draftText}
                  onChange={(e) => setDraftText(e.target.value)}
                  placeholder="在此粘贴公文正文，或点击右上角导入 Word / Markdown / 文本文件…"
                  className="min-h-0 flex-1 resize-none rounded border border-[#CBD5E1] bg-[#FAF9F6] p-3 text-sm leading-6 text-[#1E293B] focus:border-[#1E293B] focus:outline-none"
                />
                <label className="mt-3 flex items-center gap-2 text-xs text-[#334155]">
                  <input
                    type="checkbox"
                    checked={stripLeadingIndent}
                    onChange={(e) => setStripLeadingIndent(e.target.checked)}
                  />
                  <span>仅移除段首多余空白缩进</span>
                </label>
                <button
                  type="button"
                  onClick={handleIngestText}
                  disabled={Boolean(busyLabel)}
                  className="mt-3 w-full rounded bg-[#1E293B] py-2 text-sm font-medium text-white hover:bg-[#334155] disabled:opacity-50"
                >
                  {busyLabel === '正在解析文档…' ? '正在解析…' : '开始智能排版'}
                </button>
              </>
            )}

            {leftTab === 'outline' && (
              <OutlinePanel
                blocks={blocks}
                activeBlockId={activeBlockId}
                onJumpToBlock={handleJumpToBlock}
              />
            )}

            {leftTab === 'review' && (
              <ReviewPanel
                blocks={blocks}
                reviewFixes={reviewFixes}
                disabled={Boolean(busyLabel)}
                onJumpToBlock={handleJumpToBlock}
                onHandleFix={handleReviewFix}
              />
            )}
          </div>
        </aside>

        <main className="flex-1 overflow-y-auto p-8">
          <div
            data-testid="a4-paper"
            className="mx-auto min-h-[780px] max-w-[794px] border border-[#CBD5E1] bg-white px-16 py-14"
          >
            {blocks.length === 0 ? (
              <div className="flex h-64 items-center justify-center text-sm text-[#334155]">
                请在左侧粘贴文稿或导入 Word / Markdown / 文本文件以预览公文版面
              </div>
            ) : (
              <div className="space-y-1">
                {blocks.map((block) => renderBodyBlock(block, activeBlockId))}
              </div>
            )}
          </div>
        </main>

        {busyLabel && (
          <div
            role="status"
            aria-live="polite"
            className="absolute inset-0 z-20 flex items-center justify-center bg-[#FAF9F6]/85"
          >
            <span className="text-lg font-semibold text-[#1E293B]">{busyLabel}</span>
          </div>
        )}
      </div>

      <footer className="flex h-9 shrink-0 items-center justify-between border-t border-[#CBD5E1] bg-white px-5 text-xs">
        <span
          data-testid="status-bar"
          className={
            statusTone === 'error'
              ? 'font-medium text-[#B91C1C]'
              : statusTone === 'ok'
                ? 'font-medium text-[#1E293B]'
                : 'text-[#334155]'
          }
        >
          {statusMessage}
        </span>
        <span className="text-[#64748B]">本地离线 · 内容零增删守卫已启用</span>
      </footer>
    </div>
  );
}
