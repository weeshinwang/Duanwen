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

  it('启动页即展示内置规范预设卡片（含 GB/T 9704-2012 与制度编写规范），并支持预设红头、红头模板与可移动版记导出', async () => {
    const user = userEvent.setup();
    render(<App />);

    // 启动页直接展示 2 个内置规范卡片（默认选中 GB/T 9704-2012）
    const gbtCard = screen.getByTestId('start-profile-gbt-9704-2012');
    const regCard = screen.getByTestId('start-profile-regulation-writing-spec');
    expect(gbtCard).toHaveAttribute('aria-checked', 'true');
    expect(regCard).toHaveTextContent('制度编写规范');

    // 启动页折叠展开「版头/版记预设」，提前启用红头版头
    await user.click(screen.getByRole('button', { name: /版头\/版记预设/ }));
    await user.click(screen.getByLabelText('预设启用红头版头'));

    await user.click(screen.getByRole('button', { name: '打开' }));
    await waitFor(() => {
      expect(screen.getAllByText('关于印发安全细则的通知').length).toBeGreaterThan(0);
    });
    expect(screen.getByTestId('red-head-preview')).toBeInTheDocument();

    // 切到「版式」栏完善红头并存为可复用模板，同时启用可移动版记并上移至所附细则前
    await user.click(screen.getByRole('tab', { name: '版式' }));
    const profileSelect = screen.getByLabelText('规范预设') as HTMLSelectElement;
    expect(profileSelect.options.length).toBe(2);
    expect(profileSelect.value).toBe('gbt-9704-2012');
    expect(Array.from(profileSelect.options).map((o) => o.text)).toContain('制度编写规范');

    await user.type(screen.getByLabelText('发文机关标志'), '端文集团文件');
    await user.type(screen.getByLabelText('发文字号'), '端文发〔2026〕1号');
    await user.click(screen.getByRole('button', { name: '存为模板' }));
    expect(screen.getByRole('button', { name: '复用：端文集团文件' })).toBeInTheDocument();
    expect(screen.getByTestId('red-head-preview')).toHaveTextContent('端文集团文件');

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

  it('在启动页两步式选文件 + 选「制度编写规范」后支持黑体条号预览，且大纲目录仅列出制度名称与章、节', async () => {
    const regulationIr: OfficialDocumentIR = {
      schemaVersion: '1.2.0',
      docId: '00000000-0000-4000-8000-000000000066',
      profileId: 'regulation-writing-spec',
      sourceFingerprint: { visibleCharSha256: 'hash66', visibleCharCount: 40 },
      userExplicitEditsCount: 0,
      headerBlock: { enabled: false },
      bodyBlocks: [
        {
          id: 'blk_0001',
          kind: 'text',
          role: 'main_title',
          content: '制度编写管理办法',
          confidence: 0.96,
          userConfirmed: false,
        },
        {
          id: 'blk_0002',
          kind: 'text',
          role: 'h1',
          content: '第一章　总　则',
          confidence: 0.98,
          userConfirmed: false,
        },
        {
          id: 'blk_0003',
          kind: 'text',
          role: 'numbered_point',
          content: '第一条　为规范制度编写工作，制定本办法。',
          confidence: 0.98,
          userConfirmed: false,
        },
        {
          id: 'blk_0004',
          kind: 'text',
          role: 'h3',
          content: '（一）负责制度起草与合规审查；',
          confidence: 0.95,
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
    mockApi.ingestFile = vi.fn().mockResolvedValue({ ir: regulationIr });

    const user = userEvent.setup();
    render(<App />);

    // 步骤 1：通过拖拽/点击区暂存待排版文件
    expect(screen.getByTestId('start-formatting-btn')).toBeDisabled();
    await user.click(screen.getByTestId('start-dropzone'));
    await waitFor(() => {
      expect(screen.getByTestId('staged-file-card')).toHaveTextContent('notice.txt');
    });

    // 步骤 2：选中「制度编写规范」卡片并开始智能排版
    const regCard = screen.getByTestId('start-profile-regulation-writing-spec');
    await user.click(regCard);
    expect(regCard).toHaveAttribute('aria-checked', 'true');

    await user.click(screen.getByTestId('start-formatting-btn'));
    await waitFor(() => {
      expect(mockApi.ingestFile).toHaveBeenCalledWith(
        'C:\\docs\\notice.txt',
        true,
        'wps_first',
        'regulation-writing-spec',
      );
    });

    // 条号「第一条」以黑体 span 单独渲染，角色胶囊展示「章标题」「条文」「项（一）」
    const articleMarker = document.querySelector('.paper-article-marker');
    expect(articleMarker?.textContent).toBe('第一条');
    expect(screen.getByTestId('role-capsule-blk_0002')).toHaveTextContent('章标题');
    expect(screen.getByTestId('role-capsule-blk_0003')).toHaveTextContent('条文');
    expect(screen.getByTestId('role-capsule-blk_0004')).toHaveTextContent('项（一）');

    // 大纲仅显示制度名称与章标题，项（h3）与条（numbered_point）不列入目录
    expect(screen.getByTestId('outline-item-blk_0001')).toBeInTheDocument();
    expect(screen.getByTestId('outline-item-blk_0002')).toBeInTheDocument();
    expect(screen.queryByTestId('outline-item-blk_0003')).not.toBeInTheDocument();
    expect(screen.queryByTestId('outline-item-blk_0004')).not.toBeInTheDocument();
  });
});
