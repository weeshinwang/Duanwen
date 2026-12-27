import React, { useState } from 'react';
import type {
  FooterStampBlock,
  HeaderBlock,
  HeaderTemplate,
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
  hasDocument: boolean;
  profileId: string;
  profiles: ProfileSummary[];
  headerBlock: HeaderBlock;
  footerBlock: FooterStampBlock | undefined;
  activeBlockId: string | null;
  onChangeProfile: (profileId: string) => void;
  onUpdateHeader: (header: HeaderBlock) => void;
  onToggleFooterStamp: (enabled: boolean) => void;
  onUpdateFooterStamp: (patch: Partial<FooterStampBlock>) => void;
  onMoveFooterStamp: (direction: 'up' | 'down' | 'after_active' | 'end') => void;
}

export function LayoutPanel({
  hasDocument,
  profileId,
  profiles,
  headerBlock,
  footerBlock,
  activeBlockId,
  onChangeProfile,
  onUpdateHeader,
  onToggleFooterStamp,
  onUpdateFooterStamp,
  onMoveFooterStamp,
}: LayoutPanelProps) {
  const [templates, setTemplates] = useState<HeaderTemplate[]>(() => loadSavedTemplates());
  const [templateName, setTemplateName] = useState('');

  const header: HeaderBlock = headerBlock ?? { enabled: false };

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
          {!hasDocument && (
            <span className="text-[11px] text-[#64748B]">新建文档时自动应用</span>
          )}
        </div>
        <select
          aria-label="规范预设"
          value={profileId}
          onChange={(e) => onChangeProfile(e.target.value)}
          className="w-full rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2.5 py-1.5 text-xs text-[#1E293B]"
        >
          {profiles.map((p) => (
            <option key={p.profileId} value={p.profileId}>
              {p.displayName}
            </option>
          ))}
        </select>
        <p className="text-[11px] leading-5 text-[#64748B]">
          如需导入自定义规范或查装国标字体，请点击右上角「设置」。
        </p>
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
            <div className="flex gap-1.5 pt-1">
              <input
                aria-label="红头模板名称"
                value={templateName}
                onChange={(e) => setTemplateName(e.target.value)}
                placeholder="模板名称（如 集团红头）"
                className="min-w-0 flex-1 rounded border border-[#CBD5E1] bg-white px-2 py-1"
              />
              <button
                type="button"
                onClick={handleSaveTemplate}
                className="shrink-0 rounded bg-[#1E293B] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[#334155]"
              >
                存为模板
              </button>
            </div>
          </div>
        )}
      </section>

      <section className="space-y-2">
        <label className="flex items-center justify-between font-semibold text-[#1E293B]">
          <span>版记（可自由移动位置）</span>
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
              <span>位于文中时自动插入下一页分节符</span>
            </label>
            {hasDocument && (
              <div className="grid grid-cols-2 gap-1.5 pt-1">
                <button
                  type="button"
                  onClick={() => onMoveFooterStamp('up')}
                  className="rounded border border-[#CBD5E1] bg-white py-1 text-[11px] hover:border-[#1E293B]"
                >
                  上移一段
                </button>
                <button
                  type="button"
                  onClick={() => onMoveFooterStamp('down')}
                  className="rounded border border-[#CBD5E1] bg-white py-1 text-[11px] hover:border-[#1E293B]"
                >
                  下移一段
                </button>
                <button
                  type="button"
                  disabled={!activeBlockId}
                  onClick={() => onMoveFooterStamp('after_active')}
                  className="rounded border border-[#CBD5E1] bg-white py-1 text-[11px] hover:border-[#1E293B] disabled:opacity-40"
                >
                  移至选中段后
                </button>
                <button
                  type="button"
                  onClick={() => onMoveFooterStamp('end')}
                  className="rounded border border-[#CBD5E1] bg-white py-1 text-[11px] hover:border-[#1E293B]"
                >
                  移至文末
                </button>
              </div>
            )}
          </div>
        )}
      </section>
    </div>
  );
}
