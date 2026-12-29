import React, { useEffect, useState } from 'react';
import { AI_PROFILE_GENERATION_PROMPT } from '../profilePrompt';
import type { EnvInspectResult, ProfileSummary } from '../types';

export type SettingsSection = 'general' | 'fonts' | 'profiles' | 'about';

interface SettingsModalProps {
  open: boolean;
  initialSection?: SettingsSection;
  incognito: boolean;
  stripLeadingIndent: boolean;
  envInfo: EnvInspectResult | null;
  comEnginePriority: 'wps_first' | 'office_first';
  profiles: ProfileSummary[];
  busy: boolean;
  onClose: () => void;
  onToggleIncognito: (enabled: boolean) => void;
  onToggleStripLeadingIndent: (enabled: boolean) => void;
  onInspectEnv: () => void;
  onInstallUserFonts: () => void;
  onChangeComEngine: (priority: 'wps_first' | 'office_first') => void;
  onImportProfile: () => void;
  onImportProfileText?: (content: string) => Promise<{ ok: boolean; error?: string }>;
  onDeleteProfile?: (profileId: string) => void;
}

export function SettingsModal({
  open,
  initialSection = 'general',
  incognito,
  stripLeadingIndent,
  envInfo,
  comEnginePriority,
  profiles,
  busy,
  onClose,
  onToggleIncognito,
  onToggleStripLeadingIndent,
  onInspectEnv,
  onInstallUserFonts,
  onChangeComEngine,
  onImportProfile,
  onImportProfileText,
  onDeleteProfile,
}: SettingsModalProps) {
  const [section, setSection] = useState<SettingsSection>(initialSection);
  const [promptCopied, setPromptCopied] = useState(false);
  const [pastePanelOpen, setPastePanelOpen] = useState(false);
  const [pasteContent, setPasteContent] = useState('');
  const [pasteError, setPasteError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setSection(initialSection);
      setPromptCopied(false);
      setPasteError(null);
    }
  }, [open, initialSection]);

  async function handleCopyAiPrompt() {
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(AI_PROFILE_GENERATION_PROMPT);
      } else {
        const ta = document.createElement('textarea');
        ta.value = AI_PROFILE_GENERATION_PROMPT;
        ta.style.position = 'fixed';
        ta.style.opacity = '0';
        document.body.appendChild(ta);
        ta.select();
        document.execCommand('copy');
        document.body.removeChild(ta);
      }
      setPromptCopied(true);
      window.setTimeout(() => setPromptCopied(false), 3500);
    } catch {
      setPasteError('无法访问系统剪贴板，请检查权限后重试');
    }
  }

  async function handleConfirmPasteImport() {
    const trimmed = pasteContent.trim();
    if (!trimmed) {
      setPasteError('请先粘贴 AI 生成的 JSON 或 TOML 规范配置');
      return;
    }
    if (!onImportProfileText) return;
    setPasteError(null);
    const res = await onImportProfileText(trimmed);
    if (res.ok) {
      setPasteContent('');
      setPastePanelOpen(false);
    } else {
      setPasteError(res.error ?? '导入规范失败，请检查 JSON 格式');
    }
  }

  if (!open) {
    return null;
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="设置"
      className="fixed inset-0 z-30 flex items-center justify-center bg-[#1E293B]/45 p-6"
    >
      <div className="flex w-full max-w-xl overflow-hidden rounded border border-[#CBD5E1] bg-white text-xs">
        <nav
          aria-label="设置分类"
          className="flex w-36 shrink-0 flex-col border-r border-[#CBD5E1] bg-[#FAF9F6] p-2.5"
        >
          <div className="mb-2 px-2 text-sm font-semibold text-[#1E293B]">设置</div>
          {(
            [
              ['general', '常规与隐私'],
              ['fonts', '字库与引擎'],
              ['profiles', '规范预设'],
              ['about', '关于端文'],
            ] as [SettingsSection, string][]
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setSection(id)}
              className={`mb-1 rounded px-2.5 py-2 text-left font-medium ${
                section === id
                  ? 'bg-[#1E293B] text-white'
                  : 'text-[#334155] hover:bg-white hover:text-[#1E293B]'
              }`}
            >
              {label}
            </button>
          ))}
        </nav>

        <div className="flex min-h-[360px] flex-1 flex-col justify-between p-5">
          <div>
            {section === 'general' && (
              <div className="space-y-4">
                <h3 className="border-b border-[#CBD5E1] pb-2 text-sm font-semibold text-[#1E293B]">
                  常规与隐私
                </h3>
                <label className="flex cursor-pointer items-start gap-2.5">
                  <input
                    type="checkbox"
                    aria-label="无痕模式"
                    checked={incognito}
                    onChange={(e) => onToggleIncognito(e.target.checked)}
                    className="mt-0.5"
                  />
                  <div>
                    <div className="font-medium text-[#1E293B]">无痕模式（隐私保护，默认开启）</div>
                    <div className="mt-0.5 text-[11px] text-[#64748B]">
                      不保留自动暂存草稿，退出软件后彻底清除会话临时文件。如需崩溃自动恢复，可关闭此开关。
                    </div>
                  </div>
                </label>

                <label className="flex cursor-pointer items-start gap-2.5">
                  <input
                    type="checkbox"
                    aria-label="仅移除段首多余空白缩进"
                    checked={stripLeadingIndent}
                    onChange={(e) => onToggleStripLeadingIndent(e.target.checked)}
                    className="mt-0.5"
                  />
                  <div>
                    <div className="font-medium text-[#1E293B]">导入时移除段首多余空白缩进</div>
                    <div className="mt-0.5 text-[11px] text-[#64748B]">
                      仅剥离段首手打空格与制表符，绝不修改任何正文可见字符。
                    </div>
                  </div>
                </label>
              </div>
            )}

            {section === 'fonts' && (
              <div className="space-y-4">
                <h3 className="border-b border-[#CBD5E1] pb-2 text-sm font-semibold text-[#1E293B]">
                  本机字库与办公引擎
                </h3>
                <div className="space-y-2 rounded border border-[#CBD5E1] bg-[#FAF9F6] p-3">
                  <div className="flex items-center justify-between">
                    <span className="font-medium text-[#1E293B]">国标字库检测</span>
                    <div className="flex gap-1.5">
                      <button
                        type="button"
                        disabled={busy}
                        onClick={onInspectEnv}
                        className="rounded border border-[#CBD5E1] bg-white px-2 py-1 text-[11px] hover:border-[#1E293B]"
                      >
                        复检
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={onInstallUserFonts}
                        className="rounded bg-[#1E293B] px-2.5 py-1 text-[11px] text-white hover:bg-[#334155]"
                      >
                        安装字体目录
                      </button>
                    </div>
                  </div>
                  {envInfo ? (
                    <div data-testid="env-font-summary" className="space-y-1 pt-1 text-[11px]">
                      <div
                        className={
                          envInfo.allRequiredFontsInstalled
                            ? 'text-[#1E293B]'
                            : 'font-medium text-[#B91C1C]'
                        }
                      >
                        {envInfo.allRequiredFontsInstalled
                          ? '所需国标字体已齐全'
                          : `缺少国标字体：${envInfo.fonts
                              .filter((f) => !f.installed)
                              .map((f) => f.familyName)
                              .join('、')}`}
                      </div>
                      {envInfo.fonts
                        .filter((f) => f.substitutedWarning)
                        .map((f) => (
                          <div key={f.familyName} className="text-[#B91C1C]">
                            {f.substitutedWarning}
                          </div>
                        ))}
                    </div>
                  ) : (
                    <div className="text-[11px] text-[#64748B]">点击「复检」查看本机字库状态</div>
                  )}
                </div>

                <div className="flex items-center justify-between rounded border border-[#CBD5E1] bg-[#FAF9F6] px-3 py-2.5">
                  <div>
                    <div className="font-medium text-[#1E293B]">分页与转图办公引擎</div>
                    <div className="text-[11px] text-[#64748B]">
                      用于真实分页预览、导出 PDF 及复杂表格转图
                    </div>
                  </div>
                  <select
                    aria-label="办公套件优先级"
                    value={comEnginePriority}
                    onChange={(e) =>
                      onChangeComEngine(e.target.value as 'wps_first' | 'office_first')
                    }
                    className="rounded border border-[#CBD5E1] bg-white px-2 py-1 text-xs"
                  >
                    <option value="wps_first">WPS 优先</option>
                    <option value="office_first">MS Office 优先</option>
                  </select>
                </div>
              </div>
            )}

            {section === 'profiles' && (
              <div className="space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#CBD5E1] pb-2">
                  <h3 className="text-sm font-semibold text-[#1E293B]">规范预设管理</h3>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCopyAiPrompt}
                      data-testid="copy-ai-profile-prompt-btn"
                      className="rounded border border-[#B91C1C] bg-white px-2.5 py-1 text-[11px] font-medium text-[#B91C1C] hover:bg-[#B91C1C]/5"
                    >
                      {promptCopied ? '已复制 AI 提示词' : '复制 AI 生成提示词'}
                    </button>
                    {onImportProfileText && (
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => {
                          setPastePanelOpen((prev) => !prev);
                          setPasteError(null);
                        }}
                        data-testid="toggle-paste-profile-btn"
                        className="rounded border border-[#CBD5E1] bg-white px-2.5 py-1 text-[11px] font-medium text-[#1E293B] hover:bg-[#FAF9F6]"
                      >
                        粘贴 JSON 导入
                      </button>
                    )}
                    <button
                      type="button"
                      disabled={busy}
                      onClick={onImportProfile}
                      className="rounded bg-[#1E293B] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[#334155]"
                    >
                      从文件导入
                    </button>
                  </div>
                </div>

                <div className="rounded border border-[#CBD5E1] bg-[#FAF9F6] px-3 py-2 text-[11px] leading-5 text-[#475569]">
                  <span className="font-medium text-[#1E293B]">用 AI 快速制作单位规范：</span>
                  点击「复制 AI 生成提示词」发给任意 AI 智能体，再附上单位的 Word/PDF 排版规定或截图；若关键参数缺失，AI 会先逐项追问补充，确认后生成 JSON 粘回下方即可永久保存。
                </div>

                {promptCopied && (
                  <div
                    data-testid="ai-prompt-copied-hint"
                    className="rounded border border-emerald-200 bg-emerald-50 px-3 py-1.5 text-[11px] text-emerald-800"
                  >
                    已复制规范生成提示词！发给任意 AI 智能体并附上排版要求，完成后点击「粘贴 JSON 导入」即可。
                  </div>
                )}

                {pastePanelOpen && (
                  <div
                    data-testid="paste-profile-panel"
                    className="space-y-2 rounded border border-[#CBD5E1] bg-white p-2.5"
                  >
                    <label
                      htmlFor="paste-profile-textarea"
                      className="block text-[11px] font-medium text-[#1E293B]"
                    >
                      粘贴 AI 生成的规范配置（支持直接粘贴含 ```json 代码块的回复）
                    </label>
                    <textarea
                      id="paste-profile-textarea"
                      aria-label="规范配置 JSON 内容"
                      rows={6}
                      value={pasteContent}
                      onChange={(e) => {
                        setPasteContent(e.target.value);
                        if (pasteError) setPasteError(null);
                      }}
                      placeholder={'{\n  "profileId": "acme-regulation-2026",\n  "displayName": "XX单位制度编写规范",\n  ...\n}'}
                      className="w-full rounded border border-[#CBD5E1] bg-[#FAF9F6] p-2 font-mono text-[11px] text-[#1E293B] focus:border-[#1E293B] focus:outline-none"
                    />
                    {pasteError && (
                      <div
                        data-testid="paste-profile-error"
                        className="rounded bg-[#B91C1C]/10 px-2.5 py-1.5 text-[11px] text-[#B91C1C]"
                      >
                        {pasteError}
                      </div>
                    )}
                    <div className="flex justify-end gap-1.5">
                      <button
                        type="button"
                        onClick={() => {
                          setPastePanelOpen(false);
                          setPasteError(null);
                        }}
                        className="rounded border border-[#CBD5E1] bg-white px-2.5 py-1 text-[11px] text-[#334155] hover:bg-[#FAF9F6]"
                      >
                        取消
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={handleConfirmPasteImport}
                        data-testid="confirm-paste-profile-btn"
                        className="rounded bg-[#B91C1C] px-3 py-1 text-[11px] font-medium text-white hover:bg-[#991B1B]"
                      >
                        校验并导入
                      </button>
                    </div>
                  </div>
                )}

                <div className="space-y-1.5">
                  {profiles.map((p) => {
                    const isBuiltin =
                      p.isBuiltin ??
                      (p.profileId === 'gbt-9704-2012' ||
                        p.profileId === 'regulation-writing-spec');
                    const modeLabel =
                      p.structureMode === 'regulation' ||
                      (!p.structureMode && p.profileId === 'regulation-writing-spec')
                        ? '制度体例'
                        : '公文体例';
                    return (
                      <div
                        key={p.profileId}
                        data-testid={`profile-row-${p.profileId}`}
                        className="flex items-center justify-between gap-2 rounded border border-[#CBD5E1] bg-[#FAF9F6] px-3 py-2"
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <span className="truncate font-medium text-[#1E293B]">
                            {p.displayName}
                          </span>
                          <span className="shrink-0 rounded border border-[#CBD5E1] bg-white px-1.5 py-0.5 text-[10px] text-[#475569]">
                            {modeLabel}
                          </span>
                        </div>
                        <div className="flex shrink-0 items-center gap-2">
                          <span className="text-[11px] text-[#64748B]">
                            {p.profileId === 'gbt-9704-2012'
                              ? '内置国标'
                              : isBuiltin
                                ? '内置规范'
                                : '自定义'}
                          </span>
                          {!isBuiltin && onDeleteProfile && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => onDeleteProfile(p.profileId)}
                              aria-label={`删除规范 ${p.displayName}`}
                              className="rounded border border-[#CBD5E1] bg-white px-2 py-0.5 text-[11px] text-[#B91C1C] hover:border-[#B91C1C] hover:bg-[#B91C1C]/5"
                            >
                              删除
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}

            {section === 'about' && (
              <div className="space-y-3">
                <div className="overflow-hidden rounded border border-[#CBD5E1] bg-white p-3">
                  <img
                    src="./brand/duanwen-lockup-light-16x9.png"
                    alt="端文（Duanwen）横版品牌标识"
                    className="mx-auto h-28 w-auto object-contain"
                  />
                </div>
                <div className="flex items-center justify-between border-b border-[#CBD5E1] pb-2">
                  <span className="text-sm font-semibold text-[#1E293B]">端文（Duanwen）v1.0.2</span>
                  <span className="rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-0.5 text-[11px] text-[#1E293B]">
                    离线公文排版桌面版
                  </span>
                </div>
                <p className="leading-5 text-[#334155]">
                  严格遵循内容零增删红线，仅对版面格式与结构样式进行自动化编排，导出前自动执行全量内容完整性核验。
                </p>
                <ul className="list-disc space-y-1 pl-4 text-[#334155]">
                  <li>纯本地离线运行，零外部网络请求，支持无痕模式退出清痕</li>
                  <li>免管理员权限安装与绿色便携运行，不捆绑任何商业字体文件</li>
                  <li>内置党政机关公文格式（GB/T 9704-2012），支持自定义规范导入</li>
                </ul>
              </div>
            )}
          </div>

          <div className="mt-5 flex justify-end border-t border-[#CBD5E1] pt-3">
            <button
              type="button"
              onClick={onClose}
              className="min-w-[76px] rounded bg-[#1E293B] px-4 py-1.5 text-xs font-medium text-white hover:bg-[#334155]"
            >
              完成
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
