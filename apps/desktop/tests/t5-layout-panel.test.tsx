import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../renderer/App';
import type { DuanwenApi, OfficialDocumentIR } from '../renderer/types';

function createNoticeWithRegulationIr(): OfficialDocumentIR {
  return {
    schemaVersion: '1.2.0',
    docId: '00000000-0000-4000-8000-000000000055',
    profileId: 'by-xz-41-a-2020',
    sourceFingerprint: {
      visibleCharSha256: 'hash55',
      visibleCharCount: 42,
    },
    userExplicitEditsCount: 0,
    headerBlock: { enabled: false },
    bodyBlocks: [
      {
        id: 'blk_0001',
        kind: 'text',
        role: 'main_title',
        content: '关于印发安全细则的通知',
        confidence: 0.95,
        userConfirmed: false,
      },
      {
        id: 'blk_0002',
        kind: 'text',
        role: 'body',
        content: '请各部门认真组织落实。',
        confidence: 0.9,
        userConfirmed: false,
      },
      {
        id: 'blk_0003',
        kind: 'text',
        role: 'main_title',
        content: '安全生产管理细则',
        confidence: 0.94,
        userConfirmed: false,
      },
    ],
    reviewFixes: [],
    exportOptions: {
      packageMode: 'merged_single_doc',
      emitNativeNumbering: false,
      generatePdf: false,
      comEnginePriority: 'wps_first',
    },
  };
}

describe('T5 版式栏：双规范预设切换、红头版头模板与可移动版记', () => {
  let mockApi: DuanwenApi;

  beforeEach(() => {
    window.localStorage.clear();
    mockApi = {
      ingestText: vi.fn().mockResolvedValue({ ir: createNoticeWithRegulationIr() }),
      ingestFile: vi.fn().mockResolvedValue({ ir: createNoticeWithRegulationIr() }),
      ingestTxtFile: vi.fn().mockResolvedValue({ ir: createNoticeWithRegulationIr() }),
      pickSourceFile: vi.fn().mockResolvedValue('C:\\docs\\notice.txt'),
      pickTxtFile: vi.fn().mockResolvedValue('C:\\docs\\notice.txt'),
      exportDocx: vi.fn().mockResolvedValue({
        outputPath: 'C:\\docs\\out.docx',
        integrityReport: {
          visibleCharCount: 42,
          verifiedImages: 0,
          verifiedTables: 0,
          verifiedFormulas: 0,
          verifiedPassthroughNodes: 0,
        },
      }),
    };
    window.duanwenApi = mockApi;
  });

  it('切换 GB/T 9704-2012 预设、启用并保存红头模板、插入并将版记移至文档中部衔接分节符', async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole('button', { name: '选择文档文件' }));
    await waitFor(() => {
      expect(screen.getByText('关于印发安全细则的通知')).toBeInTheDocument();
    });

    // Unenabled header must NOT render red-head preview
    expect(screen.queryByTestId('red-head-preview')).not.toBeInTheDocument();

    // Switch to 「版式」 tab
    await user.click(screen.getByRole('tab', { name: '版式' }));
    await user.selectOptions(screen.getByLabelText('规范预设'), 'gbt-9704-2012');

    // Enable red-head header and save as reusable template
    await user.click(screen.getByLabelText('启用红头版头'));
    await user.type(screen.getByLabelText('发文机关标志'), '端文集团文件');
    await user.type(screen.getByLabelText('发文字号'), '端文发〔2026〕1号');
    await user.click(screen.getByRole('button', { name: '存模板' }));

    expect(screen.getByTestId('red-head-preview')).toHaveTextContent('端文集团文件');
    expect(screen.getByRole('button', { name: '复用：端文集团文件' })).toBeInTheDocument();

    // Enable movable footer stamp and move it up (before attached regulation blk_0003)
    await user.click(screen.getByLabelText('启用版记'));
    await user.type(screen.getByLabelText('印发机关'), '综合管理部');
    await user.click(screen.getByRole('button', { name: '上移版记' }));

    expect(screen.getByTestId('block-footer-stamp')).toBeInTheDocument();
    expect(screen.getByTestId('footer-section-break-hint')).toHaveTextContent(
      '下一页分节 · 所附文件另起一页',
    );

    // Export sends GB/T 9704-2012 profile, enabled headerBlock, and mid-document footer_stamp
    await user.click(screen.getByRole('button', { name: '导出 Word 文档' }));
    await waitFor(() => {
      expect(mockApi.exportDocx).toHaveBeenCalled();
    });
    const exportedIr = (mockApi.exportDocx as ReturnType<typeof vi.fn>).mock
      .calls[0][0] as OfficialDocumentIR;
    expect(exportedIr.profileId).toBe('gbt-9704-2012');
    expect(exportedIr.headerBlock?.enabled).toBe(true);
    expect(exportedIr.bodyBlocks[2].kind).toBe('footer_stamp');
    expect(exportedIr.bodyBlocks[3].id).toBe('blk_0003');
  });
});
