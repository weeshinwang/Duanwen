import React, { useEffect, useState } from 'react';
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
}: SettingsModalProps) {
  const [section, setSection] = useState<SettingsSection>(initialSection);

  useEffect(() => {
    if (open) {
      setSection(initialSection);
    }
  }, [open, initialSection]);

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
                    <div className="font-medium text-[#1E293B]">无痕模式</div>
                    <div className="mt-0.5 text-[11px] text-[#64748B]">
                      不保留自动暂存草稿，退出软件后彻底清除会话临时文件。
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
                <div className="flex items-center justify-between border-b border-[#CBD5E1] pb-2">
                  <h3 className="text-sm font-semibold text-[#1E293B]">规范预设管理</h3>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={onImportProfile}
                    className="rounded bg-[#1E293B] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[#334155]"
                  >
                    导入自定义规范
                  </button>
                </div>
                <div className="space-y-1.5">
                  {profiles.map((p) => (
                    <div
                      key={p.profileId}
                      className="flex items-center justify-between rounded border border-[#CBD5E1] bg-[#FAF9F6] px-3 py-2"
                    >
                      <span className="font-medium text-[#1E293B]">{p.displayName}</span>
                      <span className="text-[11px] text-[#64748B]">
                        {p.profileId === 'gbt-9704-2012'
                          ? '内置国标'
                          : p.profileId === 'regulation-writing-spec'
                            ? '内置规范'
                            : '自定义'}
                      </span>
                    </div>
                  ))}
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
