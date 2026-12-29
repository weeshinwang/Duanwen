import type { BlockRole } from './types';

export const REGULATION_PROFILE_ID = 'regulation-writing-spec';

export interface RoleOption {
  role: BlockRole;
  label: string;
  shortcut?: string;
}

export interface RoleGroup {
  id: string;
  title: string;
  options: RoleOption[];
}

export const ROLE_GROUPS: RoleGroup[] = [
  {
    id: 'frequent',
    title: '常用正文与层级',
    options: [
      { role: 'body', label: '正文', shortcut: '0' },
      { role: 'h1', label: '一级标题', shortcut: '1' },
      { role: 'h2', label: '二级标题', shortcut: '2' },
      { role: 'h3', label: '三级标题', shortcut: '3' },
      { role: 'h4', label: '四级标题', shortcut: '4' },
      { role: 'numbered_point', label: '条款要点' },
      { role: 'dash_point', label: '条目要点' },
      { role: 'attachment_list', label: '附件说明' },
      { role: 'figure_caption', label: '图题' },
      { role: 'table_caption', label: '表题' },
    ],
  },
  {
    id: 'header_footer',
    title: '文头与文尾',
    options: [
      { role: 'main_title', label: '主标题', shortcut: 'T' },
      { role: 'doc_type', label: '文种' },
      { role: 'subtitle', label: '副标题' },
      { role: 'author_org', label: '署名单位' },
      { role: 'doc_date_header', label: '文首日期' },
      { role: 'addressee', label: '主送机关' },
      { role: 'signature_org', label: '落款单位' },
      { role: 'signature_date', label: '成文日期' },
      { role: 'postscript', label: '附注' },
    ],
  },
];

export const REGULATION_ROLE_GROUPS: RoleGroup[] = [
  {
    id: 'frequent',
    title: '制度层级与条文',
    options: [
      { role: 'body', label: '款/正文', shortcut: '0' },
      { role: 'h1', label: '章标题', shortcut: '1' },
      { role: 'h2', label: '节标题', shortcut: '2' },
      { role: 'numbered_point', label: '条文' },
      { role: 'h3', label: '项（一）', shortcut: '3' },
      { role: 'h4', label: '目 1.', shortcut: '4' },
      { role: 'dash_point', label: '条目要点' },
      { role: 'attachment_list', label: '附件说明' },
      { role: 'figure_caption', label: '图题' },
      { role: 'table_caption', label: '表题' },
    ],
  },
  {
    id: 'header_footer',
    title: '标题、目录与文尾',
    options: [
      { role: 'main_title', label: '制度名称', shortcut: 'T' },
      { role: 'subtitle', label: '题注' },
      { role: 'doc_type', label: '目录标题' },
      { role: 'author_org', label: '发布机关' },
      { role: 'doc_date_header', label: '发布日期' },
      { role: 'addressee', label: '顶格项' },
      { role: 'signature_org', label: '署名单位' },
      { role: 'signature_date', label: '成文日期' },
      { role: 'postscript', label: '附注' },
    ],
  },
];

export const ROLE_LABELS: Record<BlockRole, string> = ROLE_GROUPS.flatMap(
  (g) => g.options,
).reduce(
  (acc, opt) => {
    acc[opt.role] = opt.label;
    return acc;
  },
  {} as Record<BlockRole, string>,
);

export const REGULATION_ROLE_LABELS: Record<BlockRole, string> = REGULATION_ROLE_GROUPS.flatMap(
  (g) => g.options,
).reduce(
  (acc, opt) => {
    acc[opt.role] = opt.label;
    return acc;
  },
  {} as Record<BlockRole, string>,
);

export function isRegulationStructure(profileId?: string, structureMode?: string): boolean {
  if (structureMode === 'regulation') return true;
  if (structureMode === 'official') return false;
  return profileId === REGULATION_PROFILE_ID;
}

export function getRoleGroupsForProfile(
  profileId?: string,
  structureMode?: string,
): RoleGroup[] {
  return isRegulationStructure(profileId, structureMode) ? REGULATION_ROLE_GROUPS : ROLE_GROUPS;
}

export function getRoleLabelForProfile(
  role: BlockRole,
  profileId?: string,
  structureMode?: string,
): string {
  const map = isRegulationStructure(profileId, structureMode)
    ? REGULATION_ROLE_LABELS
    : ROLE_LABELS;
  return map[role] ?? '正文';
}

export function isRegulationTocHeading(content: string): boolean {
  return content.replace(/[\s\u3000]+/g, '') === '目录';
}

export function isRegulationSectionLine(content: string): boolean {
  return /^第[零〇一二三四五六七八九十百]+节/.test(content.trimStart());
}

/** 切分制度条号“第X条”前缀用于黑体渲染，不改动任何字符 */
export function splitRegulationArticlePrefix(content: string): [string, string] | null {
  const m = /^(第[零〇一二三四五六七八九十百]+条)(.*)$/s.exec(content);
  if (!m) return null;
  if (/^(?:至第|、第|和第|或第|规定)/.test(m[2])) {
    return null;
  }
  return [m[1], m[2]];
}

export function visualCharWidth(text: string): number {
  let width = 0;
  for (const ch of Array.from(text)) {
    width += ch.charCodeAt(0) <= 0x7f ? 0.5 : 1.0;
  }
  return width;
}

/** GB/T 9704-2012 §7.3.5.1：成文日期右空四字，落款单位以成文日期为准居中编排（保底右空二字） */
export function computeSignatureRightEm(
  role: BlockRole,
  content: string,
  prevBlock?: { role: BlockRole; content: string },
  nextBlock?: { role: BlockRole; content: string },
): number | undefined {
  if (role === 'signature_org') {
    if (nextBlock?.role === 'signature_date') {
      const orgW = visualCharWidth(content);
      const dateW = visualCharWidth(nextBlock.content);
      return Math.max(2, 4 + (dateW - orgW) / 2);
    }
    return 4;
  }
  if (role === 'signature_date') {
    if (prevBlock?.role === 'signature_org') {
      const orgW = visualCharWidth(prevBlock.content);
      const dateW = visualCharWidth(content);
      const rawOrgRight = 4 + (dateW - orgW) / 2;
      if (rawOrgRight < 2) {
        return Math.max(2, 2 + (orgW - dateW) / 2);
      }
      return 4;
    }
    return 4;
  }
  return undefined;
}

export function paperClassForRole(
  role: BlockRole,
  nextRole?: BlockRole,
  prevRole?: BlockRole,
  profileId?: string,
  isTocEntry = false,
  content = '',
  structureMode?: string,
): string {
  const isReg = isRegulationStructure(profileId, structureMode);
  const isHeaderZone = (r?: BlockRole) =>
    r === 'main_title' || r === 'subtitle' || r === 'author_org' || r === 'doc_date_header';
  const headerTailGap =
    isHeaderZone(role) && nextRole !== undefined && !isHeaderZone(nextRole) ? ' mb-7' : '';
  const signatureTopGap =
    (role === 'signature_org' || role === 'signature_date') &&
    prevRole !== 'signature_org' &&
    prevRole !== 'signature_date'
      ? ' mt-7'
      : '';

  if (isReg) {
    if (isTocEntry && role === 'body') {
      return isRegulationSectionLine(content)
        ? 'paper-body text-left'
        : 'paper-body text-left !indent-0';
    }
    switch (role) {
      case 'doc_type':
        return 'paper-h1 text-center !indent-0 mb-7';
      case 'main_title':
        return `paper-main-title${headerTailGap}`;
      case 'subtitle':
      case 'author_org':
      case 'doc_date_header':
        return `paper-h2 text-center !indent-0 !font-normal${headerTailGap}`;
      case 'h1':
        return 'paper-h1 text-center !indent-0 mt-7';
      case 'h2':
        return 'paper-h2 text-center !indent-0 !font-normal my-3.5';
      case 'h3':
        return 'paper-h2 !font-normal text-justify';
      case 'h4':
        return 'paper-body';
      case 'attachment_list':
        return prevRole !== 'attachment_list' ? 'paper-body mt-7' : 'paper-body';
      case 'addressee':
        return 'paper-body !indent-0';
      case 'figure_caption':
        return 'paper-h2 text-center !indent-0 !font-normal text-sm';
      case 'table_caption':
        return 'paper-h1 text-center !indent-0 text-sm';
      case 'signature_org':
      case 'signature_date':
        return `paper-body text-right !indent-0${signatureTopGap}`;
      default:
        return 'paper-body';
    }
  }

  switch (role) {
    case 'doc_type':
      return 'paper-h2 text-left !indent-0 !font-normal mb-7';
    case 'main_title':
      return `paper-main-title${headerTailGap}`;
    case 'subtitle':
    case 'author_org':
    case 'doc_date_header':
      return `paper-h2 text-center !indent-0 !font-normal${headerTailGap}`;
    case 'h1':
      return 'paper-h1';
    case 'h2':
      return 'paper-h2';
    case 'h3':
      return 'paper-h3';
    case 'h4':
      return 'paper-h4';
    case 'addressee':
      return 'paper-body !indent-0';
    case 'figure_caption':
      return 'paper-h2 text-center !indent-0 !font-normal text-sm';
    case 'table_caption':
      return 'paper-h1 text-center !indent-0 text-sm';
    case 'signature_org':
    case 'signature_date':
      return `paper-body text-right !indent-0${signatureTopGap}`;
    default:
      return 'paper-body';
  }
}
