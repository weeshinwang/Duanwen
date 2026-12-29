import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App, formatIpcError } from '../renderer/App';
import type { DuanwenApi, OfficialDocumentIR } from '../renderer/types';

function createFixtureIr(): OfficialDocumentIR {
  return {
    schemaVersion: '1.2.0',
    docId: '00000000-0000-4000-8000-000000000001',
    profileId: 'by-xz-41-a-2020',
    sourceFingerprint: {
      visibleCharSha256: 'abc123',
      visibleCharCount: 38,
    },
    userExplicitEditsCount: 0,
    bodyBlocks: [
      {
        id: 'blk_0001',
        kind: 'text',
        role: 'main_title',
        content: '关于开展年度质量检查的通知',
        confidence: 0.94,
        userConfirmed: false,
      },
      {
        id: 'blk_0002',
        kind: 'text',
        role: 'h1',
        content: '一、检查范围',
        confidence: 0.96,
        userConfirmed: false,
      },
      {
        id: 'blk_0003',
        kind: 'text',
        role: 'body',
        content: '各车间应按期完成自查并形成台账。',
        confidence: 0.9,
        userConfirmed: false,
      },
    ],
  };
}

function createRichDocxIr(): OfficialDocumentIR {
  return {
    schemaVersion: '1.2.0',
    docId: '00000000-0000-4000-8000-000000000002',
    profileId: 'by-xz-41-a-2020',
    sourceFingerprint: {
      visibleCharSha256: 'rich123',
      visibleCharCount: 25,
      tableCount: 1,
      formulaCount: 1,
      passthroughNodeCount: 1,
    },
    userExplicitEditsCount: 0,
    bodyBlocks: [
      {
        id: 'blk_0001',
        kind: 'text',
        role: 'body',
        content: '重点指标：能耗 12m2（含 CO2）。',
        spans: [
          { start: 0, end: 5, kind: 'leadBold' },
          { start: 11, end: 12, kind: 'sup' },
          { start: 17, end: 18, kind: 'sub' },
        ],
        confidence: 0.9,
        userConfirmed: false,
        diagnostics: [
          {
            code: 'UNACCEPTED_TRACK_CHANGES',
            severity: 'warning',
            message: '含未接受修订',
          },
        ],
      },
      {
        id: 'blk_0002',
        kind: 'embedded_table',
        fragmentPath: 'fragments/tbl_blk_0002.xml',
        rows: 3,
        cols: 4,
        previewSummary: '车间 | 指标 | 完成率 | 备注',
        normalizeStyle: true,
      },
      {
        id: 'blk_0003',
        kind: 'embedded_image',
        assetPath: 'assets/images/img.png',
        widthPx: 800,
        heightPx: 450,
        fitToTextWidth: true,
      },
      {
        id: 'blk_0004',
        kind: 'embedded_formula',
        fragmentPath: 'fragments/omml_blk_0004.xml',
        previewText: 'E=mc^2',
      },
      {
        id: 'blk_0005',
        kind: 'raw_passthrough',
        ooxmlTag: 'mc:AlternateContent',
        fragmentPath: 'fragments/raw_blk_0005.xml',
        relatedAssets: ['assets/images/tbx.png'],
        summary: '原样保留复杂元素',
      },
    ],
  };
}

describe('Renderer Preload IPC Bridge 交互接缝', () => {
  let mockApi: DuanwenApi;

  beforeEach(() => {
    mockApi = {
      ingestText: vi.fn().mockResolvedValue({ ir: createFixtureIr() }),
      ingestFile: vi.fn().mockResolvedValue({ ir: createFixtureIr(), sessionDir: 'C:\\tmp\\s1' }),
      ingestTxtFile: vi.fn().mockResolvedValue({ ir: createFixtureIr() }),
      pickSourceFile: vi.fn().mockResolvedValue('C:\\docs\\notice.docx'),
      pickTxtFile: vi.fn().mockResolvedValue('C:\\docs\\notice.txt'),
      exportDocx: vi.fn().mockResolvedValue({
        outputPath: 'C:\\docs\\notice.docx',
        integrityReport: {
          visibleCharCount: 38,
          verifiedImages: 0,
          verifiedTables: 0,
          verifiedFormulas: 0,
          verifiedPassthroughNodes: 0,
        },
      }),
    };
    window.duanwenApi = mockApi;
  });

  it('粘贴纯文本后在流式 A4 纸面渲染主标题/标题/正文并完成带校验的 Word 导出', async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByTestId('start-mode-paste'));
    await user.type(
      screen.getByLabelText('待排版文稿'),
      '关于开展年度质量检查的通知\n一、检查范围\n各车间应按期完成自查并形成台账。',
    );
    await user.click(screen.getByTestId('start-formatting-btn'));

    await waitFor(() => {
      expect(screen.getByTestId('block-main_title')).toHaveTextContent('关于开展年度质量检查的通知');
    });
    expect(screen.getByTestId('block-h1')).toHaveTextContent('一、检查范围');
    expect(screen.getByTestId('block-body')).toHaveTextContent('各车间应按期完成自查并形成台账。');

    await user.click(screen.getByRole('button', { name: '导出' }));
    await user.click(screen.getByRole('button', { name: '选择位置并导出' }));

    await waitFor(() => {
      expect(screen.getByTestId('status-bar')).toHaveTextContent('内容零增删校验通过：38 字');
    });
    expect(mockApi.exportDocx).toHaveBeenCalledTimes(1);
  });

  it('阶段 6.5 内容完整性守卫阻断导出时在固定状态栏清晰展示错误', async () => {
    mockApi.exportDocx = vi
      .fn()
      .mockRejectedValue(new Error('可见字符流不一致：源 38 字，导出 37 字'));

    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole('button', { name: '打开' }));
    await waitFor(() => {
      expect(screen.getByTestId('block-main_title')).toBeInTheDocument();
    });

    await user.click(screen.getByRole('button', { name: '导出' }));
    await user.click(screen.getByRole('button', { name: '选择位置并导出' }));
    await waitFor(() => {
      expect(screen.getByTestId('status-bar')).toHaveTextContent('可见字符流不一致');
    });
  });

  it('导入富结构文档后按顺序展示只读非文本摘要卡片、受限行内样式与未接受修订提示', async () => {
    mockApi.ingestFile = vi.fn().mockResolvedValue({
      ir: createRichDocxIr(),
      sessionDir: 'C:\\tmp\\rich-session',
    });

    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole('button', { name: '打开' }));

    await waitFor(() => {
      expect(screen.getByTestId('card-embedded-table')).toHaveTextContent('3 行 × 4 列');
    });
    expect(screen.getByTestId('card-embedded-image')).toHaveTextContent('800 × 450 像素');
    expect(screen.getByTestId('card-embedded-formula')).toHaveTextContent('E=mc^2');
    expect(screen.getByTestId('card-raw-passthrough')).toHaveTextContent('复杂排版元素（原样保留');
    expect(screen.getByTestId('track-changes-warning')).toHaveTextContent('含未接受修订记录');
  });

  it('左控「大纲」与去重「建议」栏独立呈现，角标不重复计数并支持显式采纳建议', async () => {
    const baseIr: OfficialDocumentIR = {
      ...createFixtureIr(),
      bodyBlocks: [
        {
          id: 'blk_0001',
          kind: 'text',
          role: 'main_title',
          content: '关于开展质量检查的通知。',
          confidence: 0.94,
          userConfirmed: false,
          diagnostics: [
            {
              code: 'TRAILING_PUNCTUATION_ON_HEADING',
              severity: 'warning',
              message: '标题末尾不应保留句号或逗号等标点',
            },
          ],
        },
        {
          id: 'blk_0002',
          kind: 'text',
          role: 'h1',
          content: '一、总体要求',
          confidence: 0.96,
          userConfirmed: false,
        },
      ],
      reviewFixes: [
        {
          fixId: 'fix_0001',
          blockId: 'blk_0001',
          ruleType: 'strip_heading_trailing_punct',
          beforeText: '关于开展质量检查的通知。',
          afterText: '关于开展质量检查的通知',
          status: 'pending',
        },
      ],
    };

    const acceptedIr: OfficialDocumentIR = {
      ...baseIr,
      userExplicitEditsCount: 1,
      bodyBlocks: [
        { ...baseIr.bodyBlocks[0], content: '关于开展质量检查的通知', diagnostics: [] } as any,
        baseIr.bodyBlocks[1],
      ],
      reviewFixes: [{ ...baseIr.reviewFixes![0], status: 'accepted' }],
    };

    mockApi.ingestFile = vi.fn().mockResolvedValue({ ir: baseIr });
    mockApi.applyReviewFix = vi.fn().mockResolvedValue({ ir: acceptedIr });

    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole('button', { name: '打开' }));
    await waitFor(() => {
      expect(screen.getByTestId('block-main_title')).toHaveTextContent('关于开展质量检查的通知。');
    });

    // 切换到「大纲」栏验证纯净层级导航
    await user.click(screen.getByRole('tab', { name: '大纲' }));
    expect(screen.getByTestId('outline-item-blk_0001')).toBeInTheDocument();
    expect(screen.getByTestId('outline-item-blk_0002')).toBeInTheDocument();
    await user.click(screen.getByTestId('outline-item-blk_0002'));

    // 切换到统一去重后的「建议」栏：同段落同类问题只计 1 条、不重复展示「结构与规范提醒」
    expect(screen.getByTestId('suggestions-badge')).toHaveTextContent('1');
    await user.click(screen.getByRole('tab', { name: /建议/ }));
    expect(screen.queryByText(/结构与规范提醒/)).not.toBeInTheDocument();
    expect(screen.queryByTestId('diag-item-TRAILING_PUNCTUATION_ON_HEADING')).not.toBeInTheDocument();
    const fixCard = screen.getByTestId('review-fix-fix_0001');
    expect(fixCard).toHaveTextContent('移除标题末尾标点');

    // 验证点击建议卡片任意区域时，右侧纸面滚动容器自动将目标段落平滑对齐到卡片同一水平线
    const scrollContainer = screen.getByTestId('paper-scroll-container');
    const scrollToSpy = vi.fn();
    scrollContainer.scrollTo = scrollToSpy;
    Object.defineProperty(scrollContainer, 'scrollTop', { value: 100, configurable: true });
    vi.spyOn(scrollContainer, 'getBoundingClientRect').mockReturnValue({
      top: 100,
      bottom: 800,
      height: 700,
      left: 320,
      right: 1200,
      width: 880,
      x: 320,
      y: 100,
      toJSON: () => ({}),
    });
    vi.spyOn(fixCard, 'getBoundingClientRect').mockReturnValue({
      top: 260,
      bottom: 380,
      height: 120,
      left: 16,
      right: 300,
      width: 284,
      x: 16,
      y: 260,
      toJSON: () => ({}),
    });
    const targetBlock = screen.getByTestId('block-main_title');
    vi.spyOn(targetBlock, 'getBoundingClientRect').mockReturnValue({
      top: 660,
      bottom: 700,
      height: 40,
      left: 420,
      right: 1000,
      width: 580,
      x: 420,
      y: 660,
      toJSON: () => ({}),
    });

    await user.click(fixCard);
    expect(scrollToSpy).toHaveBeenCalledWith({ top: 500, behavior: 'smooth' });

    await user.click(screen.getByRole('button', { name: '采纳' }));
    await waitFor(() => {
      expect(screen.getByTestId('block-main_title')).toHaveTextContent('关于开展质量检查的通知');
    });
    expect(mockApi.applyReviewFix).toHaveBeenCalledWith(
      expect.objectContaining({ docId: baseIr.docId }),
      'fix_0001',
      'accept',
    );
  });

  it('去除 Electron IPC 远程调用前缀并折叠换行，避免状态栏截断报错', () => {
    const err = new Error(
      "Error invoking remote method 'duanwen:ingest-file': Error: 隔离 COM 执行失败：\n打不开文件",
    );
    expect(formatIpcError(err, '打开文件失败')).toBe('隔离 COM 执行失败： 打不开文件');
    expect(formatIpcError(null, '打开文件失败')).toBe('打开文件失败');
  });
});
