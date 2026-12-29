import '@testing-library/jest-dom/vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import React from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from '../renderer/App';
import type { DuanwenApi, OfficialDocumentIR } from '../renderer/types';

function createRichFixtureIr(): OfficialDocumentIR {
  return {
    schemaVersion: '1.2.0',
    docId: 'doc_cat_marquee_001',
    profileId: 'gbt-9704-2012',
    sourceFingerprint: {
      visibleCharSha256: 'hash_cm_1',
      visibleCharCount: 80,
    },
    userExplicitEditsCount: 0,
    bodyBlocks: [
      {
        id: 'blk_1',
        kind: 'text',
        role: 'main_title',
        content: '关于规范公文格式的通知',
        confidence: 0.99,
        userConfirmed: true,
      },
      {
        id: 'blk_2',
        kind: 'text',
        role: 'h1',
        content: '一、标点规范要求。',
        confidence: 0.95,
        userConfirmed: false,
      },
      {
        id: 'blk_3',
        kind: 'text',
        role: 'body',
        content: '(一)严格执行中办发[2026]8号要求。',
        confidence: 0.9,
        userConfirmed: false,
      },
      {
        id: 'blk_4',
        kind: 'text',
        role: 'h2',
        content: '（三）附则与落实',
        confidence: 0.9,
        userConfirmed: false,
      },
    ],
    reviewFixes: [
      {
        fixId: 'fix_p1',
        blockId: 'blk_2',
        ruleType: 'strip_heading_trailing_punct',
        beforeText: '一、标点规范要求。',
        afterText: '一、标点规范要求',
        status: 'pending',
      },
      {
        fixId: 'fix_p2',
        blockId: 'blk_3',
        ruleType: 'doc_year_brackets',
        beforeText: '(一)严格执行中办发[2026]8号要求。',
        afterText: '(一)严格执行中办发〔2026〕8号要求。',
        status: 'pending',
      },
      {
        fixId: 'fix_n1',
        blockId: 'blk_4',
        ruleType: 'renumber_sequence',
        beforeText: '（三）附则与落实',
        afterText: '（二）附则与落实',
        status: 'pending',
      },
    ],
  };
}

describe('分类建议一键采纳、鼠标画框勾选执行区域与默认隐私模式', () => {
  afterEach(() => {
    cleanup();
    delete window.duanwenApi;
    vi.restoreAllMocks();
  });

  it('默认开启隐私模式，并支持按分类一键采纳建议与单步撤销', async () => {
    const initialIr = createRichFixtureIr();

    const mockApi: DuanwenApi = {
      ingestText: vi.fn().mockResolvedValue({ ir: initialIr }),
      ingestFile: vi.fn().mockResolvedValue({ ir: initialIr }),
      ingestTxtFile: vi.fn().mockResolvedValue({ ir: initialIr }),
      pickSourceFile: vi.fn().mockResolvedValue(null),
      pickTxtFile: vi.fn().mockResolvedValue(null),
      exportDocx: vi.fn().mockResolvedValue(null),
      applyReviewFixesBatch: vi.fn().mockImplementation(async (ir: OfficialDocumentIR, fixIds: string[]) => {
        const idSet = new Set(fixIds);
        const nextBlocks = ir.bodyBlocks.map((b) => {
          if (b.kind !== 'text') return b;
          const matching = (ir.reviewFixes ?? []).filter(
            (f) => idSet.has(f.fixId) && f.blockId === b.id,
          );
          if (matching.length === 0) return b;
          return { ...b, content: matching[matching.length - 1].afterText, userConfirmed: true };
        });
        const nextFixes = (ir.reviewFixes ?? []).map((f) =>
          idSet.has(f.fixId) ? { ...f, status: 'accepted' as const } : f,
        );
        return {
          ir: {
            ...ir,
            bodyBlocks: nextBlocks,
            reviewFixes: nextFixes,
            userExplicitEditsCount: ir.userExplicitEditsCount + fixIds.length,
          },
          appliedCount: fixIds.length,
        };
      }),
    };
    window.duanwenApi = mockApi;

    const user = userEvent.setup();
    render(<App />);

    // 1. 默认开启无痕隐私模式
    expect(screen.getByTestId('incognito-indicator')).toHaveTextContent('无痕');

    // 2. 导入文档并打开「建议」栏
    await user.click(screen.getByTestId('start-mode-paste'));
    await user.type(screen.getByLabelText('待排版文稿'), '示例文稿');
    await user.click(screen.getByTestId('start-formatting-btn'));
    await waitFor(() => {
      expect(screen.getByTestId('suggestions-badge')).toHaveTextContent('3');
    });

    await user.click(screen.getByRole('tab', { name: /建议/ }));

    // 验证建议已按分类分组（标点与符号规范 2 项、序号与大纲校验 1 项）
    const punctCat = screen.getByTestId('suggestion-category-punctuation');
    expect(punctCat).toHaveTextContent('标点与符号规范');
    expect(punctCat).toHaveTextContent('(2)');
    const numCat = screen.getByTestId('suggestion-category-numbering');
    expect(numCat).toHaveTextContent('序号与大纲校验');
    expect(numCat).toHaveTextContent('(1)');

    // 3. 点击「标点与符号规范」的「采纳本类」
    await user.click(screen.getByTestId('accept-category-punctuation'));
    await waitFor(() => {
      expect(mockApi.applyReviewFixesBatch).toHaveBeenCalledWith(
        expect.objectContaining({ docId: 'doc_cat_marquee_001' }),
        ['fix_p1', 'fix_p2'],
        'accept',
      );
    });

    // 标点分类已清空，剩余仅序号分类 1 项
    expect(screen.getByTestId('category-cleared-punctuation')).toHaveTextContent('已清空');
    expect(screen.getByTestId('suggestions-badge')).toHaveTextContent('1');
    expect(screen.getByTestId('block-h1')).toHaveTextContent('一、标点规范要求');

    // 单步撤销可回滚整类批量采纳
    await user.click(screen.getByRole('button', { name: '撤销' }));
    expect(screen.getByTestId('suggestions-badge')).toHaveTextContent('3');
    expect(screen.getByTestId('block-h1')).toHaveTextContent('一、标点规范要求。');
  });

  it('支持在纸面用鼠标画框勾选执行区域，批量设定角色并采纳选区建议', async () => {
    const initialIr = createRichFixtureIr();

    const mockApi: DuanwenApi = {
      ingestText: vi.fn().mockResolvedValue({ ir: initialIr }),
      ingestFile: vi.fn().mockResolvedValue({ ir: initialIr }),
      ingestTxtFile: vi.fn().mockResolvedValue({ ir: initialIr }),
      pickSourceFile: vi.fn().mockResolvedValue(null),
      pickTxtFile: vi.fn().mockResolvedValue(null),
      exportDocx: vi.fn().mockResolvedValue(null),
      applyReviewFixesBatch: vi.fn().mockImplementation(async (ir: OfficialDocumentIR, fixIds: string[]) => {
        const idSet = new Set(fixIds);
        return {
          ir: {
            ...ir,
            reviewFixes: (ir.reviewFixes ?? []).map((f) =>
              idSet.has(f.fixId) ? { ...f, status: 'accepted' as const } : f,
            ),
            userExplicitEditsCount: ir.userExplicitEditsCount + fixIds.length,
          },
          appliedCount: fixIds.length,
        };
      }),
    };
    window.duanwenApi = mockApi;

    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByTestId('start-mode-paste'));
    await user.type(screen.getByLabelText('待排版文稿'), '示例文稿');
    await user.click(screen.getByTestId('start-formatting-btn'));
    await waitFor(() => {
      expect(screen.getByTestId('block-main_title')).toBeInTheDocument();
    });

    // 为 4 个段落设置模拟几何坐标，方便框选 blk_2 与 blk_3
    const rects: Record<string, DOMRect> = {
      blk_1: { left: 200, right: 700, top: 100, bottom: 140, width: 500, height: 40, x: 200, y: 100, toJSON: () => ({}) },
      blk_2: { left: 200, right: 700, top: 160, bottom: 200, width: 500, height: 40, x: 200, y: 160, toJSON: () => ({}) },
      blk_3: { left: 200, right: 700, top: 220, bottom: 260, width: 500, height: 40, x: 200, y: 220, toJSON: () => ({}) },
      blk_4: { left: 200, right: 700, top: 320, bottom: 360, width: 500, height: 40, x: 200, y: 320, toJSON: () => ({}) },
    };
    document.querySelectorAll<HTMLElement>('[data-selectable-block="true"]').forEach((el) => {
      const id = el.dataset.blockId!;
      vi.spyOn(el, 'getBoundingClientRect').mockReturnValue(rects[id]);
    });

    const canvas = screen.getByTestId('paper-scroll-container');
    // 在纸面从 (180, 150) 拖拽画框到 (720, 270)，框住 blk_2 和 blk_3
    fireEvent.mouseDown(canvas, { button: 0, clientX: 180, clientY: 150 });
    fireEvent.mouseMove(window, { clientX: 720, clientY: 270 });

    // 拖拽过程中显示画框矩形并实时勾选 2 段
    expect(screen.getByTestId('marquee-box')).toBeInTheDocument();
    expect(screen.getByTestId('batch-action-bar')).toBeInTheDocument();
    expect(screen.getByTestId('batch-selected-count')).toHaveTextContent('已勾选 2 段');

    fireEvent.mouseUp(window);
    expect(screen.queryByTestId('marquee-box')).not.toBeInTheDocument();

    // 选区内恰有 2 条待处理建议（fix_p1 和 fix_p2），支持直接采纳选区建议
    expect(screen.getByTestId('accept-selected-fixes-btn')).toHaveTextContent('采纳选区建议 (2)');
    await user.click(screen.getByTestId('accept-selected-fixes-btn'));
    await waitFor(() => {
      expect(mockApi.applyReviewFixesBatch).toHaveBeenCalledWith(
        expect.anything(),
        ['fix_p1', 'fix_p2'],
        'accept',
      );
    });

    // 批量将框选的 2 段统一设为「二级标题」，并支持单步撤销
    await user.click(screen.getByTestId('batch-role-h2'));
    expect(screen.getAllByTestId('block-h2')).toHaveLength(3); // 原 blk_4 + 框选的 blk_2 & blk_3

    await user.click(screen.getByRole('button', { name: '撤销' }));
    expect(screen.getAllByTestId('block-h2')).toHaveLength(1);
  });
});
