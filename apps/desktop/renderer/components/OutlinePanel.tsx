import React from 'react';
import { isRegulationStructure } from '../roles';
import type { BlockRole, BodyBlock, TextBlock } from '../types';

const OUTLINE_ROLES: Set<BlockRole> = new Set([
  'main_title',
  'subtitle',
  'h1',
  'h2',
  'h3',
  'h4',
]);

// 制度编写规范：目录只列章（h1）、节（h2）及制度名称，条、款、项、目不列入目录
const REGULATION_OUTLINE_ROLES: Set<BlockRole> = new Set(['main_title', 'h1', 'h2']);

function indentClass(role: BlockRole): string {
  switch (role) {
    case 'main_title':
      return 'pl-1 font-semibold text-[#1E293B]';
    case 'subtitle':
      return 'pl-3 text-[#334155]';
    case 'h1':
      return 'pl-2 font-medium text-[#1E293B]';
    case 'h2':
      return 'pl-5 text-[#1E293B]';
    case 'h3':
      return 'pl-8 text-[#334155]';
    case 'h4':
      return 'pl-11 text-[#334155]';
    default:
      return 'pl-2';
  }
}

interface OutlinePanelProps {
  blocks: BodyBlock[];
  activeBlockId: string | null;
  profileId?: string;
  structureMode?: string;
  onJumpToBlock: (blockId: string, anchorClientY?: number) => void;
}

export function OutlinePanel({
  blocks,
  activeBlockId,
  profileId,
  structureMode,
  onJumpToBlock,
}: OutlinePanelProps) {
  const allowedRoles = isRegulationStructure(profileId, structureMode)
    ? REGULATION_OUTLINE_ROLES
    : OUTLINE_ROLES;
  const headings = blocks.filter(
    (b): b is TextBlock => b.kind === 'text' && allowedRoles.has(b.role),
  );

  if (headings.length === 0) {
    return (
      <div className="py-10 text-center text-xs text-[#64748B]">
        导入文档后将在此展示标题层级大纲
      </div>
    );
  }

  return (
    <nav aria-label="文档大纲" className="space-y-1 overflow-y-auto pr-1">
      {headings.map((h) => {
        const isActive = h.id === activeBlockId;
        return (
          <button
            key={h.id}
            type="button"
            data-testid={`outline-item-${h.id}`}
            onClick={(e) =>
              onJumpToBlock(h.id, e.currentTarget.getBoundingClientRect().top)
            }
            className={`block w-full truncate rounded px-2 py-1.5 text-left text-xs transition-colors ${indentClass(h.role)} ${
              isActive ? 'bg-[#B91C1C]/10 text-[#B91C1C]' : 'hover:bg-[#FAF9F6]'
            }`}
          >
            {h.content}
          </button>
        );
      })}
    </nav>
  );
}
