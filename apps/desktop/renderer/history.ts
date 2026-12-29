import type { BlockRole, BodyBlock, OfficialDocumentIR, TextBlock } from './types';

export interface IrHistoryState {
  past: OfficialDocumentIR[];
  present: OfficialDocumentIR | null;
  future: OfficialDocumentIR[];
}

export const EMPTY_HISTORY: IrHistoryState = {
  past: [],
  present: null,
  future: [],
};

export function resetHistory(ir: OfficialDocumentIR): IrHistoryState {
  return {
    past: [],
    present: ir,
    future: [],
  };
}

export function pushHistory(state: IrHistoryState, next: OfficialDocumentIR): IrHistoryState {
  if (!state.present) {
    return resetHistory(next);
  }
  return {
    past: [...state.past.slice(-49), state.present],
    present: next,
    future: [],
  };
}

export function undoHistory(state: IrHistoryState): IrHistoryState {
  if (state.past.length === 0 || !state.present) {
    return state;
  }
  const previous = state.past[state.past.length - 1];
  return {
    past: state.past.slice(0, -1),
    present: previous,
    future: [state.present, ...state.future],
  };
}

export function redoHistory(state: IrHistoryState): IrHistoryState {
  if (state.future.length === 0 || !state.present) {
    return state;
  }
  const [next, ...rest] = state.future;
  return {
    past: [...state.past, state.present],
    present: next,
    future: rest,
  };
}

export function updateBlockRole(
  ir: OfficialDocumentIR,
  blockId: string,
  role: BlockRole,
): OfficialDocumentIR {
  return updateBlockRolesBatch(ir, [blockId], role);
}

export function updateBlockRolesBatch(
  ir: OfficialDocumentIR,
  blockIds: string[],
  role: BlockRole,
): OfficialDocumentIR {
  const idSet = new Set(blockIds);
  if (idSet.size === 0) {
    return ir;
  }
  const nextBlocks: BodyBlock[] = ir.bodyBlocks.map((b) => {
    if (b.kind === 'text' && idSet.has(b.id)) {
      return { ...b, role, userConfirmed: true };
    }
    return b;
  });
  return { ...ir, bodyBlocks: nextBlocks };
}

export function updateBlockContent(
  ir: OfficialDocumentIR,
  blockId: string,
  nextContent: string,
): OfficialDocumentIR {
  const target = ir.bodyBlocks.find((b): b is TextBlock => b.kind === 'text' && b.id === blockId);
  if (!target || target.content === nextContent) {
    return ir;
  }
  const nextBlocks: BodyBlock[] = ir.bodyBlocks.map((b) => {
    if (b.kind === 'text' && b.id === blockId) {
      return {
        ...b,
        content: nextContent,
        spans: [],
        userConfirmed: true,
      };
    }
    return b;
  });
  return {
    ...ir,
    bodyBlocks: nextBlocks,
    userExplicitEditsCount: ir.userExplicitEditsCount + 1,
  };
}

export function splitTextBlock(ir: OfficialDocumentIR, blockId: string): OfficialDocumentIR {
  const idx = ir.bodyBlocks.findIndex((b) => b.kind === 'text' && b.id === blockId);
  if (idx === -1) {
    return ir;
  }
  const target = ir.bodyBlocks[idx] as TextBlock;
  const chars = Array.from(target.content);
  if (chars.length < 2) {
    return ir;
  }

  // Prefer splitting right after the first Chinese period if followed by text, else midpoint
  const periodIdx = chars.indexOf('。');
  const splitAt =
    periodIdx >= 0 && periodIdx + 1 < chars.length
      ? periodIdx + 1
      : Math.floor(chars.length / 2);

  const firstText = chars.slice(0, splitAt).join('');
  const secondText = chars.slice(splitAt).join('').trimStart();
  if (!secondText) {
    return ir;
  }

  const firstBlock: TextBlock = {
    ...target,
    content: firstText,
    spans: [],
    userConfirmed: true,
  };
  const secondBlock: TextBlock = {
    id: `${target.id}_s${ir.userExplicitEditsCount + 1}`,
    kind: 'text',
    role: 'body',
    content: secondText,
    spans: [],
    confidence: 0.95,
    userConfirmed: true,
    diagnostics: [],
  };

  const nextBlocks = [...ir.bodyBlocks];
  nextBlocks.splice(idx, 1, firstBlock, secondBlock);
  return {
    ...ir,
    bodyBlocks: nextBlocks,
    userExplicitEditsCount: ir.userExplicitEditsCount + 1,
  };
}

export function mergeWithPreviousTextBlock(
  ir: OfficialDocumentIR,
  blockId: string,
): OfficialDocumentIR {
  const idx = ir.bodyBlocks.findIndex((b) => b.kind === 'text' && b.id === blockId);
  if (idx <= 0) {
    return ir;
  }
  const prev = ir.bodyBlocks[idx - 1];
  const curr = ir.bodyBlocks[idx];
  if (prev.kind !== 'text' || curr.kind !== 'text') {
    return ir;
  }

  const merged: TextBlock = {
    ...prev,
    content: `${prev.content}${curr.content}`,
    spans: [],
    userConfirmed: true,
  };
  const nextBlocks = [...ir.bodyBlocks];
  nextBlocks.splice(idx - 1, 2, merged);
  return {
    ...ir,
    bodyBlocks: nextBlocks,
    userExplicitEditsCount: ir.userExplicitEditsCount + 1,
  };
}
