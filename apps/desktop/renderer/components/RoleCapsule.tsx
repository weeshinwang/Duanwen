import React, { useEffect, useRef, useState } from 'react';
import { ROLE_GROUPS, ROLE_LABELS } from '../roles';
import type { BlockRole } from '../types';

interface RoleCapsuleProps {
  blockId: string;
  role: BlockRole;
  isActive: boolean;
  onSelectRole: (role: BlockRole) => void;
}

export function RoleCapsule({ blockId, role, isActive, onSelectRole }: RoleCapsuleProps) {
  const [open, setOpen] = useState(false);
  const [placement, setPlacement] = useState<'bottom' | 'top'>('bottom');
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);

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

  function handleToggle() {
    if (!open && triggerRef.current) {
      const rect = triggerRef.current.getBoundingClientRect();
      const spaceBelow = window.innerHeight - rect.bottom;
      setPlacement(spaceBelow < 280 ? 'top' : 'bottom');
    }
    setOpen((prev) => !prev);
  }

  return (
    <div
      ref={containerRef}
      className="absolute -left-24 top-0.5 flex w-20 justify-end"
      onClick={(e) => e.stopPropagation()}
    >
      <button
        ref={triggerRef}
        type="button"
        data-testid={`role-capsule-${blockId}`}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={handleToggle}
        className={`w-[74px] truncate rounded-full border px-2 py-0.5 text-center text-[11px] font-medium transition-colors ${
          isActive || open
            ? 'border-[#B91C1C] bg-[#B91C1C]/10 text-[#B91C1C]'
            : 'border-[#CBD5E1] bg-white text-[#334155] hover:border-[#1E293B]'
        }`}
      >
        {ROLE_LABELS[role] ?? '正文'}
      </button>

      {open && (
        <div
          role="listbox"
          data-testid={`role-menu-${blockId}`}
          data-placement={placement}
          className={`absolute left-0 z-30 max-h-72 w-44 overflow-y-auto rounded border border-[#CBD5E1] bg-white py-1.5 text-xs ${
            placement === 'top' ? 'bottom-full mb-1' : 'top-full mt-1'
          }`}
        >
          {ROLE_GROUPS.map((group, gIdx) => (
            <div key={group.id} className={gIdx > 0 ? 'mt-1 border-t border-[#CBD5E1] pt-1' : ''}>
              <div className="px-2.5 py-1 text-[10px] font-semibold text-[#64748B]">
                {group.title}
              </div>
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
                  className={`flex w-full items-center justify-between px-2.5 py-1 text-left ${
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
          ))}
        </div>
      )}
    </div>
  );
}
