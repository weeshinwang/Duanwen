import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../renderer/App';
import type { DuanwenApi, OfficialDocumentIR } from '../renderer/types';

function makeDoc(): OfficialDocumentIR {
  return {
    schemaVersion: '1.2.0',
    docId: '00000000-0000-4000-8000-000000000088',
    profileId: 'by-xz-41-a-2020',
    sourceFingerprint: { visibleCharSha256: 'h88', visibleCharCount: 20 },
    userExplicitEditsCount: 0,
    bodyBlocks: [
      {
        id: 'blk_0001',
        kind: 'text',
        role: 'main_title',
        content: '分页预览测试文档',
        confidence: 0.95,
        userConfirmed: false,
      },
    ],
    exportOptions: {
      packageMode: 'merged_single_doc',
      emitNativeNumbering: false,
      generatePdf: false,
      comEnginePriority: 'wps_first',
    },
  };
}

describe('T8 真实分页预览、奇数页提醒与 PDF 降级导出', () => {
  let mockApi: DuanwenApi;

  beforeEach(() => {
    mockApi = {
      ingestText: vi.fn().mockResolvedValue({ ir: makeDoc() }),
      ingestFile: vi.fn().mockResolvedValue({ ir: makeDoc() }),
      ingestTxtFile: vi.fn().mockResolvedValue({ ir: makeDoc() }),
      pickSourceFile: vi.fn().mockResolvedValue('C:\\docs\\a.txt'),
      pickTxtFile: vi.fn().mockResolvedValue('C:\\docs\\a.txt'),
      previewPages: vi.fn().mockResolvedValue({
        pdfPath: 'C:\\tmp\\preview.pdf',
        pageCount: 3,
        isOddPages: true,
        engineUsed: 'KWPS.Application',
        oddPageWarning: '当前共 3 页（奇数页），双面打印装订时建议核对末页留白',
      }),
      exportDocx: vi.fn().mockResolvedValue({
        outputPath: 'C:\\docs\\a.docx',
        integrityReport: {
          visibleCharCount: 20,
          verifiedImages: 0,
          verifiedTables: 0,
          verifiedFormulas: 0,
          verifiedPassthroughNodes: 0,
        },
        pdf: null,
        pdfDegradedWarning: '已成功导出 Word 文档，但 PDF 固化失败并自动降级：超时强杀',
      }),
    };
    window.duanwenApi = mockApi;
  });

  it('一键切换真实分页预览并展示真实页数与奇数页双面装订预警，且可处理 PDF 降级反馈', async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole('button', { name: '打开' }));
    await waitFor(() => {
      expect(screen.getByTestId('block-main_title')).toHaveTextContent('分页预览测试文档');
    });

    await user.click(screen.getByRole('button', { name: '真实分页预览' }));
    await waitFor(() => {
      expect(screen.getByTestId('paginated-pdf-view')).toBeInTheDocument();
    });
    expect(screen.getByTestId('pagination-summary')).toHaveTextContent('共 3 页 · 奇数页');

    // Switch back to flowing A4 and export with PDF enabled inside unified Export modal
    await user.click(screen.getByRole('button', { name: '流式 A4' }));
    expect(screen.getByTestId('a4-paper')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '导出' }));
    await user.click(screen.getByLabelText('同时导出 PDF'));
    await user.click(screen.getByRole('button', { name: '选择位置并导出' }));
    await waitFor(() => {
      expect(screen.getByTestId('status-bar')).toHaveTextContent('已成功导出 Word 文档，但 PDF 固化失败并自动降级');
    });
  });
});
