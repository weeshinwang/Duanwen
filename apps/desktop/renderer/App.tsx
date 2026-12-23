import React, { useCallback, useEffect, useState } from 'react';
import { AboutModal } from './components/AboutModal';
import { AttachmentsPanel } from './components/AttachmentsPanel';
import { LayoutPanel } from './components/LayoutPanel';
import { OutlinePanel } from './components/OutlinePanel';
import { ReviewPanel } from './components/ReviewPanel';
import { RoleCapsule } from './components/RoleCapsule';
import {
  EMPTY_HISTORY,
  mergeWithPreviousTextBlock,
  pushHistory,
  redoHistory,
  resetHistory,
  splitTextBlock,
  undoHistory,
  updateBlockRole,
  type IrHistoryState,
} from './history';
import { paperClassForRole } from './roles';
import type {
  AttachmentItem,
  BlockRole,
  BodyBlock,
  EnvInspectResult,
  FooterStampBlock,
  HeaderBlock,
  InlineSpan,
  OfficialDocumentIR,
  PreviewPagesResult,
  ProfileSummary,
} from './types';

const DEFAULT_PROFILES: ProfileSummary[] = [
  {
    profileId: 'by-xz-41-a-2020',
    displayName: '公司内部报告 / 讲义（BY/XZ-41-A-2020）',
    headerBlockDefaultEnabled: false,
    footerStampDefaultEnabled: false,
  },
  {
    profileId: 'gbt-9704-2012',
    displayName: '党政机关公文（GB/T 9704-2012）',
    headerBlockDefaultEnabled: true,
    footerStampDefaultEnabled: true,
  },
];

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

type LeftTab = 'import' | 'outline' | 'review' | 'layout' | 'attachments';
type StatusTone = 'idle' | 'ok' | 'error';

export function App() {
  const [leftTab, setLeftTab] = useState<LeftTab>('import');
  const [profiles, setProfiles] = useState<ProfileSummary[]>(DEFAULT_PROFILES);
  const [draftText, setDraftText] = useState('');
  const [stripLeadingIndent, setStripLeadingIndent] = useState(true);
  const [history, setHistory] = useState<IrHistoryState>(EMPTY_HISTORY);
  const [sessionDir, setSessionDir] = useState<string | undefined>(undefined);
  const [activeBlockId, setActiveBlockId] = useState<string | null>(null);
  const [incognito, setIncognito] = useState(false);
  const [hasAutosaveDraft, setHasAutosaveDraft] = useState(false);
  const [envInfo, setEnvInfo] = useState<EnvInspectResult | null>(null);
  const [comEnginePriority, setComEnginePriority] = useState<'wps_first' | 'office_first'>(
    'wps_first',
  );
  const [viewMode, setViewMode] = useState<'flow' | 'paginated'>('flow');
  const [previewMeta, setPreviewMeta] = useState<PreviewPagesResult | null>(null);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [busyLabel, setBusyLabel] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState('就绪 · 仅在本地离线运行');
  const [statusTone, setStatusTone] = useState<StatusTone>('idle');

  const api = window.duanwenApi;
  const ir = history.present;
  const blocks = ir?.bodyBlocks ?? [];
  const reviewFixes = ir?.reviewFixes ?? [];

  const pendingReviewCount =
    reviewFixes.filter((f) => f.status === 'pending').length +
    blocks.reduce(
      (sum, b) => sum + (b.kind === 'text' ? (b.diagnostics?.length ?? 0) : 0),
      0,
    );

  const commitIrChange = useCallback((nextIr: OfficialDocumentIR) => {
    setHistory((prev) => pushHistory(prev, nextIr));
  }, []);

  useEffect(() => {
    if (!api?.listProfiles) return;
    void api
      .listProfiles()
      .then((res) => {
        if (res?.presets?.length) {
          setProfiles(res.presets);
        }
      })
      .catch(() => {});
  }, [api]);

  const handleInspectEnv = useCallback(
    async (profileIdOverride?: string, priorityOverride?: 'wps_first' | 'office_first') => {
      if (!api?.inspectEnv) return;
      try {
        const res = await api.inspectEnv(
          profileIdOverride ?? ir?.profileId ?? 'by-xz-41-a-2020',
          priorityOverride ?? comEnginePriority,
        );
        setEnvInfo(res);
      } catch {
        // Ignore silent preflight failure
      }
    },
    [api, ir?.profileId, comEnginePriority],
  );

  useEffect(() => {
    void handleInspectEnv();
  }, [handleInspectEnv]);

  const handleInstallUserFonts = useCallback(async () => {
    if (!api?.installUserFonts) return;
    setBusyLabel('正在免管理员安装字体并复检…');
    try {
      const res = await api.installUserFonts(ir?.profileId ?? 'by-xz-41-a-2020');
      if (res) {
        setEnvInfo(res.inspectAfter);
        setStatusTone('ok');
        setStatusMessage(`已安装 ${res.installedFiles.length} 个字体文件并完成复检`);
      }
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '安装字体失败');
    } finally {
      setBusyLabel(null);
    }
  }, [api, ir?.profileId]);

  useEffect(() => {
    if (!api?.checkAutosave) return;
    void api
      .checkAutosave()
      .then((res) => {
        if (res?.hasDraft) {
          setHasAutosaveDraft(true);
        }
      })
      .catch(() => {});
  }, [api]);

  useEffect(() => {
    if (!ir || incognito || !api?.autosaveDraft) return;
    void api.autosaveDraft(ir, sessionDir).catch(() => {});
  }, [ir, sessionDir, incognito, api]);

  const handleChangeProfile = useCallback(
    (profileId: string) => {
      if (!ir) return;
      commitIrChange({ ...ir, profileId });
    },
    [ir, commitIrChange],
  );

  const handleImportProfile = useCallback(async () => {
    if (!api?.importProfile) return;
    setBusyLabel('正在导入自定义规范…');
    try {
      const res = await api.importProfile();
      if (res?.profile) {
        setProfiles((prev) => [
          ...prev.filter((p) => p.profileId !== res.profile.profileId),
          res.profile,
        ]);
        if (ir) {
          commitIrChange({ ...ir, profileId: res.profile.profileId });
        }
        setStatusTone('ok');
        setStatusMessage(`已导入规范预设：${res.profile.displayName}`);
      }
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '导入规范失败');
    } finally {
      setBusyLabel(null);
    }
  }, [api, ir, commitIrChange]);

  const handleChangePackageMode = useCallback(
    (mode: 'merged_single_doc' | 'main_doc_plus_renamed_folder' | 'main_doc_plus_zip') => {
      if (!ir) return;
      commitIrChange({
        ...ir,
        exportOptions: {
          packageMode: mode,
          emitNativeNumbering: ir.exportOptions?.emitNativeNumbering ?? false,
          generatePdf: ir.exportOptions?.generatePdf ?? false,
          comEnginePriority: ir.exportOptions?.comEnginePriority ?? comEnginePriority,
        },
      });
    },
    [ir, comEnginePriority, commitIrChange],
  );

  const handleAddAttachment = useCallback(async () => {
    if (!api?.pickAttachmentFile || !api?.addAttachment || !ir) return;
    const filePath = await api.pickAttachmentFile();
    if (!filePath) return;
    setBusyLabel('正在解析并载入附件…');
    try {
      const res = await api.addAttachment(ir, filePath, sessionDir);
      commitIrChange(res.ir);
      if (res.sessionDir) {
        setSessionDir(res.sessionDir);
      }
      setStatusTone(res.diagnostics.length > 0 ? 'error' : 'ok');
      setStatusMessage(
        res.diagnostics.length > 0
          ? res.diagnostics[0].message
          : `已添加附件「${res.item.title}」并同步正文附件说明`,
      );
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '添加附件失败');
    } finally {
      setBusyLabel(null);
    }
  }, [api, ir, sessionDir, commitIrChange]);

  const syncAttachmentsWithDaemon = useCallback(
    async (nextIr: OfficialDocumentIR) => {
      if (api?.syncAttachments) {
        try {
          const res = await api.syncAttachments(nextIr);
          commitIrChange(res.ir);
          return;
        } catch {
          // Fallback to local commit
        }
      }
      commitIrChange(nextIr);
    },
    [api, commitIrChange],
  );

  const handleUpdateAttachment = useCallback(
    (id: string, patch: Partial<AttachmentItem>) => {
      if (!ir) return;
      const nextAtts = (ir.attachments ?? []).map((a) => (a.id === id ? { ...a, ...patch } : a));
      const nextIr: OfficialDocumentIR = { ...ir, attachments: nextAtts };
      if (patch.title !== undefined) {
        void syncAttachmentsWithDaemon(nextIr);
      } else {
        commitIrChange(nextIr);
      }
    },
    [ir, commitIrChange, syncAttachmentsWithDaemon],
  );

  const handleMoveAttachment = useCallback(
    (id: string, dir: 'up' | 'down') => {
      if (!ir) return;
      const list = [...(ir.attachments ?? [])];
      const idx = list.findIndex((a) => a.id === id);
      if (idx === -1) return;
      const target = dir === 'up' ? idx - 1 : idx + 1;
      if (target < 0 || target >= list.length) return;
      [list[idx], list[target]] = [list[target], list[idx]];
      const reindexed = list.map((a, i) => ({ ...a, orderIndex: i + 1 }));
      void syncAttachmentsWithDaemon({ ...ir, attachments: reindexed });
    },
    [ir, syncAttachmentsWithDaemon],
  );

  const handleRemoveAttachment = useCallback(
    (id: string) => {
      if (!ir) return;
      const reindexed = (ir.attachments ?? [])
        .filter((a) => a.id !== id)
        .map((a, i) => ({ ...a, orderIndex: i + 1 }));
      void syncAttachmentsWithDaemon({ ...ir, attachments: reindexed });
    },
    [ir, syncAttachmentsWithDaemon],
  );

  const handleToggleNativeNumbering = useCallback(
    (enabled: boolean) => {
      if (!ir) return;
      commitIrChange({
        ...ir,
        exportOptions: {
          packageMode: ir.exportOptions?.packageMode ?? 'merged_single_doc',
          emitNativeNumbering: enabled,
          generatePdf: ir.exportOptions?.generatePdf ?? false,
          comEnginePriority: ir.exportOptions?.comEnginePriority ?? 'wps_first',
        },
      });
    },
    [ir, commitIrChange],
  );

  const handleUpdateHeader = useCallback(
    (headerBlock: HeaderBlock) => {
      if (!ir) return;
      commitIrChange({ ...ir, headerBlock });
    },
    [ir, commitIrChange],
  );

  const handleToggleFooterStamp = useCallback(
    (enabled: boolean) => {
      if (!ir) return;
      const existingIdx = ir.bodyBlocks.findIndex((b) => b.kind === 'footer_stamp');
      if (enabled) {
        if (existingIdx >= 0) {
          const nextBlocks = ir.bodyBlocks.map((b, i) =>
            i === existingIdx && b.kind === 'footer_stamp' ? { ...b, enabled: true } : b,
          );
          commitIrChange({ ...ir, bodyBlocks: nextBlocks });
        } else {
          const newFooter: FooterStampBlock = {
            id: 'blk_footer_stamp',
            kind: 'footer_stamp',
            enabled: true,
            ccOrg: '',
            printingOrg: '',
            printingDate: '',
            insertSectionBreakAfter: true,
          };
          commitIrChange({ ...ir, bodyBlocks: [...ir.bodyBlocks, newFooter] });
        }
      } else if (existingIdx >= 0) {
        commitIrChange({
          ...ir,
          bodyBlocks: ir.bodyBlocks.filter((_, i) => i !== existingIdx),
        });
      }
    },
    [ir, commitIrChange],
  );

  const handleUpdateFooterStamp = useCallback(
    (patch: Partial<FooterStampBlock>) => {
      if (!ir) return;
      const nextBlocks = ir.bodyBlocks.map((b) =>
        b.kind === 'footer_stamp' ? { ...b, ...patch } : b,
      );
      commitIrChange({ ...ir, bodyBlocks: nextBlocks });
    },
    [ir, commitIrChange],
  );

  const handleMoveFooterStamp = useCallback(
    (direction: 'up' | 'down' | 'after_active' | 'end') => {
      if (!ir) return;
      const idx = ir.bodyBlocks.findIndex((b) => b.kind === 'footer_stamp');
      if (idx === -1) return;
      const nextBlocks = [...ir.bodyBlocks];
      const [footer] = nextBlocks.splice(idx, 1);

      let target = idx;
      if (direction === 'up') {
        target = Math.max(0, idx - 1);
      } else if (direction === 'down') {
        target = Math.min(nextBlocks.length, idx + 1);
      } else if (direction === 'end') {
        target = nextBlocks.length;
      } else if (direction === 'after_active' && activeBlockId) {
        const activeIdx = nextBlocks.findIndex((b) => b.id === activeBlockId);
        target = activeIdx >= 0 ? activeIdx + 1 : nextBlocks.length;
      }

      nextBlocks.splice(target, 0, footer);
      commitIrChange({ ...ir, bodyBlocks: nextBlocks });
    },
    [ir, activeBlockId, commitIrChange],
  );

  const handleRoleChange = useCallback(
    (blockId: string, role: BlockRole) => {
      if (!ir) return;
      commitIrChange(updateBlockRole(ir, blockId, role));
    },
    [ir, commitIrChange],
  );

  const handleSplitActive = useCallback(() => {
    if (!ir || !activeBlockId) return;
    const next = splitTextBlock(ir, activeBlockId);
    if (next !== ir) {
      commitIrChange(next);
      setStatusTone('ok');
      setStatusMessage('已拆分为独立段落');
    }
  }, [ir, activeBlockId, commitIrChange]);

  const handleMergeActive = useCallback(() => {
    if (!ir || !activeBlockId) return;
    const next = mergeWithPreviousTextBlock(ir, activeBlockId);
    if (next !== ir) {
      commitIrChange(next);
      setStatusTone('ok');
      setStatusMessage('已合并至上一段');
    }
  }, [ir, activeBlockId, commitIrChange]);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === 'TEXTAREA' ||
          target.tagName === 'INPUT' ||
          target.isContentEditable);
      if (inInput || busyLabel) return;

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
        e.preventDefault();
        setHistory((prev) => (e.shiftKey ? redoHistory(prev) : undoHistory(prev)));
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') {
        e.preventDefault();
        setHistory((prev) => redoHistory(prev));
        return;
      }

      if (!ir || !activeBlockId) return;

      if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
        e.preventDefault();
        handleSplitActive();
        return;
      }
      if (!e.ctrlKey && !e.metaKey && !e.altKey) {
        const keyMap: Record<string, BlockRole> = {
          '0': 'body',
          '1': 'h1',
          '2': 'h2',
          '3': 'h3',
          '4': 'h4',
          t: 'main_title',
          T: 'main_title',
        };
        if (keyMap[e.key]) {
          e.preventDefault();
          handleRoleChange(activeBlockId, keyMap[e.key]);
        } else if (e.key === 'Backspace') {
          e.preventDefault();
          handleMergeActive();
        }
      }
    }

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [ir, activeBlockId, busyLabel, handleRoleChange, handleSplitActive, handleMergeActive]);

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
      setHistory(resetHistory(res.ir));
      setSessionDir(res.sessionDir);
      setActiveBlockId(res.ir.bodyBlocks[0]?.id ?? null);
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
      setHistory(resetHistory(res.ir));
      setSessionDir(res.sessionDir);
      setActiveBlockId(res.ir.bodyBlocks[0]?.id ?? null);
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
      commitIrChange(res.ir);
      setStatusTone('ok');
      setStatusMessage(action === 'accept' ? '已采纳该条修改建议' : '已忽略该条修改建议');
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '处理建议失败');
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleSaveProject() {
    if (!api?.saveProject || !ir) return;
    setBusyLabel('正在保存项目备份…');
    try {
      const res = await api.saveProject(ir, sessionDir);
      if (res) {
        setStatusTone('ok');
        setStatusMessage('已保存项目备份文件');
      }
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '保存项目失败');
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleOpenProject() {
    if (!api?.openProject) return;
    setBusyLabel('正在打开项目备份…');
    try {
      const res = await api.openProject();
      if (res) {
        setHistory(resetHistory(res.ir));
        setSessionDir(res.sessionDir);
        setActiveBlockId(res.ir.bodyBlocks[0]?.id ?? null);
        setHasAutosaveDraft(false);
        setStatusTone('ok');
        setStatusMessage(`已恢复项目：共 ${res.ir.bodyBlocks.length} 项内容`);
      }
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '打开项目失败');
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleRestoreAutosave() {
    if (!api?.restoreAutosave) return;
    setBusyLabel('正在恢复上次未完成草稿…');
    try {
      const res = await api.restoreAutosave();
      if (res) {
        setHistory(resetHistory(res.ir));
        setSessionDir(res.sessionDir);
        setActiveBlockId(res.ir.bodyBlocks[0]?.id ?? null);
        setHasAutosaveDraft(false);
        setStatusTone('ok');
        setStatusMessage('已恢复上次未完成草稿');
      }
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '恢复草稿失败');
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleDiscardAutosave() {
    setHasAutosaveDraft(false);
    if (api?.discardAutosave) {
      await api.discardAutosave().catch(() => {});
    }
  }

  async function handleToggleIncognito(next: boolean) {
    setIncognito(next);
    if (api?.setIncognito) {
      await api.setIncognito(next).catch(() => {});
    }
    setStatusTone('idle');
    setStatusMessage(
      next ? '已开启无痕模式：关闭窗口后将彻底清除临时草稿' : '已退出无痕模式：自动暂存草稿已恢复',
    );
  }

  async function handleSwitchViewMode(nextMode: 'flow' | 'paginated') {
    if (nextMode === 'flow') {
      setViewMode('flow');
      return;
    }
    if (!api?.previewPages || !ir) {
      return;
    }
    setBusyLabel('正在生成真实分页预览…');
    try {
      const res = await api.previewPages(ir, sessionDir);
      setPreviewMeta(res);
      setViewMode('paginated');
      setStatusTone('ok');
      setStatusMessage(
        res.isOddPages
          ? `真实分页预览已生成：共 ${res.pageCount} 页（奇数页，双面装订请注意）`
          : `真实分页预览已生成：共 ${res.pageCount} 页`,
      );
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '生成真实分页预览失败');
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
      const r = res.integrityReport;
      if (res.pdfDegradedWarning) {
        setStatusTone('error');
        setStatusMessage(res.pdfDegradedWarning);
      } else if (res.pdf) {
        setStatusTone('ok');
        const oddNote = res.pdf.isOddPages ? ' · 奇数页双面装订提醒' : '';
        setStatusMessage(
          `导出成功（Word + PDF 共 ${res.pdf.pageCount} 页${oddNote}，内容零增删校验通过：${r.visibleCharCount} 字）`,
        );
      } else {
        setStatusTone('ok');
        const pkgNote = res.packageArtifactPath ? ' · 已生成交付附件包' : '';
        const warnNote =
          res.attachmentWarnings && res.attachmentWarnings.length > 0
            ? `（提示：${res.attachmentWarnings[0]}）`
            : '';
        setStatusMessage(
          `导出成功${pkgNote}（内容零增删校验通过：${r.visibleCharCount} 字、${r.verifiedTables} 表、${r.verifiedImages} 图、${r.verifiedFormulas} 公式）${warnNote}`,
        );
      }
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(err instanceof Error ? err.message : '导出已阻断');
    } finally {
      setBusyLabel(null);
    }
  }

  function renderBlock(block: BodyBlock, idx: number) {
    const isActive = block.id === activeBlockId;
    const activeRing = isActive ? 'rounded bg-[#B91C1C]/[0.05] ring-1 ring-[#B91C1C]/30' : '';
    const nextBlock = blocks[idx + 1];
    const nextRole = nextBlock?.kind === 'text' ? nextBlock.role : undefined;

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
            onClick={() => setActiveBlockId(block.id)}
            className={`group relative cursor-pointer px-1 py-0.5 ${activeRing}`}
          >
            <RoleCapsule
              blockId={block.id}
              role={block.role}
              isActive={isActive}
              onSelectRole={(nextRole) => handleRoleChange(block.id, nextRole)}
            />
            <p className={`text-[#1E293B] ${paperClassForRole(block.role, nextRole)}`}>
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
              内嵌表格 · {block.rows} 行 × {block.cols} 列（只读保留，导出自动适配版心）
            </div>
            {block.previewSummary && (
              <div className="mt-1 truncate text-[#334155]">表头摘要：{block.previewSummary}</div>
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
        const idx = blocks.findIndex((b) => b.id === block.id);
        const hasFollowing = idx >= 0 && idx + 1 < blocks.length;
        return (
          <div key={block.id} data-block-id={block.id} data-testid="block-footer-stamp" className="my-4">
            <div className="border-y-2 border-[#1E293B] py-2 text-xs text-[#1E293B]">
              <div className="mb-1 flex items-center justify-between text-[11px] text-[#64748B]">
                <span>版记区域（可上下移动）</span>
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    onClick={() => handleMoveFooterStamp('up')}
                    className="rounded border border-[#CBD5E1] bg-white px-1.5 py-0.5 hover:border-[#1E293B]"
                  >
                    上移
                  </button>
                  <button
                    type="button"
                    onClick={() => handleMoveFooterStamp('down')}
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
                <span>{block.printingDate?.trim() ? `${block.printingDate}印发` : '（待填写印发日期）'}</span>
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

  return (
    <div className="flex h-screen flex-col bg-[#FAF9F6] text-[#1E293B]">
      <header className="flex h-14 shrink-0 items-center justify-between border-b border-[#CBD5E1] bg-white px-5">
        <div className="flex items-center gap-3">
          <div className="flex h-9 w-9 items-center justify-center p-1.5">
            <img
              src="./brand/duanwen-logo-icon.png"
              alt="端文标识"
              className="h-full w-full object-contain"
            />
          </div>
          <span className="text-base font-semibold tracking-wide text-[#1E293B]">端文</span>
          <span className="border-l border-[#CBD5E1] pl-3 text-xs text-[#334155]">
            {profiles.find((p) => p.profileId === (ir?.profileId ?? 'by-xz-41-a-2020'))
              ?.displayName ?? '公司内部报告（BY/XZ-41-A-2020）'}
          </span>
          <button
            type="button"
            onClick={() => setAboutOpen(true)}
            className="rounded border border-[#CBD5E1] bg-white px-2 py-0.5 text-[11px] text-[#334155] hover:border-[#1E293B] hover:text-[#1E293B]"
          >
            关于
          </button>
        </div>

        <div className="flex items-center gap-2">
          <label className="flex cursor-pointer items-center gap-1.5 rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2.5 py-1.5 text-xs text-[#334155]">
            <input
              type="checkbox"
              aria-label="无痕模式"
              checked={incognito}
              onChange={(e) => void handleToggleIncognito(e.target.checked)}
            />
            <span>无痕模式</span>
          </label>
          <button
            type="button"
            onClick={() => setHistory((prev) => undoHistory(prev))}
            disabled={history.past.length === 0 || Boolean(busyLabel)}
            className="min-w-[54px] rounded border border-[#CBD5E1] bg-white px-2 py-1.5 text-xs font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-40"
          >
            撤销
          </button>
          <button
            type="button"
            onClick={() => setHistory((prev) => redoHistory(prev))}
            disabled={history.future.length === 0 || Boolean(busyLabel)}
            className="min-w-[54px] rounded border border-[#CBD5E1] bg-white px-2 py-1.5 text-xs font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-40"
          >
            重做
          </button>
          <button
            type="button"
            onClick={handleOpenProject}
            disabled={Boolean(busyLabel)}
            className="min-w-[84px] rounded border border-[#CBD5E1] bg-white px-2.5 py-1.5 text-xs font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-50"
          >
            打开项目
          </button>
          <button
            type="button"
            onClick={handleSaveProject}
            disabled={!ir || Boolean(busyLabel)}
            className="min-w-[84px] rounded border border-[#CBD5E1] bg-white px-2.5 py-1.5 text-xs font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-40"
          >
            保存项目
          </button>
          <button
            type="button"
            onClick={handlePickSourceFile}
            disabled={Boolean(busyLabel)}
            className="min-w-[104px] rounded border border-[#CBD5E1] bg-white px-3 py-1.5 text-sm font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-50"
          >
            选择文档文件
          </button>
          <button
            type="button"
            onClick={handleExportDocx}
            disabled={!ir || Boolean(busyLabel)}
            className="min-w-[132px] rounded bg-[#B91C1C] px-4 py-1.5 text-sm font-medium text-white hover:bg-[#991B1B] disabled:opacity-40"
          >
            {busyLabel === '正在排版并校验内容完整性…' ? '正在导出…' : '导出 Word 文档'}
          </button>
        </div>
      </header>

      <div className="relative flex min-h-0 flex-1">
        <aside className="flex w-80 shrink-0 flex-col border-r border-[#CBD5E1] bg-white">
          <div
            role="tablist"
            aria-label="左侧控制栏"
            className="grid grid-cols-5 border-b border-[#CBD5E1]"
          >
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
                  pendingReviewCount > 0 ? 'bg-[#B91C1C] text-white' : 'invisible'
                }`}
              >
                {pendingReviewCount}
              </span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={leftTab === 'layout'}
              onClick={() => setLeftTab('layout')}
              className={`py-2.5 text-xs font-medium ${
                leftTab === 'layout'
                  ? 'border-b-2 border-[#B91C1C] text-[#B91C1C]'
                  : 'text-[#334155] hover:bg-[#FAF9F6]'
              }`}
            >
              版式
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={leftTab === 'attachments'}
              onClick={() => setLeftTab('attachments')}
              className={`py-2.5 text-xs font-medium ${
                leftTab === 'attachments'
                  ? 'border-b-2 border-[#B91C1C] text-[#B91C1C]'
                  : 'text-[#334155] hover:bg-[#FAF9F6]'
              }`}
            >
              附件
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

            {leftTab === 'layout' && (
              <LayoutPanel
                ir={ir}
                profiles={profiles}
                envInfo={envInfo}
                comEnginePriority={comEnginePriority}
                activeBlockId={activeBlockId}
                onChangeProfile={handleChangeProfile}
                onImportProfile={handleImportProfile}
                onChangeComEngine={(next) => {
                  setComEnginePriority(next);
                  if (ir) {
                    commitIrChange({
                      ...ir,
                      exportOptions: {
                        packageMode: ir.exportOptions?.packageMode ?? 'merged_single_doc',
                        emitNativeNumbering: ir.exportOptions?.emitNativeNumbering ?? false,
                        generatePdf: ir.exportOptions?.generatePdf ?? false,
                        comEnginePriority: next,
                      },
                    });
                  }
                }}
                onInspectEnv={() => void handleInspectEnv()}
                onInstallUserFonts={() => void handleInstallUserFonts()}
                onToggleNativeNumbering={handleToggleNativeNumbering}
                onUpdateHeader={handleUpdateHeader}
                onToggleFooterStamp={handleToggleFooterStamp}
                onUpdateFooterStamp={handleUpdateFooterStamp}
                onMoveFooterStamp={handleMoveFooterStamp}
              />
            )}

            {leftTab === 'attachments' && (
              <AttachmentsPanel
                ir={ir}
                disabled={Boolean(busyLabel)}
                onAddAttachment={() => void handleAddAttachment()}
                onUpdateAttachment={handleUpdateAttachment}
                onMoveAttachment={handleMoveAttachment}
                onRemoveAttachment={handleRemoveAttachment}
                onChangePackageMode={handleChangePackageMode}
              />
            )}
          </div>
        </aside>

        <main className="flex flex-1 flex-col overflow-hidden">
          <div className="flex h-11 shrink-0 items-center justify-between border-b border-[#CBD5E1] bg-white px-6 text-xs">
            <div className="flex items-center gap-1 rounded border border-[#CBD5E1] bg-[#FAF9F6] p-0.5">
              <button
                type="button"
                onClick={() => void handleSwitchViewMode('flow')}
                className={`min-w-[84px] rounded px-2.5 py-1 font-medium ${
                  viewMode === 'flow' ? 'bg-[#1E293B] text-white' : 'text-[#334155]'
                }`}
              >
                流式 A4
              </button>
              <button
                type="button"
                disabled={!ir || Boolean(busyLabel)}
                onClick={() => void handleSwitchViewMode('paginated')}
                className={`min-w-[100px] rounded px-2.5 py-1 font-medium disabled:opacity-40 ${
                  viewMode === 'paginated' ? 'bg-[#1E293B] text-white' : 'text-[#334155]'
                }`}
              >
                真实分页预览
              </button>
            </div>

            <div className="flex items-center gap-3">
              {previewMeta && viewMode === 'paginated' && (
                <span
                  data-testid="pagination-summary"
                  className={
                    previewMeta.isOddPages ? 'font-medium text-[#B91C1C]' : 'text-[#334155]'
                  }
                >
                  共 {previewMeta.pageCount} 页
                  {previewMeta.isOddPages ? ' · 奇数页（双面装订请注意末页留白）' : ''}
                </span>
              )}
              <label className="flex cursor-pointer items-center gap-1.5 text-[#334155]">
                <input
                  type="checkbox"
                  aria-label="同时导出 PDF"
                  disabled={!ir}
                  checked={Boolean(ir?.exportOptions?.generatePdf)}
                  onChange={(e) => {
                    if (!ir) return;
                    commitIrChange({
                      ...ir,
                      exportOptions: {
                        packageMode: ir.exportOptions?.packageMode ?? 'merged_single_doc',
                        emitNativeNumbering: ir.exportOptions?.emitNativeNumbering ?? false,
                        generatePdf: e.target.checked,
                        comEnginePriority,
                      },
                    });
                  }}
                />
                <span>同时导出 PDF</span>
              </label>
            </div>
          </div>

          <div className="flex-1 overflow-y-auto py-8 pl-28 pr-8">
            {viewMode === 'paginated' && previewMeta ? (
              <div
                data-testid="paginated-pdf-view"
                className="mx-auto flex h-[780px] max-w-[794px] flex-col border border-[#CBD5E1] bg-white"
              >
                <iframe
                  title="真实分页预览"
                  src={`file:///${previewMeta.pdfPath.replace(/\\/g, '/')}`}
                  className="h-full w-full flex-1 border-0"
                />
              </div>
            ) : (
              <div
                data-testid="a4-paper"
                className="mx-auto min-h-[780px] max-w-[794px] border border-[#CBD5E1] bg-white px-16 py-14"
              >
                {ir?.headerBlock?.enabled && (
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
                {blocks.length === 0 ? (
                  <div className="flex flex-col items-center justify-center gap-5 py-16 text-center">
                    <img
                      src="./brand/duanwen-splash-dark-16x9.png"
                      alt="端文（Duanwen）离线公文排版启动横幅"
                      className="w-full max-w-md rounded border border-[#CBD5E1] object-contain"
                    />
                    <div className="text-sm text-[#334155]">
                      请在左侧粘贴文稿或导入 Word / Markdown / 文本文件以预览公文版面
                    </div>
                  </div>
                ) : (
                  <div className="space-y-1">{blocks.map((block, idx) => renderBlock(block, idx))}</div>
                )}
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
        <div className="flex items-center gap-3">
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
          {hasAutosaveDraft && (
            <span data-testid="autosave-banner" className="flex items-center gap-2 text-[#B91C1C]">
              <span>检测到上次未完成草稿</span>
              <button
                type="button"
                onClick={() => void handleRestoreAutosave()}
                className="rounded bg-[#B91C1C] px-2 py-0.5 text-[11px] font-medium text-white"
              >
                恢复上次草稿
              </button>
              <button
                type="button"
                onClick={() => void handleDiscardAutosave()}
                className="rounded border border-[#CBD5E1] bg-white px-2 py-0.5 text-[11px] text-[#334155]"
              >
                忽略
              </button>
            </span>
          )}
        </div>
        <span className="text-[#64748B]">
          快捷键：1–4 标题 · 0 正文 · T 主标题 · Ctrl+Z 撤销
        </span>
      </footer>
      <AboutModal open={aboutOpen} onClose={() => setAboutOpen(false)} />
    </div>
  );
}
