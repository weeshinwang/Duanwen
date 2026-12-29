import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../renderer/App';
import type { DuanwenApi, OfficialDocumentIR } from '../renderer/types';

function createBaseIr(): OfficialDocumentIR {
  return {
    schemaVersion: '1.2',
    docId: 'doc_t9',
    profileId: 'gbt-9704-2012',
    sourceFingerprint: { visibleCharSha256: 'abc', visibleCharCount: 14 },
    userExplicitEditsCount: 0,
    bodyBlocks: [
      {
        id: 'blk_1',
        kind: 'text',
        role: 'main_title',
        content: '关于报送年度预算的通知',
        confidence: 1,
        userConfirmed: false,
      },
    ],
    attachments: [],
    exportOptions: {
      packageMode: 'merged_single_doc',
      emitNativeNumbering: false,
      generatePdf: false,
      comEnginePriority: 'wps_first',
    },
  };
}

describe('T9 Attachments panel & delivery package mode seam', () => {
  let mockApi: DuanwenApi;

  beforeEach(() => {
    const baseIr = createBaseIr();
    mockApi = {
      ingestText: vi.fn().mockResolvedValue({ ir: baseIr, sessionDir: '/tmp/s1' }),
      ingestTxtFile: vi.fn(),
      pickTxtFile: vi.fn(),
      pickAttachmentFile: vi.fn().mockResolvedValue('C:\\docs\\预算宽表.xlsx'),
      addAttachment: vi.fn().mockImplementation(async (ir: OfficialDocumentIR) => ({
        ir: {
          ...ir,
          userExplicitEditsCount: ir.userExplicitEditsCount + 1,
          attachments: [
            {
              id: 'att_01',
              orderIndex: 1,
              title: '预算宽表',
              fileType: 'xlsx',
              assetPath: 'assets/attachments/att_01_预算宽表.xlsx',
              embedMode: 'com_hd_image',
              orientation: 'landscape',
              landscapePageNumberMode: 'profile_default',
              excelMeta: {
                selectedSheets: ['Sheet1'],
                maxCols: 10,
                hasChartsOrDrawings: true,
                hasUncachedFormulas: true,
              },
            },
          ],
        },
        sessionDir: '/tmp/s1',
        item: {
          id: 'att_01',
          orderIndex: 1,
          title: '预算宽表',
          fileType: 'xlsx',
          assetPath: 'assets/attachments/att_01_预算宽表.xlsx',
          embedMode: 'com_hd_image',
          orientation: 'landscape',
          landscapePageNumberMode: 'profile_default',
          excelMeta: {
            selectedSheets: ['Sheet1'],
            maxCols: 10,
            hasChartsOrDrawings: true,
            hasUncachedFormulas: true,
          },
        },
        diagnostics: [
          {
            code: 'UNCACHED_EXCEL_FORMULA',
            severity: 'warning',
            message: '附件「预算宽表」包含未缓存结果的 Excel 公式',
          },
        ],
      })),
      syncAttachments: vi.fn().mockImplementation(async (ir: OfficialDocumentIR) => ({ ir })),
      exportDocx: vi.fn().mockResolvedValue({
        outputPath: 'C:\\out\\预算.docx',
        packageArtifactPath: 'C:\\out\\预算_规范交付包.zip',
        integrityReport: {
          visibleCharCount: 14,
          verifiedImages: 0,
          verifiedTables: 0,
          verifiedFormulas: 0,
          verifiedPassthroughNodes: 0,
        },
      }),
    };
    window.duanwenApi = mockApi;
  });

  it('adds attachment, displays uncached formula warning, switches to zip package mode and exports', async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByTestId('start-mode-paste'));
    await user.type(screen.getByLabelText('待排版文稿'), '关于报送年度预算的通知');
    await user.click(screen.getByTestId('start-formatting-btn'));

    await user.click(screen.getByRole('tab', { name: '附件' }));
    await user.click(screen.getByRole('button', { name: '添加附件' }));

    await waitFor(() => {
      expect(screen.getByTestId('uncached-formula-warning')).toBeInTheDocument();
    });

    await user.click(screen.getByRole('button', { name: '导出' }));
    await user.selectOptions(screen.getByLabelText('交付打包方式'), 'main_doc_plus_zip');
    await user.click(screen.getByRole('button', { name: '选择位置并导出' }));

    await waitFor(() => {
      expect(screen.getByTestId('status-bar')).toHaveTextContent('已生成交付附件包');
    });
    expect(mockApi.exportDocx).toHaveBeenCalledWith(
      expect.objectContaining({
        exportOptions: expect.objectContaining({ packageMode: 'main_doc_plus_zip' }),
      }),
      '关于报送年度预算的通知_端文排版.docx',
      '/tmp/s1',
    );
  });
});
