import React, { useEffect, useRef, useState } from 'react';
import { getRoleGroupsForProfile, getRoleLabelForProfile } from '../roles';
import type { BlockRole } from '../types';

interface RoleCapsuleProps {
  blockId: string;
  role: BlockRole;
  profileId?: string;
  structureMode?: string;
  isActive: boolean;
  batchCount?: number;
  onSelectRole: (role: BlockRole) => void;
}

const MENU_ESTIMATED_WIDTH = 284;
const MENU_ESTIMATED_HEIGHT = 310;

export function RoleCapsule({
  blockId,
  role,
  profileId,
  structureMode,
  isActive,
  batchCount = 1,
  onSelectRole,
}: RoleCapsuleProps) {
  const roleGroups = getRoleGroupsForProfile(profileId, structureMode);
  const [open, setOpen] = useState(false);
  const [placement, setPlacement] = useState<'bottom' | 'top'>('bottom');
  const [menuPos, setMenuPos] = useState<{ left: number; top?: number; bottom?: number }>({
    left: 8,
    top: 64,
  });
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const closeTimerRef = useRef<number | null>(null);

  function cancelScheduledClose() {
    if (closeTimerRef.current !== null) {
      window.clearTimeout(closeTimerRef.current);
      closeTimerRef.current = null;
    }
  }

  function scheduleClose() {
    cancelScheduledClose();
    closeTimerRef.current = window.setTimeout(() => {
      setOpen(false);
    }, 140);
  }

  useEffect(() => {
    return () => cancelScheduledClose();
  }, []);

  useEffect(() => {
    if (!open) return;
    function onDocClick(e: MouseEvent) {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    }
    document.addEventListener('mousedown', onDocClick);
    return () => document.removeEventListener('mousedown', onDocClick);
  }, [open]);

  function computeAndOpen() {
    cancelScheduledClose();
    if (triggerRef.current) {
      const rect = triggerRef.current.getBoundingClientRect();
      const spaceBelow = window.innerHeight - rect.bottom;
      const nextPlacement: 'bottom' | 'top' = spaceBelow < MENU_ESTIMATED_HEIGHT ? 'top' : 'bottom';
      setPlacement(nextPlacement);

      // 优先在胶囊左侧空白区全部展开；若左侧空间不足则贴近左侧安全边距
      const idealLeft = rect.left - MENU_ESTIMATED_WIDTH - 6;
      const clampedLeft = Math.max(8, idealLeft);

      if (nextPlacement === 'top') {
        setMenuPos({
          left: clampedLeft,
          bottom: Math.max(12, window.innerHeight - rect.bottom),
        });
      } else {
        setMenuPos({
          left: clampedLeft,
          top: Math.max(60, rect.top - 6),
        });
      }
    }
    setOpen(true);
  }

  function handleTriggerClick() {
    computeAndOpen();
  }

  return (
    <div
      ref={containerRef}
      data-no-marquee="true"
      className="absolute -left-24 top-0.5 flex w-20 justify-end"
      onClick={(e) => e.stopPropagation()}
      onMouseEnter={computeAndOpen}
      onMouseLeave={scheduleClose}
    >
      <button
        ref={triggerRef}
        type="button"
        data-testid={`role-capsule-${blockId}`}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={handleTriggerClick}
        className={`w-[74px] truncate rounded-full border px-2 py-0.5 text-center text-[11px] font-medium transition-colors ${
          batchCount > 1
            ? 'border-[#1E293B] bg-[#1E293B] text-white'
            : isActive || open
              ? 'border-[#B91C1C] bg-[#B91C1C]/10 text-[#B91C1C]'
              : 'border-[#CBD5E1] bg-white text-[#334155] hover:border-[#1E293B]'
        }`}
      >
        {batchCount > 1
          ? `批量(${batchCount})`
          : getRoleLabelForProfile(role, profileId, structureMode)}
      </button>

      {open && (
        <div
          role="listbox"
          data-testid={`role-menu-${blockId}`}
          data-placement={placement}
          onMouseEnter={cancelScheduledClose}
          onMouseLeave={scheduleClose}
          style={{
            left: `${menuPos.left}px`,
            ...(menuPos.top !== undefined ? { top: `${menuPos.top}px` } : {}),
            ...(menuPos.bottom !== undefined ? { bottom: `${menuPos.bottom}px` } : {}),
          }}
          className="fixed z-40 w-[284px] rounded border border-[#CBD5E1] bg-white p-2 text-xs"
        >
          {batchCount > 1 && (
            <div className="mb-1.5 flex items-center justify-between border-b border-[#CBD5E1] px-1.5 pb-1 text-[11px] font-semibold text-[#1E293B]">
              <span>批量设定已选 {batchCount} 段</span>
              <span className="text-[10px] font-normal text-[#64748B]">单步可撤</span>
            </div>
          )}
          <div className="grid grid-cols-2 gap-2">
            {roleGroups.map((group) => (
              <div key={group.id}>
                <div className="mb-1 border-b border-[#CBD5E1] px-1.5 pb-1 text-[10px] font-semibold text-[#64748B]">
                  {group.title}
                </div>
                <div className="space-y-0.5">
                  {group.options.map((opt) => (
                    <button
                      key={opt.role}
                      type="button"
                      role="option"
                      aria-selected={opt.role === role}
                      onClick={() => {
                        onSelectRole(opt.role);
                        setOpen(false);
                      }}
                      className={`flex w-full items-center justify-between rounded px-1.5 py-1 text-left ${
                        opt.role === role
                          ? 'bg-[#B91C1C]/10 font-semibold text-[#B91C1C]'
                          : 'text-[#1E293B] hover:bg-[#FAF9F6]'
                      }`}
                    >
                      <span>{opt.label}</span>
                      {opt.shortcut && (
                        <span className="font-mono text-[10px] text-[#64748B]">{opt.shortcut}</span>
                      )}
                    </button>
                  ))}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
