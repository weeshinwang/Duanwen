import React, { useCallback, useEffect, useRef, useState } from 'react';
import { AttachmentsPanel } from './components/AttachmentsPanel';
import { ExportModal, type PackageMode } from './components/ExportModal';
import { LayoutPanel } from './components/LayoutPanel';
import { OutlinePanel } from './components/OutlinePanel';
import { PaperCanvas } from './components/PaperCanvas';
import {
  countPendingSuggestions,
  ReviewPanel,
  SUGGESTION_CATEGORIES,
  type SuggestionCategoryId,
} from './components/ReviewPanel';
import { SettingsModal, type SettingsSection } from './components/SettingsModal';
import { StartPage, type RecentFileEntry } from './components/StartPage';
import { buildDefaultExportFileName } from './exportFileName';
import {
  EMPTY_HISTORY,
  mergeWithPreviousTextBlock,
  pushHistory,
  redoHistory,
  resetHistory,
  splitTextBlock,
  undoHistory,
  updateBlockContent,
  updateBlockRole,
  updateBlockRolesBatch,
  type IrHistoryState,
} from './history';
import { getRoleGroupsForProfile, getRoleLabelForProfile, isRegulationStructure } from './roles';
import type {
  AttachmentItem,
  BlockRole,
  EnvInspectResult,
  FooterStampBlock,
  HeaderBlock,
  OfficialDocumentIR,
  PreviewPagesResult,
  ProfileSummary,
} from './types';

const DEFAULT_PROFILE_ID = 'gbt-9704-2012';

const DEFAULT_PROFILES: ProfileSummary[] = [
  {
    profileId: DEFAULT_PROFILE_ID,
    displayName: '党政机关公文（GB/T 9704-2012）',
    isBuiltin: true,
    structureMode: 'official',
    headerBlockDefaultEnabled: true,
    footerStampDefaultEnabled: true,
  },
  {
    profileId: 'regulation-writing-spec',
    displayName: '制度编写规范',
    isBuiltin: true,
    structureMode: 'regulation',
    headerBlockDefaultEnabled: false,
    footerStampDefaultEnabled: false,
  },
];

type LeftTab = 'outline' | 'review' | 'layout' | 'attachments';
type StatusTone = 'idle' | 'ok' | 'error';

export function formatIpcError(err: unknown, fallback: string): string {
  const raw = err instanceof Error ? err.message : typeof err === 'string' ? err : '';
  const cleaned = raw
    .replace(/^Error invoking remote method '[^']+':\s*(?:Error:\s*)?/i, '')
    .replace(/\r?\n+/g, ' ')
    .trim();
  return cleaned || fallback;
}

export function App() {
  const [leftTab, setLeftTab] = useState<LeftTab>('layout');
  const [profiles, setProfiles] = useState<ProfileSummary[]>(DEFAULT_PROFILES);
  const [defaultProfileId, setDefaultProfileId] = useState<string>(DEFAULT_PROFILE_ID);
  const [defaultHeader, setDefaultHeader] = useState<HeaderBlock>({ enabled: false });
  const [defaultFooter, setDefaultFooter] = useState<FooterStampBlock | undefined>(undefined);
  const [draftText, setDraftText] = useState('');
  const [stripLeadingIndent, setStripLeadingIndent] = useState(true);
  const [history, setHistory] = useState<IrHistoryState>(EMPTY_HISTORY);
  const [sessionDir, setSessionDir] = useState<string | undefined>(undefined);
  const [activeBlockId, setActiveBlockId] = useState<string | null>(null);
  const [selectedBlockIds, setSelectedBlockIds] = useState<string[]>([]);
  const [lastAnchorBlockId, setLastAnchorBlockId] = useState<string | null>(null);
  const [multiSelectMode, setMultiSelectMode] = useState(false);
  const [batchMoreMenuOpen, setBatchMoreMenuOpen] = useState(false);
  const [isInlineEditing, setIsInlineEditing] = useState(false);
  const [marquee, setMarquee] = useState<{
    startX: number;
    startY: number;
    curX: number;
    curY: number;
  } | null>(null);
  const [incognito, setIncognito] = useState(true);
  const [hasAutosaveDraft, setHasAutosaveDraft] = useState(false);
  const [recentFiles, setRecentFiles] = useState<RecentFileEntry[]>(() => {
    try {
      const raw = window.localStorage.getItem('duanwen.recentFiles.v1');
      if (!raw) return [];
      const parsed = JSON.parse(raw);
      return Array.isArray(parsed) ? (parsed as RecentFileEntry[]).slice(0, 6) : [];
    } catch {
      return [];
    }
  });
  const [envInfo, setEnvInfo] = useState<EnvInspectResult | null>(null);
  const [comEnginePriority, setComEnginePriority] = useState<'wps_first' | 'office_first'>(
    'wps_first',
  );
  const [viewMode, setViewMode] = useState<'flow' | 'paginated'>('flow');
  const [previewMeta, setPreviewMeta] = useState<PreviewPagesResult | null>(null);
  const [exportModalOpen, setExportModalOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsSection, setSettingsSection] = useState<SettingsSection>('general');
  const [confirmNewOpen, setConfirmNewOpen] = useState(false);
  const [busyLabel, setBusyLabel] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState('就绪 · 仅在本地离线运行');
  const [statusTone, setStatusTone] = useState<StatusTone>('idle');
  const paperScrollRef = useRef<HTMLDivElement | null>(null);
  const marqueeActiveRef = useRef(false);
  const justFinishedMarqueeRef = useRef(false);

  const api = window.duanwenApi;
  const ir = history.present;
  const blocks = ir?.bodyBlocks ?? [];
  const reviewFixes = ir?.reviewFixes ?? [];
  const activeProfileId = ir?.profileId ?? defaultProfileId;
  const activeHeader = ir ? (ir.headerBlock ?? { enabled: false }) : defaultHeader;
  const activeFooter = ir
    ? ir.bodyBlocks.find((b): b is FooterStampBlock => b.kind === 'footer_stamp')
    : defaultFooter;
  const textBlockIds = blocks.filter((b) => b.kind === 'text').map((b) => b.id);
  const textBlockIdSet = new Set(textBlockIds);
  const selectedTextIds = selectedBlockIds.filter((id) => textBlockIdSet.has(id));
  const selectedTextIdSet = new Set(selectedTextIds);
  const selectedPendingFixIds = reviewFixes
    .filter((f) => f.status === 'pending' && selectedTextIdSet.has(f.blockId))
    .map((f) => f.fixId);

  const pendingSuggestionCount = countPendingSuggestions(blocks, reviewFixes);

  const commitIrChange = useCallback((nextIr: OfficialDocumentIR) => {
    setHistory((prev) => pushHistory(prev, nextIr));
  }, []);

  const applyDefaultsToNewIr = useCallback(
    (incoming: OfficialDocumentIR): OfficialDocumentIR => {
      const hasFooterInIncoming = incoming.bodyBlocks.some((b) => b.kind === 'footer_stamp');
      const nextBlocks =
        defaultFooter?.enabled && !hasFooterInIncoming
          ? [...incoming.bodyBlocks, { ...defaultFooter }]
          : incoming.bodyBlocks;
      return {
        ...incoming,
        profileId: defaultProfileId,
        headerBlock: defaultHeader.enabled ? { ...defaultHeader } : incoming.headerBlock,
        bodyBlocks: nextBlocks,
        exportOptions: {
          packageMode: incoming.exportOptions?.packageMode ?? 'merged_single_doc',
          emitNativeNumbering: incoming.exportOptions?.emitNativeNumbering ?? false,
          generatePdf: incoming.exportOptions?.generatePdf ?? false,
          comEnginePriority,
        },
      };
    },
    [defaultProfileId, defaultHeader, defaultFooter, comEnginePriority],
  );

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
          profileIdOverride ?? activeProfileId,
          priorityOverride ?? comEnginePriority,
        );
        setEnvInfo(res);
      } catch {
        // Ignore silent preflight failure
      }
    },
    [api, activeProfileId, comEnginePriority],
  );

  useEffect(() => {
    void handleInspectEnv();
  }, [handleInspectEnv]);

  const handleInstallUserFonts = useCallback(async () => {
    if (!api?.installUserFonts) return;
    setBusyLabel('正在免管理员安装字体并复检…');
    try {
      const res = await api.installUserFonts(activeProfileId);
      if (res) {
        setEnvInfo(res.inspectAfter);
        setStatusTone('ok');
        setStatusMessage(`已安装 ${res.installedFiles.length} 个字体文件并完成复检`);
      }
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(formatIpcError(err, '安装字体失败'));
    } finally {
      setBusyLabel(null);
    }
  }, [api, activeProfileId]);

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
      setDefaultProfileId(profileId);
      if (!ir) return;
      commitIrChange({ ...ir, profileId });
      if (api?.reclassifyDocument) {
        void api
          .reclassifyDocument(ir, profileId)
          .then((res) => {
            if (res?.ir) {
              commitIrChange(res.ir);
            }
          })
          .catch(() => {});
      }
    },
    [ir, api, commitIrChange],
  );

  const applyImportedProfile = useCallback(
    (profile: ProfileSummary) => {
      setProfiles((prev) => [
        ...prev.filter((p) => p.profileId !== profile.profileId),
        profile,
      ]);
      setDefaultProfileId(profile.profileId);
      if (ir) {
        commitIrChange({ ...ir, profileId: profile.profileId });
        if (api?.reclassifyDocument) {
          void api
            .reclassifyDocument(ir, profile.profileId)
            .then((res) => {
              if (res?.ir) {
                commitIrChange(res.ir);
              }
            })
            .catch(() => {});
        }
      }
      setStatusTone('ok');
      setStatusMessage(`已导入规范预设：${profile.displayName}`);
    },
    [api, ir, commitIrChange],
  );

  const handleImportProfile = useCallback(async () => {
    if (!api?.importProfile) return;
    setBusyLabel('正在导入自定义规范…');
    try {
      const res = await api.importProfile();
      if (res?.profile) {
        applyImportedProfile(res.profile);
      }
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(formatIpcError(err, '导入规范失败'));
    } finally {
      setBusyLabel(null);
    }
  }, [api, applyImportedProfile]);

  const handleImportProfileText = useCallback(
    async (content: string): Promise<{ ok: boolean; error?: string }> => {
      if (!api?.importProfileText) {
        return { ok: false, error: '当前环境不支持粘贴导入规范' };
      }
      setBusyLabel('正在校验并导入自定义规范…');
      try {
        const res = await api.importProfileText(content);
        if (res?.profile) {
          applyImportedProfile(res.profile);
          return { ok: true };
        }
        return { ok: false, error: '未返回规范信息' };
      } catch (err) {
        const msg = formatIpcError(err, '导入规范失败');
        setStatusTone('error');
        setStatusMessage(msg);
        return { ok: false, error: msg };
      } finally {
        setBusyLabel(null);
      }
    },
    [api, applyImportedProfile],
  );

  const handleDeleteProfile = useCallback(
    async (profileId: string) => {
      if (!api?.deleteProfile) return;
      setBusyLabel('正在删除自定义规范…');
      try {
        await api.deleteProfile(profileId);
        setProfiles((prev) => prev.filter((p) => p.profileId !== profileId));
        if (defaultProfileId === profileId) {
          setDefaultProfileId(DEFAULT_PROFILE_ID);
        }
        if (ir && ir.profileId === profileId) {
          commitIrChange({ ...ir, profileId: DEFAULT_PROFILE_ID });
        }
        setStatusTone('ok');
        setStatusMessage('已删除自定义规范预设');
      } catch (err) {
        setStatusTone('error');
        setStatusMessage(formatIpcError(err, '删除规范失败'));
      } finally {
        setBusyLabel(null);
      }
    },
    [api, defaultProfileId, ir, commitIrChange],
  );

  const handleUpdateExportOptions = useCallback(
    (patch: {
      generatePdf?: boolean;
      packageMode?: PackageMode;
      emitNativeNumbering?: boolean;
    }) => {
      if (!ir) return;
      commitIrChange({
        ...ir,
        exportOptions: {
          packageMode: patch.packageMode ?? ir.exportOptions?.packageMode ?? 'merged_single_doc',
          emitNativeNumbering:
            patch.emitNativeNumbering ?? ir.exportOptions?.emitNativeNumbering ?? false,
          generatePdf: patch.generatePdf ?? ir.exportOptions?.generatePdf ?? false,
          comEnginePriority: ir.exportOptions?.comEnginePriority ?? comEnginePriority,
        },
      });
    },
    [ir, comEnginePriority, commitIrChange],
  );

  const handleUpdateHeader = useCallback(
    (headerBlock: HeaderBlock) => {
      setDefaultHeader(headerBlock);
      if (ir) {
        commitIrChange({ ...ir, headerBlock });
      }
    },
    [ir, commitIrChange],
  );

  const handleToggleFooterStamp = useCallback(
    (enabled: boolean) => {
      if (!ir) {
        setDefaultFooter(
          enabled
            ? {
                id: 'blk_footer_stamp',
                kind: 'footer_stamp',
                enabled: true,
                ccOrg: '',
                printingOrg: '',
                printingDate: '',
                insertSectionBreakAfter: true,
              }
            : undefined,
        );
        return;
      }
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
      if (!ir) {
        setDefaultFooter((prev) => (prev ? { ...prev, ...patch } : prev));
        return;
      }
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

  const activeProfile = profiles.find((p) => p.profileId === activeProfileId);
  const activeProfileName = activeProfile?.displayName ?? '党政机关公文（GB/T 9704-2012）';
  const activeStructureMode = activeProfile?.structureMode;

  const handleBatchRoleChange = useCallback(
    (targetIds: string[], role: BlockRole) => {
      if (!ir) return;
      const validIds = targetIds.filter((id) =>
        ir.bodyBlocks.some((b) => b.kind === 'text' && b.id === id),
      );
      if (validIds.length === 0) return;
      commitIrChange(updateBlockRolesBatch(ir, validIds, role));
      setBatchMoreMenuOpen(false);
      if (validIds.length > 1) {
        const label = getRoleLabelForProfile(role, activeProfileId, activeStructureMode);
        setStatusTone('ok');
        setStatusMessage(`已将勾选的 ${validIds.length} 段统一设为「${label}」（单步可撤）`);
      }
    },
    [ir, commitIrChange, activeProfileId, activeStructureMode],
  );

  const handleRoleChange = useCallback(
    (blockId: string, role: BlockRole) => {
      if (!ir) return;
      if (selectedTextIds.length > 1 && selectedTextIds.includes(blockId)) {
        handleBatchRoleChange(selectedTextIds, role);
        return;
      }
      commitIrChange(updateBlockRole(ir, blockId, role));
    },
    [ir, selectedTextIds, handleBatchRoleChange, commitIrChange],
  );

  const handleToggleMultiSelectMode = useCallback(() => {
    setMultiSelectMode((prev) => {
      const next = !prev;
      if (!next) {
        setBatchMoreMenuOpen(false);
      }
      return next;
    });
  }, []);

  const handleSelectAllBlocks = useCallback(() => {
    setMultiSelectMode(true);
    setSelectedBlockIds(textBlockIds);
    setActiveBlockId(textBlockIds[0] ?? null);
  }, [textBlockIds]);

  const handleInvertSelection = useCallback(() => {
    setMultiSelectMode(true);
    const currentSet = new Set(selectedTextIds);
    const nextIds = textBlockIds.filter((id) => !currentSet.has(id));
    setSelectedBlockIds(nextIds);
    setActiveBlockId(nextIds[0] ?? null);
  }, [selectedTextIds, textBlockIds]);

  const handleClearSelection = useCallback(() => {
    setSelectedBlockIds([]);
    setActiveBlockId(null);
    setBatchMoreMenuOpen(false);
  }, []);

  const handleSelectBlock = useCallback(
    (blockId: string, event?: React.MouseEvent) => {
      if (justFinishedMarqueeRef.current) return;
      setBatchMoreMenuOpen(false);

      // Shift 连续范围勾选
      if (event?.shiftKey && lastAnchorBlockId) {
        const a = textBlockIds.indexOf(lastAnchorBlockId);
        const b = textBlockIds.indexOf(blockId);
        if (a !== -1 && b !== -1) {
          const [start, end] = a < b ? [a, b] : [b, a];
          const rangeIds = textBlockIds.slice(start, end + 1);
          setMultiSelectMode(true);
          setSelectedBlockIds((prev) =>
            multiSelectMode ? Array.from(new Set([...prev, ...rangeIds])) : rangeIds,
          );
          setActiveBlockId(blockId);
          return;
        }
      }

      // 多选模式下：单击直接勾选/取消勾选，无需按 Ctrl
      if (multiSelectMode) {
        setSelectedBlockIds((prev) => {
          const next = prev.includes(blockId)
            ? prev.filter((id) => id !== blockId)
            : [...prev, blockId];
          setActiveBlockId(next[next.length - 1] ?? null);
          return next;
        });
        setLastAnchorBlockId(blockId);
        return;
      }

      // 常规模式下：Ctrl/Cmd + 单击快捷进入多选模式
      if (event && (event.ctrlKey || event.metaKey)) {
        setMultiSelectMode(true);
        setSelectedBlockIds((prev) => {
          const base = prev.length > 0 ? prev : activeBlockId ? [activeBlockId] : [];
          const next = base.includes(blockId)
            ? base.filter((id) => id !== blockId)
            : [...base, blockId];
          setActiveBlockId(next[next.length - 1] ?? null);
          return next;
        });
        setLastAnchorBlockId(blockId);
        return;
      }

      setSelectedBlockIds([blockId]);
      setActiveBlockId(blockId);
      setLastAnchorBlockId(blockId);
    },
    [lastAnchorBlockId, textBlockIds, multiSelectMode, activeBlockId],
  );

  const handleCanvasMouseDown = useCallback(
    (e: React.MouseEvent<HTMLDivElement>) => {
      if (e.button !== 0 || viewMode !== 'flow' || !ir || isInlineEditing) return;
      const target = e.target as HTMLElement | null;
      if (target?.closest('button, input, textarea, select, [data-no-marquee="true"]')) return;

      setBatchMoreMenuOpen(false);
      const startX = e.clientX;
      const startY = e.clientY;
      const additive = e.ctrlKey || e.metaKey;
      const baseSelection = additive ? selectedBlockIds : [];
      marqueeActiveRef.current = true;
      justFinishedMarqueeRef.current = false;

      const onMouseMove = (moveEvent: MouseEvent) => {
        if (!marqueeActiveRef.current) return;
        const dx = Math.abs(moveEvent.clientX - startX);
        const dy = Math.abs(moveEvent.clientY - startY);
        if (dx < 6 && dy < 6) return;

        justFinishedMarqueeRef.current = true;
        setMultiSelectMode(true);
        const left = Math.min(startX, moveEvent.clientX);
        const right = Math.max(startX, moveEvent.clientX);
        const top = Math.min(startY, moveEvent.clientY);
        const bottom = Math.max(startY, moveEvent.clientY);
        setMarquee({ startX, startY, curX: moveEvent.clientX, curY: moveEvent.clientY });

        const container = paperScrollRef.current;
        if (!container) return;
        const hitIds: string[] = [];
        container.querySelectorAll<HTMLElement>('[data-selectable-block="true"]').forEach((el) => {
          const id = el.dataset.blockId;
          if (!id) return;
          const bRect = el.getBoundingClientRect();
          const intersects = !(
            bRect.right < left ||
            bRect.left > right ||
            bRect.bottom < top ||
            bRect.top > bottom
          );
          if (intersects) {
            hitIds.push(id);
          }
        });
        const nextIds = additive ? Array.from(new Set([...baseSelection, ...hitIds])) : hitIds;
        setSelectedBlockIds(nextIds);
        setActiveBlockId(nextIds[0] ?? null);
      };

      const onMouseUp = () => {
        marqueeActiveRef.current = false;
        setMarquee(null);
        window.removeEventListener('mousemove', onMouseMove);
        window.removeEventListener('mouseup', onMouseUp);
        if (justFinishedMarqueeRef.current) {
          window.setTimeout(() => {
            justFinishedMarqueeRef.current = false;
          }, 40);
        }
      };

      window.addEventListener('mousemove', onMouseMove);
      window.addEventListener('mouseup', onMouseUp);
    },
    [viewMode, ir, isInlineEditing, selectedBlockIds],
  );

  const handleEditBlockContent = useCallback(
    (blockId: string, nextContent: string) => {
      if (!ir) return;
      const updated = updateBlockContent(ir, blockId, nextContent);
      if (updated !== ir) {
        commitIrChange(updated);
        setStatusTone('ok');
        setStatusMessage('已更新段落文字（已记入撤销记录）');
      }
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
      setStatusMessage(formatIpcError(err, '添加附件失败'));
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

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === 'TEXTAREA' ||
          target.tagName === 'INPUT' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable);

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && !inInput) {
        e.preventDefault();
        if (e.shiftKey) {
          setHistory((prev) => redoHistory(prev));
        } else {
          setHistory((prev) => undoHistory(prev));
        }
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y' && !inInput) {
        e.preventDefault();
        setHistory((prev) => redoHistory(prev));
        return;
      }

      if (e.key === 'Escape' && !inInput) {
        setBatchMoreMenuOpen(false);
        if (multiSelectMode || selectedBlockIds.length > 1) {
          setMultiSelectMode(false);
          setSelectedBlockIds(activeBlockId ? [activeBlockId] : []);
        }
        return;
      }

      if (
        !inInput &&
        ir &&
        viewMode === 'flow' &&
        e.key.toLowerCase() === 'm' &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey
      ) {
        e.preventDefault();
        handleToggleMultiSelectMode();
        return;
      }

      const effectiveTargetIds =
        selectedTextIds.length > 0 ? selectedTextIds : activeBlockId ? [activeBlockId] : [];
      if (inInput || effectiveTargetIds.length === 0 || !ir) {
        return;
      }

      const roleShortcutMap: Record<string, BlockRole> = {
        '0': 'body',
        '1': 'h1',
        '2': 'h2',
        '3': 'h3',
        '4': 'h4',
        t: 'main_title',
      };
      const mapped = roleShortcutMap[e.key.toLowerCase()];
      if (mapped && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        if (effectiveTargetIds.length > 1) {
          handleBatchRoleChange(effectiveTargetIds, mapped);
        } else {
          handleRoleChange(effectiveTargetIds[0], mapped);
        }
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
        e.preventDefault();
        handleSplitActive();
        return;
      }

      if (e.key === 'Backspace' && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        handleMergeActive();
      }
    }

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    activeBlockId,
    selectedBlockIds.length,
    selectedTextIds,
    multiSelectMode,
    viewMode,
    ir,
    handleRoleChange,
    handleBatchRoleChange,
    handleToggleMultiSelectMode,
    handleSplitActive,
    handleMergeActive,
  ]);

  function handleRequestNew() {
    if (ir) {
      setConfirmNewOpen(true);
      return;
    }
    resetWorkspaceToNew();
  }

  function resetWorkspaceToNew() {
    setConfirmNewOpen(false);
    setHistory(EMPTY_HISTORY);
    setSessionDir(undefined);
    setActiveBlockId(null);
    setSelectedBlockIds([]);
    setLastAnchorBlockId(null);
    setMultiSelectMode(false);
    setBatchMoreMenuOpen(false);
    setViewMode('flow');
    setPreviewMeta(null);
    setDraftText('');
    setLeftTab('layout');
    setStatusTone('idle');
    setStatusMessage('已新建空白公文 · 可在下方粘贴正文或点击「打开」导入文件');
  }

  async function handleIngestText() {
    if (!api) return;
    if (!draftText.trim()) {
      setStatusTone('error');
      setStatusMessage('请先输入或粘贴公文正文');
      return;
    }
    setBusyLabel('正在解析文档…');
    try {
      const res = await api.ingestText(draftText, stripLeadingIndent, defaultProfileId);
      const nextIr = applyDefaultsToNewIr(res.ir);
      setHistory(resetHistory(nextIr));
      setSessionDir(res.sessionDir);
      const firstId = nextIr.bodyBlocks[0]?.id ?? null;
      setActiveBlockId(firstId);
      setSelectedBlockIds(firstId ? [firstId] : []);
      setLastAnchorBlockId(firstId);
      setMultiSelectMode(false);
      setViewMode('flow');
      setPreviewMeta(null);
      setLeftTab('outline');
      setStatusTone('ok');
      setStatusMessage(`已完成智能排版（共 ${nextIr.sourceFingerprint.visibleCharCount} 字）`);
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(formatIpcError(err, '文档解析失败'));
    } finally {
      setBusyLabel(null);
    }
  }

  function saveRecentFiles(next: RecentFileEntry[]) {
    setRecentFiles(next);
    try {
      window.localStorage.setItem('duanwen.recentFiles.v1', JSON.stringify(next));
    } catch {
      // ignore storage errors
    }
  }

  function recordRecentFile(filePath: string, profileDisplayName: string) {
    if (incognito) return;
    const name = filePath.replace(/^.*[\\/]/, '');
    const now = new Date();
    const hh = String(now.getHours()).padStart(2, '0');
    const mm = String(now.getMinutes()).padStart(2, '0');
    const entry: RecentFileEntry = {
      filePath,
      name,
      profileName: profileDisplayName,
      updatedAt: `${now.getMonth() + 1}月${now.getDate()}日 ${hh}:${mm}`,
    };
    const next = [entry, ...recentFiles.filter((r) => r.filePath !== filePath)].slice(0, 6);
    saveRecentFiles(next);
  }

  function handleClearRecentFiles() {
    saveRecentFiles([]);
    setStatusTone('idle');
    setStatusMessage('已清空最近处理记录');
  }

  function handleRemoveRecentFile(filePath: string) {
    saveRecentFiles(recentFiles.filter((r) => r.filePath !== filePath));
  }

  async function pickSourceFilePath(): Promise<string | null> {
    if (!api) return null;
    const picker = api.pickSourceFile ?? api.pickTxtFile;
    return picker();
  }

  async function ingestFileByPath(filePath: string) {
    if (!api || !filePath) return;

    setBusyLabel('正在打开并解析文件…');
    try {
      const isProject = filePath.toLowerCase().endsWith('.gdoc');
      const res = api.ingestFile
        ? await api.ingestFile(filePath, stripLeadingIndent, comEnginePriority, defaultProfileId)
        : await api.ingestTxtFile(filePath, stripLeadingIndent, defaultProfileId);
      const nextIr = isProject ? res.ir : applyDefaultsToNewIr(res.ir);
      setHistory(resetHistory(nextIr));
      setSessionDir(res.sessionDir);
      const firstId = nextIr.bodyBlocks[0]?.id ?? null;
      setActiveBlockId(firstId);
      setSelectedBlockIds(firstId ? [firstId] : []);
      setLastAnchorBlockId(firstId);
      setMultiSelectMode(false);
      setViewMode('flow');
      setPreviewMeta(null);
      setLeftTab('outline');
      const matchedProfile = profiles.find((p) => p.profileId === nextIr.profileId);
      recordRecentFile(filePath, matchedProfile?.displayName ?? activeProfileName);
      setStatusTone('ok');
      setStatusMessage(
        isProject
          ? `已打开端文项目（共 ${nextIr.sourceFingerprint.visibleCharCount} 字）`
          : `已导入文件（共 ${nextIr.sourceFingerprint.visibleCharCount} 字）`,
      );
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(formatIpcError(err, '打开文件失败'));
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleOpenFile() {
    const filePath = await pickSourceFilePath();
    if (!filePath) return;
    await ingestFileByPath(filePath);
  }

  async function handleReviewFix(fixId: string, action: 'accept' | 'ignore') {
    if (!api?.applyReviewFix || !ir) return;
    setBusyLabel(action === 'accept' ? '正在应用修改建议…' : '正在更新建议状态…');
    try {
      const res = await api.applyReviewFix(ir, fixId, action);
      commitIrChange(res.ir);
      setStatusTone('ok');
      setStatusMessage(action === 'accept' ? '已采纳并应用该条建议' : '已忽略该条建议');
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(formatIpcError(err, '处理建议失败'));
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleBatchReviewFixes(fixIds: string[], label: string) {
    if (!ir || fixIds.length === 0) return;
    if (!api?.applyReviewFixesBatch && !api?.applyReviewFix) return;
    setBusyLabel(`正在批量采纳${label}…`);
    try {
      if (api.applyReviewFixesBatch) {
        const res = await api.applyReviewFixesBatch(ir, fixIds, 'accept');
        commitIrChange(res.ir);
        setStatusTone('ok');
        setStatusMessage(`已一键采纳${label}全部 ${res.appliedCount} 项建议（单步可撤）`);
      } else if (api.applyReviewFix) {
        let currentIr = ir;
        let applied = 0;
        for (const fixId of fixIds) {
          const res = await api.applyReviewFix(currentIr, fixId, 'accept');
          currentIr = res.ir;
          applied += 1;
        }
        commitIrChange(currentIr);
        setStatusTone('ok');
        setStatusMessage(`已一键采纳${label}全部 ${applied} 项建议（单步可撤）`);
      }
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(formatIpcError(err, '批量采纳建议失败'));
    } finally {
      setBusyLabel(null);
    }
  }

  function handleAcceptCategoryFixes(categoryId: SuggestionCategoryId, fixIds: string[]) {
    const catName =
      SUGGESTION_CATEGORIES.find((c) => c.id === categoryId)?.name ?? '该分类';
    void handleBatchReviewFixes(fixIds, `「${catName}」`);
  }

  function handleAcceptSelectedRegionFixes() {
    if (selectedPendingFixIds.length === 0) return;
    void handleBatchReviewFixes(selectedPendingFixIds, `所选区域`);
  }

  function scrollBlockIntoAlignedView(blockId: string, anchorClientY?: number) {
    const el = document.querySelector(`[data-block-id="${blockId}"]`);
    if (!el) return;

    const container = paperScrollRef.current;
    if (container && typeof container.scrollTo === 'function') {
      const containerRect = container.getBoundingClientRect();
      const elRect = el.getBoundingClientRect();
      if (containerRect.height > 0) {
        const desiredTop =
          anchorClientY !== undefined
            ? Math.max(containerRect.top + 24, Math.min(containerRect.bottom - 80, anchorClientY))
            : containerRect.top + Math.max(24, (containerRect.height - elRect.height) / 2);
        const targetTop = Math.max(0, container.scrollTop + (elRect.top - desiredTop));
        container.scrollTo({ top: targetTop, behavior: 'smooth' });
        return;
      }
    }
    if (typeof el.scrollIntoView === 'function') {
      el.scrollIntoView({ behavior: 'smooth', block: 'center' });
    }
  }

  function handleJumpToBlock(blockId: string, anchorClientY?: number) {
    setActiveBlockId(blockId);
    setSelectedBlockIds([blockId]);
    setLastAnchorBlockId(blockId);
    if (viewMode === 'paginated') {
      setViewMode('flow');
      window.requestAnimationFrame(() => scrollBlockIntoAlignedView(blockId, anchorClientY));
      return;
    }
    scrollBlockIntoAlignedView(blockId, anchorClientY);
  }

  async function handleSaveProject() {
    if (!api?.saveProject || !ir) return;
    setBusyLabel('正在保存项目…');
    try {
      const res = await api.saveProject(ir, sessionDir);
      if (!res) {
        setStatusTone('idle');
        setStatusMessage('已取消保存');
        return;
      }
      setStatusTone('ok');
      setStatusMessage('项目已保存，可直接拷贝至其他电脑继续编辑');
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(formatIpcError(err, '保存项目失败'));
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleRestoreAutosave() {
    if (!api?.restoreAutosave) return;
    setBusyLabel('正在恢复上次草稿…');
    try {
      const res = await api.restoreAutosave();
      if (res) {
        setHistory(resetHistory(res.ir));
        setSessionDir(res.sessionDir);
        setActiveBlockId(res.ir.bodyBlocks[0]?.id ?? null);
        setHasAutosaveDraft(false);
        setLeftTab('outline');
        setStatusTone('ok');
        setStatusMessage(`已恢复上次草稿（共 ${res.ir.sourceFingerprint.visibleCharCount} 字）`);
      }
    } catch (err) {
      setStatusTone('error');
      setStatusMessage(formatIpcError(err, '恢复草稿失败'));
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleDiscardAutosave() {
    if (api?.discardAutosave) {
      await api.discardAutosave().catch(() => {});
    }
    setHasAutosaveDraft(false);
  }

  async function handleToggleIncognito(next: boolean) {
    setIncognito(next);
    if (api?.setIncognito) {
      await api.setIncognito(next).catch(() => {});
    }
    if (next) {
      setHasAutosaveDraft(false);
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
    if (!api?.previewPages || !ir) return;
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
      setStatusMessage(formatIpcError(err, '生成真实分页预览失败'));
    } finally {
      setBusyLabel(null);
    }
  }

  async function handleConfirmExport() {
    if (!api || !ir) return;
    setExportModalOpen(false);
    setBusyLabel('正在排版并校验内容完整性…');
    try {
      const defaultFileName = buildDefaultExportFileName(ir);
      const res = await api.exportDocx(ir, defaultFileName, sessionDir);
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
      setStatusMessage(formatIpcError(err, '导出已阻断'));
    } finally {
      setBusyLabel(null);
    }
  }

  const hasMissingFonts = Boolean(envInfo && !envInfo.allRequiredFontsInstalled);

  return (
    <div className="flex h-screen flex-col bg-[#FAF9F6] text-[#1E293B]">
      <header className="flex h-14 shrink-0 items-center justify-between border-b border-[#CBD5E1] bg-white px-5">
        <div className="flex min-w-0 items-center gap-3">
          <div className="flex h-9 w-9 shrink-0 items-center justify-center p-1.5">
            <img
              src="./brand/duanwen-logo-icon.png"
              alt="端文标识"
              className="h-full w-full object-contain"
            />
          </div>
          <span className="shrink-0 text-base font-semibold tracking-wide text-[#1E293B]">
            端文
          </span>
          <span className="truncate border-l border-[#CBD5E1] pl-3 text-xs text-[#64748B]">
            {ir ? activeProfileName : '离线公文与制度自动化排版'}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          {ir ? (
            <>
              {/* 1. 编辑组（弱化次操作） */}
              <div className="flex items-center gap-1" role="group" aria-label="编辑操作">
                <button
                  type="button"
                  onClick={() => setHistory((prev) => undoHistory(prev))}
                  disabled={history.past.length === 0 || Boolean(busyLabel)}
                  className="min-w-[48px] rounded px-2 py-1.5 text-xs font-medium text-[#334155] hover:bg-[#FAF9F6] hover:text-[#1E293B] disabled:opacity-35"
                >
                  撤销
                </button>
                <button
                  type="button"
                  onClick={() => setHistory((prev) => redoHistory(prev))}
                  disabled={history.future.length === 0 || Boolean(busyLabel)}
                  className="min-w-[48px] rounded px-2 py-1.5 text-xs font-medium text-[#334155] hover:bg-[#FAF9F6] hover:text-[#1E293B] disabled:opacity-35"
                >
                  重做
                </button>
              </div>

              <span className="h-4 w-px bg-[#CBD5E1]" aria-hidden="true" />

              {/* 2. 文件组 */}
              <div className="flex items-center gap-1.5" role="group" aria-label="文件操作">
                <button
                  type="button"
                  onClick={handleRequestNew}
                  disabled={Boolean(busyLabel)}
                  className="min-w-[56px] rounded border border-[#CBD5E1] bg-white px-2.5 py-1.5 text-xs font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-40"
                >
                  新建
                </button>
                <button
                  type="button"
                  onClick={() => void handleOpenFile()}
                  disabled={Boolean(busyLabel)}
                  className="min-w-[56px] rounded border border-[#CBD5E1] bg-white px-2.5 py-1.5 text-xs font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-40"
                >
                  打开
                </button>
                <button
                  type="button"
                  onClick={() => void handleSaveProject()}
                  disabled={Boolean(busyLabel)}
                  className="min-w-[56px] rounded border border-[#CBD5E1] bg-white px-2.5 py-1.5 text-xs font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-40"
                >
                  保存
                </button>
              </div>

              <span className="h-4 w-px bg-[#CBD5E1]" aria-hidden="true" />

              {/* 3. 主操作（唯一红色实心主按钮） */}
              <button
                type="button"
                onClick={() => setExportModalOpen(true)}
                disabled={Boolean(busyLabel)}
                className="min-w-[76px] rounded bg-[#B91C1C] px-4 py-1.5 text-sm font-medium text-white hover:bg-[#991B1B] disabled:opacity-40"
              >
                {busyLabel === '正在排版并校验内容完整性…' ? '导出中…' : '导出'}
              </button>

              <span className="h-4 w-px bg-[#CBD5E1]" aria-hidden="true" />
            </>
          ) : (
            <button
              type="button"
              onClick={() => void handleOpenFile()}
              disabled={Boolean(busyLabel)}
              className="min-w-[56px] rounded border border-[#CBD5E1] bg-white px-2.5 py-1.5 text-xs font-medium text-[#1E293B] hover:bg-[#FAF9F6] disabled:opacity-40"
            >
              打开
            </button>
          )}

          {/* 4. 系统入口 */}
          <button
            type="button"
            onClick={() => {
              setSettingsSection('general');
              setSettingsOpen(true);
            }}
            className="relative min-w-[56px] rounded border border-[#CBD5E1] bg-white px-2.5 py-1.5 text-xs font-medium text-[#334155] hover:border-[#1E293B] hover:text-[#1E293B]"
          >
            设置
            {hasMissingFonts && (
              <span
                title="本机缺少部分国标字体"
                className="absolute right-1 top-1 h-1.5 w-1.5 rounded-full bg-[#B91C1C]"
              />
            )}
          </button>
        </div>
      </header>

      <div className="relative flex min-h-0 flex-1">
        {!ir ? (
          <StartPage
            profiles={profiles}
            profileId={activeProfileId}
            headerBlock={activeHeader}
            footerBlock={activeFooter}
            draftText={draftText}
            busy={Boolean(busyLabel)}
            incognito={incognito}
            hasAutosaveDraft={hasAutosaveDraft}
            recentFiles={recentFiles}
            envInfo={envInfo}
            onChangeDraftText={setDraftText}
            onChangeProfile={handleChangeProfile}
            onUpdateHeader={handleUpdateHeader}
            onToggleFooterStamp={handleToggleFooterStamp}
            onPickSourceFile={pickSourceFilePath}
            onResolveDroppedFilePath={(file) => api?.getPathForFile?.(file) ?? ''}
            onStartWithFile={(fp) => void ingestFileByPath(fp)}
            onStartWithText={() => void handleIngestText()}
            onRestoreAutosave={() => void handleRestoreAutosave()}
            onDiscardAutosave={() => void handleDiscardAutosave()}
            onClearRecentFiles={handleClearRecentFiles}
            onRemoveRecentFile={handleRemoveRecentFile}
            onOpenProfileSettings={() => {
              setSettingsSection('profiles');
              setSettingsOpen(true);
            }}
            onOpenFontSettings={() => {
              setSettingsSection('fonts');
              setSettingsOpen(true);
            }}
          />
        ) : (
          <>
        <aside className="flex w-80 shrink-0 flex-col border-r border-[#CBD5E1] bg-white">
          <div
            role="tablist"
            aria-label="左侧控制栏"
            className="grid grid-cols-4 border-b border-[#CBD5E1]"
          >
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
              <span>建议</span>
              <span
                data-testid="suggestions-badge"
                className={`inline-flex min-w-[18px] justify-center rounded-full px-1 text-[10px] ${
                  pendingSuggestionCount > 0 ? 'bg-[#B91C1C] text-white' : 'invisible'
                }`}
              >
                {pendingSuggestionCount}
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
            {leftTab === 'outline' && (
              <OutlinePanel
                blocks={blocks}
                activeBlockId={activeBlockId}
                profileId={activeProfileId}
                structureMode={activeStructureMode}
                onJumpToBlock={handleJumpToBlock}
              />
            )}

            {leftTab === 'review' && (
              <ReviewPanel
                blocks={blocks}
                reviewFixes={reviewFixes}
                userExplicitEditsCount={ir?.userExplicitEditsCount ?? 0}
                activeBlockId={activeBlockId}
                disabled={Boolean(busyLabel)}
                onJumpToBlock={handleJumpToBlock}
                onHandleFix={(fixId, action) => void handleReviewFix(fixId, action)}
                onAcceptCategoryFixes={handleAcceptCategoryFixes}
              />
            )}

            {leftTab === 'layout' && (
              <LayoutPanel
                hasDocument={Boolean(ir)}
                profileId={activeProfileId}
                profiles={profiles}
                headerBlock={activeHeader}
                footerBlock={activeFooter}
                activeBlockId={activeBlockId}
                onChangeProfile={handleChangeProfile}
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
              />
            )}
          </div>
        </aside>

        <main className="flex flex-1 flex-col overflow-hidden">
          {ir && (
            <div
              data-no-marquee="true"
              className="flex h-11 shrink-0 items-center justify-between gap-3 border-b border-[#CBD5E1] bg-white px-5 text-xs"
            >
              <div className="flex items-center gap-2.5">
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
                    disabled={Boolean(busyLabel)}
                    onClick={() => void handleSwitchViewMode('paginated')}
                    className={`min-w-[100px] rounded px-2.5 py-1 font-medium disabled:opacity-40 ${
                      viewMode === 'paginated' ? 'bg-[#1E293B] text-white' : 'text-[#334155]'
                    }`}
                  >
                    真实分页预览
                  </button>
                </div>

                {viewMode === 'flow' && (
                  <button
                    type="button"
                    data-testid="toggle-multiselect-btn"
                    onClick={handleToggleMultiSelectMode}
                    className={`rounded border px-2.5 py-1 text-xs font-medium transition-colors ${
                      multiSelectMode
                        ? 'border-[#1E293B] bg-[#1E293B] text-white'
                        : 'border-[#CBD5E1] bg-white text-[#1E293B] hover:bg-[#FAF9F6]'
                    }`}
                  >
                    {multiSelectMode ? '退出多选 (Esc)' : '多选模式 (M)'}
                  </button>
                )}
              </div>

              {viewMode === 'flow' ? (
                <span className="truncate text-[11px] text-[#64748B]">
                  {multiSelectMode
                    ? '多选模式：单击勾选/取消，支持鼠标画框与 Shift 连选'
                    : '按住左键在纸面画框可批量勾选执行区域 · 双击文字行内编辑'}
                </span>
              ) : (
                previewMeta && (
                  <div className="flex items-center gap-3">
                    <span
                      data-testid="pagination-summary"
                      className={
                        previewMeta.isOddPages ? 'font-medium text-[#B91C1C]' : 'text-[#334155]'
                      }
                    >
                      共 {previewMeta.pageCount} 页
                      {previewMeta.isOddPages ? ' · 奇数页（双面装订请注意末页留白）' : ''}
                    </span>
                    <button
                      type="button"
                      data-testid="open-pdf-external-btn"
                      onClick={() => void api?.openFileExternal?.(previewMeta.pdfPath)}
                      className="rounded border border-[#CBD5E1] bg-white px-2.5 py-1 text-[11px] font-medium text-[#1E293B] hover:border-[#1E293B] hover:bg-[#FAF9F6]"
                    >
                      系统阅读器打开
                    </button>
                  </div>
                )
              )}
            </div>
          )}

          {ir && viewMode === 'flow' && (multiSelectMode || selectedTextIds.length > 1) && (
            <div
              data-no-marquee="true"
              data-testid="batch-action-bar"
              className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[#1E293B]/25 bg-[#FAF9F6] px-5 py-2 text-xs"
            >
              <div className="flex flex-wrap items-center gap-1.5">
                <span
                  data-testid="batch-selected-count"
                  className={`rounded px-2 py-0.5 font-medium ${
                    selectedTextIds.length > 0
                      ? 'bg-[#B91C1C] text-white'
                      : 'bg-[#E2E8F0] text-[#475569]'
                  }`}
                >
                  已勾选 {selectedTextIds.length} 段
                </span>
                <button
                  type="button"
                  onClick={handleSelectAllBlocks}
                  className="rounded border border-[#CBD5E1] bg-white px-2 py-0.5 text-[11px] text-[#334155] hover:bg-[#F1F5F9]"
                >
                  全选
                </button>
                <button
                  type="button"
                  onClick={handleInvertSelection}
                  className="rounded border border-[#CBD5E1] bg-white px-2 py-0.5 text-[11px] text-[#334155] hover:bg-[#F1F5F9]"
                >
                  反选
                </button>
                <button
                  type="button"
                  disabled={selectedTextIds.length === 0}
                  onClick={handleClearSelection}
                  className="rounded border border-[#CBD5E1] bg-white px-2 py-0.5 text-[11px] text-[#334155] hover:bg-[#F1F5F9] disabled:opacity-40"
                >
                  清空勾选
                </button>

                <span className="mx-1 h-3.5 w-px bg-[#CBD5E1]" aria-hidden="true" />

                {(isRegulationStructure(activeProfileId, activeStructureMode)
                  ? ([
                      { role: 'body', label: '款/正文 [0]' },
                      { role: 'h1', label: '章标题 [1]' },
                      { role: 'h2', label: '节标题 [2]' },
                      { role: 'numbered_point', label: '条文' },
                      { role: 'h3', label: '项（一） [3]' },
                      { role: 'h4', label: '目 1. [4]' },
                    ] as { role: BlockRole; label: string }[])
                  : ([
                      { role: 'body', label: '正文 [0]' },
                      { role: 'h1', label: '一级 [1]' },
                      { role: 'h2', label: '二级 [2]' },
                      { role: 'h3', label: '三级 [3]' },
                      { role: 'h4', label: '四级 [4]' },
                      { role: 'numbered_point', label: '序号要点' },
                      { role: 'dash_point', label: '破折号要点' },
                    ] as { role: BlockRole; label: string }[])
                ).map((btn) => (
                  <button
                    key={btn.role}
                    type="button"
                    disabled={selectedTextIds.length === 0}
                    data-testid={`batch-role-${btn.role}`}
                    onClick={() => handleBatchRoleChange(selectedTextIds, btn.role)}
                    className="rounded border border-[#CBD5E1] bg-white px-2 py-1 text-[11px] font-medium text-[#1E293B] hover:border-[#1E293B] hover:bg-[#F1F5F9] disabled:opacity-40"
                  >
                    {btn.label}
                  </button>
                ))}

                <div className="relative">
                  <button
                    type="button"
                    disabled={selectedTextIds.length === 0}
                    onClick={() => setBatchMoreMenuOpen((v) => !v)}
                    className="rounded border border-[#CBD5E1] bg-white px-2 py-1 text-[11px] text-[#334155] hover:bg-[#F1F5F9] disabled:opacity-40"
                  >
                    更多角色 ▾
                  </button>
                  {batchMoreMenuOpen && (
                    <div className="absolute left-0 top-full z-40 mt-1 w-64 rounded border border-[#CBD5E1] bg-white p-2 shadow-sm">
                      <div className="grid grid-cols-2 gap-2">
                        {getRoleGroupsForProfile(activeProfileId, activeStructureMode).map(
                          (group) => (
                            <div key={group.id}>
                              <div className="mb-1 border-b border-[#CBD5E1] px-1.5 pb-1 text-[10px] font-semibold text-[#64748B]">
                                {group.title}
                              </div>
                              <div className="space-y-0.5">
                                {group.options.map((opt) => (
                                  <button
                                    key={opt.role}
                                    type="button"
                                    onClick={() => handleBatchRoleChange(selectedTextIds, opt.role)}
                                    className="block w-full rounded px-1.5 py-1 text-left text-[11px] text-[#1E293B] hover:bg-[#FAF9F6]"
                                  >
                                    {opt.label}
                                  </button>
                                ))}
                              </div>
                            </div>
                          ),
                        )}
                      </div>
                    </div>
                  )}
                </div>

                {selectedPendingFixIds.length > 0 && (
                  <>
                    <span className="mx-1 h-3.5 w-px bg-[#CBD5E1]" aria-hidden="true" />
                    <button
                      type="button"
                      disabled={Boolean(busyLabel)}
                      data-testid="accept-selected-fixes-btn"
                      onClick={handleAcceptSelectedRegionFixes}
                      className="rounded bg-[#B91C1C] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[#991B1B] disabled:opacity-40"
                    >
                      采纳选区建议 ({selectedPendingFixIds.length})
                    </button>
                  </>
                )}
              </div>
            </div>
          )}

          <div
            ref={paperScrollRef}
            data-testid="paper-scroll-container"
            onMouseDown={handleCanvasMouseDown}
            onClick={() => {
              if (!justFinishedMarqueeRef.current && !multiSelectMode) {
                setBatchMoreMenuOpen(false);
                if (selectedBlockIds.length > 1) {
                  setSelectedBlockIds(activeBlockId ? [activeBlockId] : []);
                }
              }
            }}
            className={`relative flex-1 ${
              viewMode === 'paginated'
                ? 'flex flex-col overflow-y-auto px-6 py-4'
                : 'overflow-y-auto py-8 pl-28 pr-8'
            } ${marquee ? 'select-none' : ''}`}
          >
            <PaperCanvas
              ir={ir}
              blocks={blocks}
              activeBlockId={activeBlockId}
              selectedBlockIds={selectedBlockIds}
              multiSelectMode={multiSelectMode}
              structureMode={activeStructureMode}
              draftText={draftText}
              busy={Boolean(busyLabel)}
              viewMode={viewMode}
              previewMeta={previewMeta}
              onChangeDraftText={setDraftText}
              onIngestText={() => void handleIngestText()}
              onOpenFile={() => void handleOpenFile()}
              onSelectBlock={handleSelectBlock}
              onRoleChange={handleRoleChange}
              onEditBlockContent={handleEditBlockContent}
              onMoveFooterStamp={(dir) => handleMoveFooterStamp(dir)}
              onEditingChange={setIsInlineEditing}
            />

            {marquee && (
              <div
                data-testid="marquee-box"
                className="pointer-events-none fixed z-50 border border-[#1E293B] bg-[#1E293B]/10"
                style={{
                  left: Math.min(marquee.startX, marquee.curX),
                  top: Math.min(marquee.startY, marquee.curY),
                  width: Math.abs(marquee.curX - marquee.startX),
                  height: Math.abs(marquee.curY - marquee.startY),
                }}
              />
            )}
          </div>
        </main>
          </>
        )}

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

      <footer className="flex h-9 shrink-0 items-center justify-between gap-4 border-t border-[#CBD5E1] bg-white px-5 text-xs">
        <div className="flex min-w-0 flex-1 items-center gap-3">
          {incognito && (
            <span
              data-testid="incognito-indicator"
              className="shrink-0 rounded border border-[#1E293B] bg-[#1E293B] px-1.5 py-0.5 text-[10px] font-medium text-white"
            >
              无痕
            </span>
          )}
          <span
            data-testid="status-bar"
            title={statusMessage}
            className={
              statusTone === 'error'
                ? 'truncate font-medium text-[#B91C1C]'
                : statusTone === 'ok'
                  ? 'truncate font-medium text-[#1E293B]'
                  : 'truncate text-[#334155]'
            }
          >
            {statusMessage}
          </span>
          {ir && hasAutosaveDraft && (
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
        <span className="shrink-0 text-[#64748B]">
          {ir
            ? '双击段落编辑文字 · 1–4 标题 · 0 正文 · T 主标题 · Ctrl+Z 撤销'
            : '支持拖拽 .docx / .doc / .md / .txt · 全程本地离线处理'}
        </span>
      </footer>

      <ExportModal
        open={exportModalOpen}
        ir={ir}
        envInfo={envInfo}
        busy={Boolean(busyLabel)}
        onClose={() => setExportModalOpen(false)}
        onUpdateExportOptions={handleUpdateExportOptions}
        onOpenFontSettings={() => {
          setExportModalOpen(false);
          setSettingsSection('fonts');
          setSettingsOpen(true);
        }}
        onConfirmExport={() => void handleConfirmExport()}
      />

      <SettingsModal
        open={settingsOpen}
        initialSection={settingsSection}
        incognito={incognito}
        stripLeadingIndent={stripLeadingIndent}
        envInfo={envInfo}
        comEnginePriority={comEnginePriority}
        profiles={profiles}
        busy={Boolean(busyLabel)}
        onClose={() => setSettingsOpen(false)}
        onToggleIncognito={(next) => void handleToggleIncognito(next)}
        onToggleStripLeadingIndent={setStripLeadingIndent}
        onInspectEnv={() => void handleInspectEnv()}
        onInstallUserFonts={() => void handleInstallUserFonts()}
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
        onImportProfile={() => void handleImportProfile()}
        onImportProfileText={handleImportProfileText}
        onDeleteProfile={(pid) => void handleDeleteProfile(pid)}
      />

      {confirmNewOpen && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="确认新建公文"
          className="fixed inset-0 z-30 flex items-center justify-center bg-[#1E293B]/45 p-6"
        >
          <div className="w-full max-w-sm rounded border border-[#CBD5E1] bg-white p-5 text-xs">
            <h3 className="text-sm font-semibold text-[#1E293B]">新建空白公文？</h3>
            <p className="mt-2 leading-5 text-[#334155]">
              当前文档尚未关闭，新建将清空当前画布。如需保留，请先点击顶部「保存」。
            </p>
            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setConfirmNewOpen(false)}
                className="min-w-[64px] rounded border border-[#CBD5E1] bg-white px-3 py-1.5 font-medium text-[#334155] hover:bg-[#FAF9F6]"
              >
                取消
              </button>
              <button
                type="button"
                onClick={resetWorkspaceToNew}
                className="min-w-[84px] rounded bg-[#B91C1C] px-3 py-1.5 font-medium text-white hover:bg-[#991B1B]"
              >
                确认新建
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
