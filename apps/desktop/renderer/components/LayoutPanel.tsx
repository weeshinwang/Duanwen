import React, { useState } from 'react';
import type {
  EnvInspectResult,
  FooterStampBlock,
  HeaderBlock,
  HeaderTemplate,
  OfficialDocumentIR,
  ProfileSummary,
} from '../types';

const TEMPLATES_STORAGE_KEY = 'duanwen.headerTemplates.v1';

function loadSavedTemplates(): HeaderTemplate[] {
  try {
    const raw = window.localStorage.getItem(TEMPLATES_STORAGE_KEY);
    return raw ? (JSON.parse(raw) as HeaderTemplate[]) : [];
  } catch {
    return [];
  }
}

function persistTemplates(list: HeaderTemplate[]): void {
  try {
    window.localStorage.setItem(TEMPLATES_STORAGE_KEY, JSON.stringify(list));
  } catch {
    // Ignore storage quota errors in restricted environments
  }
}

interface LayoutPanelProps {
  ir: OfficialDocumentIR | null;
  profiles: ProfileSummary[];
  envInfo: EnvInspectResult | null;
  comEnginePriority: 'wps_first' | 'office_first';
  activeBlockId: string | null;
  onChangeProfile: (profileId: string) => void;
  onImportProfile: () => void;
  onChangeComEngine: (priority: 'wps_first' | 'office_first') => void;
  onInspectEnv: () => void;
  onInstallUserFonts: () => void;
  onToggleNativeNumbering: (enabled: boolean) => void;
  onUpdateHeader: (header: HeaderBlock) => void;
  onToggleFooterStamp: (enabled: boolean) => void;
  onUpdateFooterStamp: (patch: Partial<FooterStampBlock>) => void;
  onMoveFooterStamp: (direction: 'up' | 'down' | 'after_active' | 'end') => void;
}

export function LayoutPanel({
  ir,
  profiles,
  envInfo,
  comEnginePriority,
  activeBlockId,
  onChangeProfile,
  onImportProfile,
  onChangeComEngine,
  onInspectEnv,
  onInstallUserFonts,
  onToggleNativeNumbering,
  onUpdateHeader,
  onToggleFooterStamp,
  onUpdateFooterStamp,
  onMoveFooterStamp,
}: LayoutPanelProps) {
  const [templates, setTemplates] = useState<HeaderTemplate[]>(() => loadSavedTemplates());
  const [templateName, setTemplateName] = useState('');

  if (!ir) {
    return (
      <div className="py-10 text-center text-xs text-[#64748B]">
        导入文档后可在此切换规范预设、红头版头与版记位置
      </div>
    );
  }

  const header: HeaderBlock = ir.headerBlock ?? { enabled: false };
  const footerBlock = ir.bodyBlocks.find(
    (b): b is FooterStampBlock => b.kind === 'footer_stamp',
  );
  const nativeNumbering = ir.exportOptions?.emitNativeNumbering ?? false;

  function handleSaveTemplate() {
    const name = templateName.trim() || header.issuingOrgBanner?.trim() || '常用红头模板';
    const next: HeaderTemplate = {
      id: `tpl_${Date.now()}`,
      name,
      issuingOrgBanner: header.issuingOrgBanner ?? '',
      docNumber: header.docNumber ?? '',
      signatory: header.signatory ?? '',
    };
    const updated = [next, ...templates.filter((t) => t.name !== name)];
    setTemplates(updated);
    persistTemplates(updated);
    setTemplateName('');
  }

  return (
    <div className="space-y-4 overflow-y-auto pr-1 text-xs">
      <section className="space-y-2 border-b border-[#CBD5E1] pb-3">
        <div className="flex items-center justify-between">
          <h3 className="font-semibold text-[#1E293B]">规范预设</h3>
          <button
            type="button"
            onClick={onImportProfile}
            className="rounded border border-[#CBD5E1] bg-white px-2 py-0.5 text-[11px] text-[#334155] hover:border-[#1E293B]"
          >
            导入规范
          </button>
        </div>
        <select
          aria-label="规范预设"
          value={ir.profileId}
          onChange={(e) => onChangeProfile(e.target.value)}
          className="w-full rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2.5 py-1.5 text-xs text-[#1E293B]"
        >
          {profiles.map((p) => (
            <option key={p.profileId} value={p.profileId}>
              {p.displayName}
            </option>
          ))}
        </select>
        <label className="flex items-center gap-2 text-[#334155]">
          <input
            type="checkbox"
            checked={nativeNumbering}
            onChange={(e) => onToggleNativeNumbering(e.target.checked)}
          />
          <span>导出使用 Word 自动编号</span>
        </label>
        <div className="space-y-1.5 rounded border border-[#CBD5E1] bg-[#FAF9F6] p-2">
          <div className="flex items-center justify-between">
            <span className="font-medium text-[#1E293B]">本机字库与办公组件</span>
            <div className="flex gap-1">
              <button
                type="button"
                onClick={onInspectEnv}
                className="rounded border border-[#CBD5E1] bg-white px-1.5 py-0.5 text-[11px] hover:border-[#1E293B]"
              >
                复检
              </button>
              <button
                type="button"
                onClick={onInstallUserFonts}
                className="rounded bg-[#1E293B] px-1.5 py-0.5 text-[11px] text-white hover:bg-[#334155]"
              >
                安装字体目录
              </button>
            </div>
          </div>
          <div className="flex items-center justify-between gap-2 pt-0.5">
            <span className="text-[#334155]">分页/转图引擎</span>
            <select
              aria-label="办公套件优先级"
              value={comEnginePriority}
              onChange={(e) =>
                onChangeComEngine(e.target.value as 'wps_first' | 'office_first')
              }
              className="rounded border border-[#CBD5E1] bg-white px-1.5 py-0.5 text-[11px]"
            >
              <option value="wps_first">WPS 优先</option>
              <option value="office_first">MS Office 优先</option>
            </select>
          </div>
          {envInfo && (
            <div data-testid="env-font-summary" className="space-y-0.5 pt-1 text-[11px]">
              <div
                className={
                  envInfo.allRequiredFontsInstalled ? 'text-[#1E293B]' : 'font-medium text-[#B91C1C]'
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
          )}
        </div>
      </section>

      <section className="space-y-2 border-b border-[#CBD5E1] pb-3">
        <label className="flex items-center justify-between font-semibold text-[#1E293B]">
          <span>红头版头</span>
          <input
            type="checkbox"
            aria-label="启用红头版头"
            checked={header.enabled}
            onChange={(e) => onUpdateHeader({ ...header, enabled: e.target.checked })}
          />
        </label>

        {header.enabled && (
          <div className="space-y-2 pt-1">
            {templates.length > 0 && (
              <div className="flex flex-wrap gap-1.5">
                {templates.map((tpl) => (
                  <button
                    key={tpl.id}
                    type="button"
                    onClick={() =>
                      onUpdateHeader({
                        ...header,
                        enabled: true,
                        templateId: tpl.id,
                        issuingOrgBanner: tpl.issuingOrgBanner,
                        docNumber: tpl.docNumber,
                        signatory: tpl.signatory,
                      })
                    }
                    className="rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-0.5 text-[11px] text-[#1E293B] hover:border-[#B91C1C]"
                  >
                    复用：{tpl.name}
                  </button>
                ))}
              </div>
            )}
            <input
              aria-label="发文机关标志"
              value={header.issuingOrgBanner ?? ''}
              onChange={(e) =>
                onUpdateHeader({ ...header, issuingOrgBanner: e.target.value })
              }
              placeholder="发文机关标志（如 ××集团有限责任公司文件）"
              className="w-full rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-1"
            />
            <input
              aria-label="发文字号"
              value={header.docNumber ?? ''}
              onChange={(e) => onUpdateHeader({ ...header, docNumber: e.target.value })}
              placeholder="发文字号（如 ××发〔2026〕12号）"
              className="w-full rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-1"
            />
            <div className="grid grid-cols-2 gap-1.5">
              <input
                aria-label="份号"
                value={header.copyNumber ?? ''}
                onChange={(e) => onUpdateHeader({ ...header, copyNumber: e.target.value })}
                placeholder="份号（可选）"
                className="rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-1"
              />
              <input
                aria-label="密级"
                value={header.securityLevel ?? ''}
                onChange={(e) =>
                  onUpdateHeader({ ...header, securityLevel: e.target.value })
                }
                placeholder="密级（可选）"
                className="rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-1"
              />
            </div>
            <div className="grid grid-cols-2 gap-1.5">
              <input
                aria-label="紧急程度"
                value={header.urgency ?? ''}
                onChange={(e) => onUpdateHeader({ ...header, urgency: e.target.value })}
                placeholder="紧急程度（可选）"
                className="rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-1"
              />
              <input
                aria-label="签发人"
                value={header.signatory ?? ''}
                onChange={(e) => onUpdateHeader({ ...header, signatory: e.target.value })}
                placeholder="签发人（上行文）"
                className="rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-1"
              />
            </div>
            <div className="flex gap-1.5">
              <input
                aria-label="模板名称"
                value={templateName}
                onChange={(e) => setTemplateName(e.target.value)}
                placeholder="保存为常用红头模板…"
                className="min-w-0 flex-1 rounded border border-[#CBD5E1] bg-white px-2 py-1"
              />
              <button
                type="button"
                onClick={handleSaveTemplate}
                className="rounded bg-[#1E293B] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[#334155]"
              >
                存模板
              </button>
            </div>
          </div>
        )}
      </section>

      <section className="space-y-2">
        <label className="flex items-center justify-between font-semibold text-[#1E293B]">
          <span>可移动版记</span>
          <input
            type="checkbox"
            aria-label="启用版记"
            checked={Boolean(footerBlock?.enabled)}
            onChange={(e) => onToggleFooterStamp(e.target.checked)}
          />
        </label>

        {footerBlock?.enabled && (
          <div className="space-y-2 pt-1">
            <input
              aria-label="抄送机关"
              value={footerBlock.ccOrg ?? ''}
              onChange={(e) => onUpdateFooterStamp({ ccOrg: e.target.value })}
              placeholder="抄送机关（可选）"
              className="w-full rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-1"
            />
            <input
              aria-label="印发机关"
              value={footerBlock.printingOrg ?? ''}
              onChange={(e) => onUpdateFooterStamp({ printingOrg: e.target.value })}
              placeholder="印发机关（如 综合管理部）"
              className="w-full rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-1"
            />
            <input
              aria-label="印发日期"
              value={footerBlock.printingDate ?? ''}
              onChange={(e) => onUpdateFooterStamp({ printingDate: e.target.value })}
              placeholder="印发日期（如 2026年12月24日）"
              className="w-full rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-1"
            />
            <label className="flex items-center gap-2 text-[#334155]">
              <input
                type="checkbox"
                checked={footerBlock.insertSectionBreakAfter}
                onChange={(e) =>
                  onUpdateFooterStamp({ insertSectionBreakAfter: e.target.checked })
                }
              />
              <span>位于文中时自动后接下一页分节</span>
            </label>
            <div className="grid grid-cols-2 gap-1.5 pt-1">
              <button
                type="button"
                onClick={() => onMoveFooterStamp('up')}
                className="rounded border border-[#CBD5E1] bg-white py-1 text-[11px] hover:bg-[#FAF9F6]"
              >
                上移版记
              </button>
              <button
                type="button"
                onClick={() => onMoveFooterStamp('down')}
                className="rounded border border-[#CBD5E1] bg-white py-1 text-[11px] hover:bg-[#FAF9F6]"
              >
                下移版记
              </button>
              <button
                type="button"
                disabled={!activeBlockId}
                onClick={() => onMoveFooterStamp('after_active')}
                className="rounded border border-[#CBD5E1] bg-white py-1 text-[11px] hover:bg-[#FAF9F6] disabled:opacity-40"
              >
                移至选中段后
              </button>
              <button
                type="button"
                onClick={() => onMoveFooterStamp('end')}
                className="rounded border border-[#CBD5E1] bg-white py-1 text-[11px] hover:bg-[#FAF9F6]"
              >
                移至文末
              </button>
            </div>
          </div>
        )}
      </section>
    </div>
  );
}
