import React, { useState } from 'react';
import type { BlockRole, OfficialDocumentIR, TextBlock } from './types';

const ROLE_LABELS: Record<string, string> = {
  main_title: '主标题',
  h1: '一级标题',
  h2: '二级标题',
  h3: '三级标题',
  h4: '四级标题',
  body: '正文',
};

function paperClassForRole(role: BlockRole): string {
  switch (role) {
    case 'main_title':
      return 'paper-main-title';
    case 'h1':
      return 'paper-h1';
    case 'h2':
      return 'paper-h2';
    case 'h3':
      return 'paper-h3';
    case 'h4':
      return 'paper-h4';
    default:
      return 'paper-body';
  }
}

type StatusTone = 'idle' | 'ok' | 'error';

export function App() {
  const [draftText, setDraftText] = useState('');
  const [stripLeadingIndent, setStripLeadingIndent] = useState(true);
  const [ir, setIr] = useState<OfficialDocumentIR | null>(null);
  const [busyLabel, setBusyLabel] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState('就绪 · 仅在本地离线运行');
  const [statusTone, setStatusTone] = useState<StatusTone>('idle');

  const api = window.duanwenApi;

  async function handleIngestText() {
    if (!api) {
      setStatusTone('error');
      setStatusMessage('未检测到本地排版服务');
      return;
    }
    if (!draftText.trim()) {
      setStatusTone('error');
      setStatusMessage('请先粘贴公文正文或选择文本文件');
      return;
    }
    setBusyLabel('正在解析文档…');
    try {
      const res = await api.ingestText(draftText, stripLeadingIndent);
      setIr(res.ir);
      setStatusTone('ok');
      setStatusMessage(
        `已完成识别：共 ${res.ir.bodyBlocks.length} 段，${res.ir.sourceFingerprint.visibleCharCount} 字`,
      );
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '导入失败');
    } finally {
      setBusyLabel(null);
    }
  }

  async function handlePickTxtFile() {
    if (!api) {
      setStatusTone('error');
      setStatusMessage('未检测到本地排版服务');
      return;
    }
    const filePath = await api.pickTxtFile();
    if (!filePath) {
      return;
    }
    setBusyLabel('正在读取文件…');
    try {
      const res = await api.ingestTxtFile(filePath, stripLeadingIndent);
      setIr(res.ir);
      setStatusTone('ok');
      setStatusMessage(
        `已导入文件：共 ${res.ir.bodyBlocks.length} 段，${res.ir.sourceFingerprint.visibleCharCount} 字`,
      );
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '读取文件失败');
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
      const res = await api.exportDocx(ir);
      if (!res) {
        setStatusTone('idle');
        setStatusMessage('已取消导出');
        return;
      }
      setStatusTone('ok');
      setStatusMessage(
        `导出成功（内容零增删校验通过：${res.integrityReport.visibleCharCount} 字）`,
      );
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '导出已阻断');
    } finally {
      setBusyLabel(null);
    }
  }

  const textBlocks = (ir?.bodyBlocks ?? []).filter(
    (b): b is TextBlock => b.kind === 'text',
  );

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
            onClick={handlePickTxtFile}
            disabled={Boolean(busyLabel)}
            className="min-w-[116px] rounded border border-[#CBD5E1] bg-white px-3 py-1.5 text-sm font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-50"
          >
            选择文本文件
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
        <aside className="flex w-80 shrink-0 flex-col border-r border-[#CBD5E1] bg-white p-4">
          <h2 className="mb-2 text-sm font-semibold text-[#1E293B]">粘贴待排版文稿</h2>
          <textarea
            aria-label="待排版文稿"
            value={draftText}
            onChange={(e) => setDraftText(e.target.value)}
            placeholder="在此粘贴公文正文，或点击右上角选择文本文件…"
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
        </aside>

        <main className="flex-1 overflow-y-auto p-8">
          <div
            data-testid="a4-paper"
            className="mx-auto min-h-[780px] max-w-[794px] border border-[#CBD5E1] bg-white px-16 py-14"
          >
            {textBlocks.length === 0 ? (
              <div className="flex h-64 items-center justify-center text-sm text-[#334155]">
                请在左侧粘贴文稿或导入文本文件以预览公文版面
              </div>
            ) : (
              <div className="space-y-1">
                {textBlocks.map((block) => (
                  <div
                    key={block.id}
                    data-testid={`block-${block.role}`}
                    className="group relative flex items-baseline gap-3"
                  >
                    <span className="w-16 shrink-0 select-none text-right text-xs text-[#64748B]">
                      {ROLE_LABELS[block.role] ?? '正文'}
                    </span>
                    <p className={`flex-1 text-[#1E293B] ${paperClassForRole(block.role)}`}>
                      {block.content}
                    </p>
                  </div>
                ))}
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
