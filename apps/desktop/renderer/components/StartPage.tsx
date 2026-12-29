import React, { useState } from 'react';
import type {
  EnvInspectResult,
  FooterStampBlock,
  HeaderBlock,
  ProfileSummary,
} from '../types';

export interface RecentFileEntry {
  filePath: string;
  name: string;
  profileName: string;
  updatedAt: string;
}

function getProfileMeta(profile: ProfileSummary): {
  shortName: string;
  code: string;
  tagline: string;
  details: string;
  wireframe: 'gbt-9704-2012' | 'regulation-writing-spec' | 'custom';
} {
  if (profile.profileId === 'gbt-9704-2012') {
    return {
      shortName: '党政机关公文',
      code: 'GB/T 9704-2012',
      tagline: '22×28 严格网格 · 含红头与版记',
      details: 'A4（上3.7 / 下3.5 / 左2.8 / 右2.6 cm）· 二级标题楷体不加粗 · 横排附件 90° 旋转页码',
      wireframe: 'gbt-9704-2012',
    };
  }
  if (profile.profileId === 'regulation-writing-spec') {
    return {
      shortName: '制度编写规范',
      code: '章/节/条/款/项/目',
      tagline: '29磅固定行距 · 22×28 网格 · 无红头',
      details: 'A4 版心 156×225 mm · 章黑体居中段前空一行 · 条号黑体接仿宋正文 · 目录仅列章与节',
      wireframe: 'regulation-writing-spec',
    };
  }
  const isReg = profile.structureMode === 'regulation';
  return {
    shortName: profile.displayName,
    code: isReg ? '自定义规范 · 制度体例' : '自定义规范 · 公文体例',
    tagline: isReg ? '已导入自定义制度体例预设' : '已导入自定义公文体例预设',
    details: '使用已导入的自定义版面、字体、间距与页码配置',
    wireframe: 'custom',
  };
}

function getFileHintByExt(ext: string): string {
  switch (ext) {
    case 'docx':
      return '标准 Word 文档 · 原生直读，保留正文插图、表格与公式';
    case 'doc':
      return '旧版 .doc 格式 · 将通过本机 WPS / Word 隔离进程静默转换后解析';
    case 'gdoc':
      return '端文自包含工程包 · 将直接还原上次精校状态、版记位置与附件池';
    case 'md':
    case 'txt':
      return '纯文本 / Markdown · 自动识别标题层级与段落结构，严守内容零增删';
    default:
      return '本地公文源文件 · 将自动解析并计算源文档内容指纹';
  }
}

function extractFileInfo(filePath: string): { name: string; ext: string; hint: string } {
  const baseName = filePath.replace(/^.*[\\/]/, '');
  const dotIdx = baseName.lastIndexOf('.');
  const ext = dotIdx > 0 ? baseName.slice(dotIdx + 1).toLowerCase() : 'txt';
  return {
    name: baseName,
    ext,
    hint: getFileHintByExt(ext),
  };
}

function MiniLayoutWireframe({
  type,
  selected,
}: {
  type: 'gbt-9704-2012' | 'regulation-writing-spec' | 'custom';
  selected: boolean;
}) {
  const stroke = selected ? '#1E293B' : '#94A3B8';
  const line = selected ? '#64748B' : '#CBD5E1';
  const red = '#B91C1C';

  if (type === 'gbt-9704-2012') {
    return (
      <svg width="42" height="56" viewBox="0 0 42 56" fill="none" className="shrink-0">
        <rect
          x="1"
          y="1"
          width="40"
          height="54"
          rx="2"
          fill="#FFFFFF"
          stroke={selected ? '#B91C1C' : '#CBD5E1'}
          strokeWidth="1.2"
        />
        <rect x="10" y="7" width="22" height="3" rx="0.6" fill={red} />
        <rect x="6" y="13" width="30" height="1.6" fill={red} />
        <rect x="6" y="15.8" width="30" height="0.7" fill={red} />
        <rect x="12" y="20" width="18" height="2" rx="0.5" fill={stroke} />
        <rect x="9" y="25" width="27" height="1.5" rx="0.4" fill={line} />
        <rect x="6" y="29" width="30" height="1.5" rx="0.4" fill={line} />
        <rect x="6" y="33" width="26" height="1.5" rx="0.4" fill={line} />
        <rect x="9" y="37" width="24" height="1.5" rx="0.4" fill={line} />
        <rect x="6" y="45" width="30" height="1" fill={stroke} />
        <rect x="6" y="49.5" width="30" height="1" fill={stroke} />
      </svg>
    );
  }

  if (type === 'regulation-writing-spec') {
    return (
      <svg width="42" height="56" viewBox="0 0 42 56" fill="none" className="shrink-0">
        <rect
          x="1"
          y="1"
          width="40"
          height="54"
          rx="2"
          fill="#FFFFFF"
          stroke={selected ? '#B91C1C' : '#CBD5E1'}
          strokeWidth="1.2"
        />
        <path d="M5 7V5H7M35 5H37V7M5 49V51H7M35 51H37V49" stroke="#CBD5E1" strokeWidth="1" />
        <rect x="10" y="9" width="22" height="2.6" rx="0.6" fill={stroke} />
        <rect x="14" y="14.5" width="14" height="1.6" rx="0.4" fill={stroke} />
        <rect x="9" y="20" width="7" height="1.8" rx="0.4" fill={stroke} />
        <rect x="17.5" y="20" width="18.5" height="1.5" rx="0.4" fill={line} />
        <rect x="6" y="24" width="30" height="1.5" rx="0.4" fill={line} />
        <rect x="9" y="28.5" width="7" height="1.8" rx="0.4" fill={stroke} />
        <rect x="17.5" y="28.5" width="18.5" height="1.5" rx="0.4" fill={line} />
        <rect x="14" y="34.5" width="14" height="1.6" rx="0.4" fill={stroke} />
        <rect x="9" y="39.5" width="7" height="1.8" rx="0.4" fill={stroke} />
        <rect x="17.5" y="39.5" width="18.5" height="1.5" rx="0.4" fill={line} />
        <rect x="26" y="48.5" width="9" height="1.2" rx="0.4" fill={line} />
      </svg>
    );
  }

  return (
    <svg width="42" height="56" viewBox="0 0 42 56" fill="none" className="shrink-0">
      <rect
        x="1"
        y="1"
        width="40"
        height="54"
        rx="2"
        fill="#FFFFFF"
        stroke={selected ? '#B91C1C' : '#CBD5E1'}
        strokeWidth="1.2"
        strokeDasharray="2.5 2"
      />
      <rect x="11" y="12" width="20" height="2.4" rx="0.6" fill={stroke} />
      <rect x="6" y="19" width="30" height="1.5" rx="0.4" fill={line} />
      <rect x="6" y="24" width="26" height="1.5" rx="0.4" fill={line} />
      <rect x="6" y="29" width="30" height="1.5" rx="0.4" fill={line} />
      <rect x="6" y="34" width="22" height="1.5" rx="0.4" fill={line} />
      <rect x="15" y="44" width="12" height="1.5" rx="0.4" fill={line} />
    </svg>
  );
}

interface StartPageProps {
  profiles: ProfileSummary[];
  profileId: string;
  headerBlock: HeaderBlock;
  footerBlock?: FooterStampBlock;
  draftText: string;
  busy: boolean;
  incognito: boolean;
  hasAutosaveDraft: boolean;
  recentFiles: RecentFileEntry[];
  envInfo: EnvInspectResult | null;
  onChangeDraftText: (text: string) => void;
  onChangeProfile: (profileId: string) => void;
  onUpdateHeader: (header: HeaderBlock) => void;
  onToggleFooterStamp: (enabled: boolean) => void;
  onPickSourceFile: () => Promise<string | null>;
  onResolveDroppedFilePath?: (file: File) => string;
  onStartWithFile: (filePath: string) => void;
  onStartWithText: () => void;
  onRestoreAutosave: () => void;
  onDiscardAutosave: () => void;
  onClearRecentFiles: () => void;
  onRemoveRecentFile: (filePath: string) => void;
  onOpenProfileSettings: () => void;
  onOpenFontSettings: () => void;
}

const SUPPORTED_EXTS = new Set(['docx', 'doc', 'txt', 'md', 'gdoc']);

export function StartPage({
  profiles,
  profileId,
  headerBlock,
  footerBlock,
  draftText,
  busy,
  incognito,
  hasAutosaveDraft,
  recentFiles,
  envInfo,
  onChangeDraftText,
  onChangeProfile,
  onUpdateHeader,
  onToggleFooterStamp,
  onPickSourceFile,
  onResolveDroppedFilePath,
  onStartWithFile,
  onStartWithText,
  onRestoreAutosave,
  onDiscardAutosave,
  onClearRecentFiles,
  onRemoveRecentFile,
  onOpenProfileSettings,
  onOpenFontSettings,
}: StartPageProps) {
  const [inputMode, setInputMode] = useState<'file' | 'paste'>('file');
  const [stagedFilePath, setStagedFilePath] = useState<string | null>(null);
  const [isDragOver, setIsDragOver] = useState(false);
  const [dropWarning, setDropWarning] = useState<string | null>(null);
  const [showAdvancedOptions, setShowAdvancedOptions] = useState(false);

  const selectedProfile = profiles.find((p) => p.profileId === profileId) ?? profiles[0];
  const selectedProfileMeta = selectedProfile ? getProfileMeta(selectedProfile) : null;
  const stagedInfo = stagedFilePath ? extractFileInfo(stagedFilePath) : null;
  const isGdocSelected = inputMode === 'file' && stagedInfo?.ext === 'gdoc';
  const canStart =
    !busy &&
    ((inputMode === 'file' && Boolean(stagedFilePath)) ||
      (inputMode === 'paste' && draftText.trim().length > 0));

  const missingFontCount = envInfo
    ? envInfo.fonts.filter((f) => !f.installed).length
    : 0;

  async function handleBrowseClick() {
    setDropWarning(null);
    const picked = await onPickSourceFile();
    if (picked) {
      setInputMode('file');
      setStagedFilePath(picked);
    }
  }

  function handleDrop(e: React.DragEvent<HTMLDivElement>) {
    e.preventDefault();
    e.stopPropagation();
    setIsDragOver(false);
    setDropWarning(null);
    const file = e.dataTransfer?.files?.[0];
    if (!file) return;
    const info = extractFileInfo(file.name);
    if (!SUPPORTED_EXTS.has(info.ext)) {
      setDropWarning(`暂不支持 .${info.ext} 格式，请拖入 .docx / .doc / .txt / .md / .gdoc 文件`);
      return;
    }
    const resolvedPath =
      onResolveDroppedFilePath?.(file) ||
      ((file as File & { path?: string }).path ?? '');
    if (!resolvedPath) {
      setDropWarning('未能获取拖入文件的本地路径，请点击此处通过文件选择器打开');
      return;
    }
    setInputMode('file');
    setStagedFilePath(resolvedPath);
  }

  function handleSubmitStart() {
    if (!canStart) return;
    if (inputMode === 'file' && stagedFilePath) {
      onStartWithFile(stagedFilePath);
    } else if (inputMode === 'paste' && draftText.trim()) {
      onStartWithText();
    }
  }

  return (
    <main
      data-testid="start-page"
      className="flex flex-1 items-start justify-center overflow-y-auto bg-[#FAF9F6] px-6 py-8 md:items-center"
    >
      <div className="grid w-full max-w-[920px] grid-cols-1 items-start gap-5 md:grid-cols-12">
        {/* 左侧主卡（8 列）：两步式新建排版任务，无巨型 Banner */}
        <div className="rounded-md border border-[#CBD5E1] bg-white p-6 md:col-span-8">
          <div className="mb-5 border-b border-[#E2E8F0] pb-3.5">
            <h1 className="text-base font-semibold text-[#1E293B]">新建排版任务</h1>
            <p className="mt-0.5 text-xs text-[#64748B]">
              拖入源公文或粘贴正文并选定排版规范，自动完成结构分层与版面格式化
            </p>
          </div>

          <div className="space-y-5">
            {/* 步骤 1：选择或拖入公文 */}
            <section className="space-y-2.5">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <span className="flex h-5 w-5 items-center justify-center rounded-full bg-[#1E293B] text-[11px] font-semibold text-white">
                    1
                  </span>
                  <h2 className="text-xs font-semibold text-[#1E293B]">选择或拖入公文</h2>
                </div>

                <div className="flex items-center rounded bg-[#F1F5F9] p-0.5 text-[11px]">
                  <button
                    type="button"
                    data-testid="start-mode-file"
                    onClick={() => setInputMode('file')}
                    className={`rounded px-2.5 py-0.5 transition-colors ${
                      inputMode === 'file'
                        ? 'bg-white font-medium text-[#1E293B]'
                        : 'text-[#64748B] hover:text-[#1E293B]'
                    }`}
                  >
                    本地文件
                  </button>
                  <button
                    type="button"
                    data-testid="start-mode-paste"
                    onClick={() => setInputMode('paste')}
                    className={`rounded px-2.5 py-0.5 transition-colors ${
                      inputMode === 'paste'
                        ? 'bg-white font-medium text-[#1E293B]'
                        : 'text-[#64748B] hover:text-[#1E293B]'
                    }`}
                  >
                    粘贴正文
                  </button>
                </div>
              </div>

              {inputMode === 'file' ? (
                <div className="space-y-2">
                  {!stagedInfo ? (
                    <div
                      role="button"
                      tabIndex={0}
                      data-testid="start-dropzone"
                      onClick={() => void handleBrowseClick()}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter' || e.key === ' ') {
                          e.preventDefault();
                          void handleBrowseClick();
                        }
                      }}
                      onDragEnter={(e) => {
                        e.preventDefault();
                        setIsDragOver(true);
                      }}
                      onDragOver={(e) => {
                        e.preventDefault();
                        setIsDragOver(true);
                      }}
                      onDragLeave={(e) => {
                        e.preventDefault();
                        setIsDragOver(false);
                      }}
                      onDrop={handleDrop}
                      className={`cursor-pointer rounded-md border border-dashed px-5 py-7 text-center transition-colors ${
                        isDragOver
                          ? 'border-[#B91C1C] bg-[#B91C1C]/[0.05]'
                          : 'border-[#CBD5E1] bg-[#FAF9F6] hover:border-[#94A3B8] hover:bg-[#F8FAFC]'
                      }`}
                    >
                      <div className="mx-auto mb-2 flex h-8 w-8 items-center justify-center rounded-full border border-[#CBD5E1] bg-white text-sm text-[#64748B]">
                        ↑
                      </div>
                      <div className="text-xs font-medium text-[#1E293B]">
                        {isDragOver
                          ? '松开鼠标即可载入公文'
                          : '将公文文件拖入此处，或点击浏览电脑文件'}
                      </div>
                      <div className="mt-1 text-[11px] text-[#64748B]">
                        支持 Word（.docx / .doc）、纯文本（.txt）、Markdown（.md）与端文项目包
                      </div>
                    </div>
                  ) : (
                    <div
                      data-testid="staged-file-card"
                      className="space-y-2 rounded-md border border-[#CBD5E1] bg-[#FAF9F6] p-3"
                    >
                      <div className="flex items-center justify-between gap-3">
                        <div className="flex min-w-0 items-center gap-2.5">
                          <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded border border-[#E2E8F0] bg-white text-[10px] font-bold uppercase text-[#B91C1C]">
                            {stagedInfo.ext}
                          </div>
                          <div className="min-w-0">
                            <div
                              className="truncate text-xs font-semibold text-[#1E293B]"
                              title={stagedInfo.name}
                            >
                              {stagedInfo.name}
                            </div>
                            <div className="mt-0.5 truncate text-[11px] text-[#64748B]">
                              {stagedFilePath}
                            </div>
                          </div>
                        </div>
                        <div className="flex shrink-0 items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => void handleBrowseClick()}
                            className="rounded border border-[#CBD5E1] bg-white px-2.5 py-1 text-[11px] text-[#334155] hover:bg-[#FAF9F6]"
                          >
                            重新选择
                          </button>
                          <button
                            type="button"
                            aria-label="移除已选文件"
                            onClick={() => setStagedFilePath(null)}
                            className="rounded px-1.5 py-1 text-xs text-[#64748B] hover:bg-white hover:text-[#B91C1C]"
                          >
                            ✕
                          </button>
                        </div>
                      </div>
                      <div className="rounded border border-[#E2E8F0] bg-white px-2.5 py-1.5 text-[11px] text-[#475569]">
                        {stagedInfo.hint}
                      </div>
                    </div>
                  )}

                  {dropWarning && (
                    <div className="rounded border border-[#B91C1C]/30 bg-[#B91C1C]/[0.06] px-3 py-1.5 text-[11px] text-[#B91C1C]">
                      {dropWarning}
                    </div>
                  )}
                </div>
              ) : (
                <div className="space-y-1.5">
                  <textarea
                    aria-label="待排版文稿"
                    rows={5}
                    value={draftText}
                    onChange={(e) => onChangeDraftText(e.target.value)}
                    placeholder="在此粘贴需要排版的公文或制度正文（支持从邮件、OA 或网页直接复制，严守内容零增删）…"
                    className="w-full resize-none rounded-md border border-[#CBD5E1] bg-[#FAF9F6] p-3 text-xs leading-relaxed text-[#1E293B] focus:border-[#B91C1C] focus:bg-white focus:outline-none"
                  />
                  <div className="flex items-center justify-between text-[11px] text-[#64748B]">
                    <span>当前已输入 {draftText.trim().length} 字</span>
                    <button
                      type="button"
                      onClick={() =>
                        onChangeDraftText(
                          '关于印发2026年度公文处理工作细则的通知\n各部门、各基层单位：\n为进一步提升公文标准化水平，现将《公文处理工作细则》印发给你们，请结合实际认真遵照执行。\n一、版面与字体基本要求\n公文用纸统一采用A4型，严格执行国家标准或单位内部规范。',
                        )
                      }
                      className="text-[#475569] hover:text-[#1E293B]"
                    >
                      填入示例公文
                    </button>
                  </div>
                </div>
              )}
            </section>

            {/* 步骤 2：选择排版版式 */}
            <section className="space-y-2.5">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <span className="flex h-5 w-5 items-center justify-center rounded-full bg-[#1E293B] text-[11px] font-semibold text-white">
                    2
                  </span>
                  <h2 className="text-xs font-semibold text-[#1E293B]">选择排版版式</h2>
                </div>
                <button
                  type="button"
                  onClick={onOpenProfileSettings}
                  className="text-[11px] text-[#64748B] hover:text-[#1E293B]"
                >
                  导入自定义规范 →
                </button>
              </div>

              {isGdocSelected ? (
                <div className="rounded-md border border-emerald-200 bg-emerald-50/50 p-3 text-xs text-[#334155]">
                  <div className="font-medium text-[#1E293B]">已识别为端文自包含项目包</div>
                  <div className="mt-0.5 text-[11px] text-[#475569]">
                    将自动恢复项目内保存的排版规范、红头版记与附件配置；进入工作台后仍可在「版式」栏随时切换。
                  </div>
                </div>
              ) : (
                <>
                  <div
                    role="radiogroup"
                    aria-label="排版规范预设"
                    className="grid grid-cols-1 gap-2.5 sm:grid-cols-2"
                  >
                    {profiles.map((p) => {
                      const meta = getProfileMeta(p);
                      const selected = p.profileId === profileId;
                      return (
                        <button
                          key={p.profileId}
                          type="button"
                          role="radio"
                          aria-checked={selected}
                          data-testid={`start-profile-${p.profileId}`}
                          onClick={() => onChangeProfile(p.profileId)}
                          className={`flex items-start gap-3 rounded-md border p-3 text-left transition-colors ${
                            selected
                              ? 'border-[#B91C1C] bg-[#B91C1C]/[0.04]'
                              : 'border-[#E2E8F0] bg-white hover:border-[#CBD5E1] hover:bg-[#FAF9F6]'
                          }`}
                        >
                          <MiniLayoutWireframe type={meta.wireframe} selected={selected} />
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center justify-between gap-1">
                              <span className="truncate text-xs font-semibold text-[#1E293B]">
                                {meta.shortName}
                              </span>
                              <span
                                className={`flex h-3.5 w-3.5 shrink-0 items-center justify-center rounded-full border ${
                                  selected ? 'border-[#B91C1C]' : 'border-[#CBD5E1]'
                                }`}
                              >
                                {selected && (
                                  <span className="h-2 w-2 rounded-full bg-[#B91C1C]" />
                                )}
                              </span>
                            </div>
                            <div className="mt-0.5 font-mono text-[11px] text-[#64748B]">
                              {meta.code}
                            </div>
                            <div className="mt-1 text-[11px] leading-snug text-[#475569]">
                              {meta.tagline}
                            </div>
                          </div>
                        </button>
                      );
                    })}
                  </div>

                  {/* 参数核对条 + 可折叠版头/版记预设 */}
                  {selectedProfileMeta && (
                    <div className="space-y-2 rounded-md border border-[#E2E8F0] bg-[#FAF9F6] px-3 py-2">
                      <div className="flex items-center justify-between gap-2 text-[11px]">
                        <span className="truncate text-[#475569]">
                          {selectedProfileMeta.details}
                        </span>
                        <button
                          type="button"
                          onClick={() => setShowAdvancedOptions((v) => !v)}
                          className="shrink-0 text-[#475569] hover:text-[#1E293B]"
                        >
                          {showAdvancedOptions ? '收起预设项 ▴' : '版头/版记预设 ▾'}
                        </button>
                      </div>

                      {showAdvancedOptions && (
                        <div className="flex flex-wrap items-center gap-x-5 gap-y-2 border-t border-[#E2E8F0] pt-2 text-[11px] text-[#334155]">
                          <label className="flex cursor-pointer items-center gap-1.5">
                            <input
                              type="checkbox"
                              checked={headerBlock.enabled}
                              onChange={(e) =>
                                onUpdateHeader({ ...headerBlock, enabled: e.target.checked })
                              }
                            />
                            <span>预设启用红头版头</span>
                          </label>
                          <label className="flex cursor-pointer items-center gap-1.5">
                            <input
                              type="checkbox"
                              checked={Boolean(footerBlock?.enabled)}
                              onChange={(e) => onToggleFooterStamp(e.target.checked)}
                            />
                            <span>预设启用文末版记</span>
                          </label>
                        </div>
                      )}
                    </div>
                  )}
                </>
              )}
            </section>

            {/* 底部主操作行 */}
            <div className="flex items-center justify-between gap-3 border-t border-[#E2E8F0] pt-3.5">
              <span className="text-[11px] text-[#64748B]">
                纯本地离线解析 · 严守内容零增删
              </span>
              <button
                type="button"
                data-testid="start-formatting-btn"
                disabled={!canStart}
                onClick={handleSubmitStart}
                className="rounded bg-[#B91C1C] px-5 py-2 text-xs font-medium text-white transition-colors hover:bg-[#991B1B] disabled:cursor-not-allowed disabled:opacity-40"
              >
                {busy ? '正在解析…' : '开始智能排版 →'}
              </button>
            </div>
          </div>
        </div>

        {/* 右侧安静辅助栏（4 列）：未完成草稿 + 最近处理 + 本机环境 */}
        <aside className="space-y-4 md:col-span-4">
          {hasAutosaveDraft && (
            <div
              data-testid="autosave-banner"
              className="space-y-2.5 rounded-md border border-amber-300/90 bg-white p-4"
            >
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold text-[#1E293B]">
                  检测到上次未完成草稿
                </span>
                <button
                  type="button"
                  onClick={onDiscardAutosave}
                  className="text-[11px] text-[#64748B] hover:text-[#1E293B]"
                >
                  忽略
                </button>
              </div>
              <p className="text-[11px] leading-5 text-[#475569]">
                上次会话意外中断前保留了自动暂存草稿，可一键恢复继续排版。
              </p>
              <button
                type="button"
                onClick={onRestoreAutosave}
                className="w-full rounded border border-[#CBD5E1] bg-white py-1.5 text-xs font-medium text-[#1E293B] hover:bg-[#FAF9F6]"
              >
                恢复上次草稿
              </button>
            </div>
          )}

          <div className="space-y-2.5 rounded-md border border-[#CBD5E1] bg-white p-4">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-[#1E293B]">最近处理</span>
              {recentFiles.length > 0 && (
                <button
                  type="button"
                  onClick={onClearRecentFiles}
                  className="text-[11px] text-[#64748B] hover:text-[#1E293B]"
                >
                  清空
                </button>
              )}
            </div>

            {recentFiles.length === 0 ? (
              <div className="py-5 text-center text-[11px] leading-5 text-[#94A3B8]">
                {incognito
                  ? '无痕隐私模式已开启，不记录最近文件'
                  : '暂无最近处理记录'}
              </div>
            ) : (
              <div className="divide-y divide-[#F1F5F9]">
                {recentFiles.map((item) => (
                  <div
                    key={item.filePath}
                    onClick={() => onStartWithFile(item.filePath)}
                    className="group flex cursor-pointer items-start justify-between gap-2 py-2 first:pt-0.5 last:pb-0"
                  >
                    <div className="min-w-0">
                      <div
                        className="truncate text-xs font-medium text-[#1E293B] group-hover:text-[#B91C1C]"
                        title={item.name}
                      >
                        {item.name}
                      </div>
                      <div className="mt-0.5 flex items-center gap-1.5 text-[11px] text-[#64748B]">
                        <span className="truncate">{item.profileName}</span>
                        <span>·</span>
                        <span className="shrink-0">{item.updatedAt}</span>
                      </div>
                    </div>
                    <button
                      type="button"
                      aria-label={`移除 ${item.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        onRemoveRecentFile(item.filePath);
                      }}
                      className="shrink-0 px-1 text-[11px] text-[#94A3B8] opacity-0 transition-opacity hover:text-[#B91C1C] group-hover:opacity-100"
                    >
                      ✕
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>

          <div className="space-y-2 rounded-md border border-[#CBD5E1] bg-white p-4 text-[11px]">
            <div className="font-semibold text-[#1E293B]">运行环境与隐私</div>
            <div className="flex items-center justify-between text-[#475569]">
              <span>国标字库状态</span>
              {envInfo ? (
                missingFontCount === 0 ? (
                  <span className="font-medium text-emerald-700">全部就绪</span>
                ) : (
                  <button
                    type="button"
                    onClick={onOpenFontSettings}
                    className="font-medium text-[#B91C1C] hover:underline"
                  >
                    缺 {missingFontCount} 款 · 查装
                  </button>
                )
              ) : (
                <span className="text-[#94A3B8]">待检测</span>
              )}
            </div>
            <div className="flex items-center justify-between text-[#475569]">
              <span>隐私保护</span>
              <span className="font-medium text-[#1E293B]">
                {incognito ? '无痕模式（退出清痕）' : '自动暂存草稿'}
              </span>
            </div>
          </div>
        </aside>
      </div>
    </main>
  );
}
