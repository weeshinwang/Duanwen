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

  it('启动即展示唯一内置国标预设，并支持红头模板与可移动版记带入新建文档及导出', async () => {
    const user = userEvent.setup();
    render(<App />);

    // 启动时左侧「版式」栏即已展示唯一内置规范（无需先导入文档）
    const profileSelect = screen.getByLabelText('规范预设') as HTMLSelectElement;
    expect(profileSelect.options.length).toBe(1);
    expect(profileSelect.value).toBe('gbt-9704-2012');

    // 先启用红头并存为可复用模板，打开文档后应立即带入生效
    await user.click(screen.getByLabelText('启用红头版头'));
    await user.type(screen.getByLabelText('发文机关标志'), '端文集团文件');
    await user.type(screen.getByLabelText('发文字号'), '端文发〔2026〕1号');
    await user.click(screen.getByRole('button', { name: '存为模板' }));
    expect(screen.getByRole('button', { name: '复用：端文集团文件' })).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '打开' }));
    await waitFor(() => {
      expect(screen.getAllByText('关于印发安全细则的通知').length).toBeGreaterThan(0);
    });
    expect(screen.getByTestId('red-head-preview')).toHaveTextContent('端文集团文件');

    // 切到「版式」栏启用可移动版记并上移至所附细则前
    await user.click(screen.getByRole('tab', { name: '版式' }));
    await user.click(screen.getByLabelText('启用版记'));
    await user.type(screen.getByLabelText('印发机关'), '综合管理部');
    await user.click(screen.getByRole('button', { name: '上移一段' }));

    expect(screen.getByTestId('block-footer-stamp')).toBeInTheDocument();
    expect(screen.getByTestId('footer-section-break-hint')).toHaveTextContent(
      '下一页分节 · 所附文件另起一页',
    );

    // 通过统一「导出」弹窗导出
    await user.click(screen.getByRole('button', { name: '导出' }));
    await user.click(screen.getByRole('button', { name: '选择位置并导出' }));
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
