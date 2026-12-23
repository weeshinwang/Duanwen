import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../renderer/App';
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

describe('Renderer Preload IPC Bridge 交互接缝', () => {
  let mockApi: DuanwenApi;

  beforeEach(() => {
    mockApi = {
      ingestText: vi.fn().mockResolvedValue({ ir: createFixtureIr() }),
      ingestTxtFile: vi.fn().mockResolvedValue({ ir: createFixtureIr() }),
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

    await user.type(
      screen.getByLabelText('待排版文稿'),
      '关于开展年度质量检查的通知\n一、检查范围\n各车间应按期完成自查并形成台账。',
    );
    await user.click(screen.getByRole('button', { name: '开始智能排版' }));

    await waitFor(() => {
      expect(screen.getByTestId('block-main_title')).toHaveTextContent('关于开展年度质量检查的通知');
    });
    expect(screen.getByTestId('block-h1')).toHaveTextContent('一、检查范围');
    expect(screen.getByTestId('block-body')).toHaveTextContent('各车间应按期完成自查并形成台账。');

    await user.click(screen.getByRole('button', { name: '导出 Word 文档' }));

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

    await user.click(screen.getByRole('button', { name: '选择文本文件' }));
    await waitFor(() => {
      expect(screen.getByTestId('block-main_title')).toBeInTheDocument();
    });

    await user.click(screen.getByRole('button', { name: '导出 Word 文档' }));
    await waitFor(() => {
      expect(screen.getByTestId('status-bar')).toHaveTextContent('可见字符流不一致');
    });
  });
});
