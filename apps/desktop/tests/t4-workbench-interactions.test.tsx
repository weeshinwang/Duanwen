import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../renderer/App';
import type { DuanwenApi, OfficialDocumentIR } from '../renderer/types';

function makeDocIr(): OfficialDocumentIR {
  return {
    schemaVersion: '1.2.0',
    docId: '00000000-0000-4000-8000-000000000044',
    profileId: 'by-xz-41-a-2020',
    sourceFingerprint: {
      visibleCharSha256: 'hash44',
      visibleCharCount: 40,
    },
    userExplicitEditsCount: 0,
    bodyBlocks: [
      {
        id: 'blk_0001',
        kind: 'text',
        role: 'main_title',
        content: '关于开展设备专项巡检的通知',
        confidence: 0.95,
        userConfirmed: false,
      },
      {
        id: 'blk_0002',
        kind: 'text',
        role: 'body',
        content: '一、总体要求。各班组需严格落实巡检规范。',
        confidence: 0.85,
        userConfirmed: false,
      },
      {
        id: 'blk_0003',
        kind: 'text',
        role: 'body',
        content: '补充说明文字。',
        confidence: 0.9,
        userConfirmed: false,
      },
    ],
    reviewFixes: [],
  };
}

describe('T4 右纸精校交互：纸外分组胶囊、快捷键、Undo/Redo 与零位移 UI', () => {
  let mockApi: DuanwenApi;

  beforeEach(() => {
    mockApi = {
      ingestText: vi.fn().mockResolvedValue({ ir: makeDocIr() }),
      ingestFile: vi.fn().mockResolvedValue({ ir: makeDocIr() }),
      ingestTxtFile: vi.fn().mockResolvedValue({ ir: makeDocIr() }),
      pickSourceFile: vi.fn().mockResolvedValue('C:\\docs\\sample.txt'),
      pickTxtFile: vi.fn().mockResolvedValue('C:\\docs\\sample.txt'),
      exportDocx: vi.fn().mockResolvedValue({
        outputPath: 'C:\\docs\\sample.docx',
        integrityReport: {
          visibleCharCount: 40,
          verifiedImages: 0,
          verifiedTables: 0,
          verifiedFormulas: 0,
          verifiedPassthroughNodes: 0,
        },
      }),
    };
    window.duanwenApi = mockApi;
  });

  it('纸外按频次分组角色胶囊支持视口边缘向上翻转，并同步更新右纸与左侧大纲', async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole('button', { name: '打开' }));
    await waitFor(() => {
      expect(screen.getByTestId('role-capsule-blk_0002')).toBeInTheDocument();
    });

    // Simulate capsule near viewport bottom -> menu must auto-flip upward
    const capsule = screen.getByTestId('role-capsule-blk_0002');
    vi.spyOn(capsule, 'getBoundingClientRect').mockReturnValue({
      x: 0,
      y: window.innerHeight - 60,
      width: 74,
      height: 22,
      top: window.innerHeight - 60,
      bottom: window.innerHeight - 38,
      left: 0,
      right: 74,
      toJSON: () => ({}),
    });

    // Hover onto capsule immediately expands all role options to the left (no click needed)
    await user.hover(capsule);
    const menu = screen.getByTestId('role-menu-blk_0002');
    expect(menu).toHaveAttribute('data-placement', 'top');
    expect(menu).toHaveTextContent('常用正文与层级');
    expect(menu).toHaveTextContent('文头与文尾');
    expect(menu).toHaveTextContent('落款单位');
    expect(menu).toHaveTextContent('成文日期');

    await user.click(screen.getByRole('option', { name: /一级标题/ }));
    expect(screen.getByTestId('role-capsule-blk_0002')).toHaveTextContent('一级标题');

    // Outline tab immediately reflects the promoted H1
    await user.click(screen.getByRole('tab', { name: '大纲' }));
    expect(screen.getByTestId('outline-item-blk_0002')).toBeInTheDocument();
  });

  it('快捷键、显式拆分/合并与完整 Undo/Redo 栈保持状态及 userExplicitEditsCount 一致', async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole('button', { name: '打开' }));
    await waitFor(() => {
      expect(screen.getByTestId('role-capsule-blk_0002')).toBeInTheDocument();
    });

    // Select blk_0002 and press '2' -> H2, then '0' -> body
    await user.click(screen.getByText('一、总体要求。各班组需严格落实巡检规范。'));
    fireEvent.keyDown(window, { key: '2' });
    expect(screen.getByTestId('role-capsule-blk_0002')).toHaveTextContent('二级标题');

    // Ctrl+Enter explicitly splits blk_0002 at '。' -> increments userExplicitEditsCount
    fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true });
    expect(screen.getAllByText('一、总体要求。').length).toBeGreaterThan(0);
    expect(screen.getByText('各班组需严格落实巡检规范。')).toBeInTheDocument();

    // Undo restores unsplit paragraph; Redo restores split
    await user.click(screen.getByRole('button', { name: '撤销' }));
    expect(screen.getAllByText('一、总体要求。各班组需严格落实巡检规范。').length).toBeGreaterThan(0);

    await user.click(screen.getByRole('button', { name: '重做' }));
    expect(screen.getAllByText('一、总体要求。').length).toBeGreaterThan(0);

    // Export passes the exact IR with userExplicitEditsCount === 1
    await user.click(screen.getByRole('button', { name: '导出' }));
    await user.click(screen.getByRole('button', { name: '选择位置并导出' }));
    await waitFor(() => {
      expect(mockApi.exportDocx).toHaveBeenCalled();
    });
    const exportedIr = (mockApi.exportDocx as ReturnType<typeof vi.fn>).mock.calls[0][0];
    expect(exportedIr.userExplicitEditsCount).toBe(1);
  });

  it('双击右纸段落支持原地编辑文字，Enter 确认并递增 userExplicitEditsCount，Esc 取消零改动', async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole('button', { name: '打开' }));
    await waitFor(() => {
      expect(screen.getByText('补充说明文字。')).toBeInTheDocument();
    });

    // Double-click and cancel with Escape -> unchanged
    await user.dblClick(screen.getByText('补充说明文字。'));
    const editor1 = screen.getByTestId('inline-block-editor');
    await user.type(editor1, '误输入');
    fireEvent.keyDown(editor1, { key: 'Escape' });
    expect(screen.getByText('补充说明文字。')).toBeInTheDocument();

    // Double-click and commit with Enter -> updated & undoable
    await user.dblClick(screen.getByText('补充说明文字。'));
    const editor2 = screen.getByTestId('inline-block-editor');
    await user.clear(editor2);
    await user.type(editor2, '修订后的补充说明。{Enter}');
    expect(screen.getByText('修订后的补充说明。')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '导出' }));
    await user.click(screen.getByRole('button', { name: '选择位置并导出' }));
    await waitFor(() => {
      expect(mockApi.exportDocx).toHaveBeenCalled();
    });
    const exportedIr = (mockApi.exportDocx as ReturnType<typeof vi.fn>).mock.calls[0][0];
    expect(exportedIr.userExplicitEditsCount).toBe(1);
  });

  it('异步阻塞加载显示全覆盖居中半粗遮罩，且界面无底层技术术语暴露', async () => {
    let resolveExport!: (val: unknown) => void;
    mockApi.exportDocx = vi.fn().mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveExport = resolve;
        }),
    );

    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole('button', { name: '打开' }));
    await waitFor(() => {
      expect(screen.getByTestId('a4-paper')).toBeInTheDocument();
    });

    // Ensure no raw technical jargon appears in visible UI
    const bodyText = document.body.textContent ?? '';
    expect(bodyText).not.toContain('.gdoc');
    expect(bodyText).not.toContain('置信度');
    expect(bodyText).not.toContain('透传');

    await user.click(screen.getByRole('button', { name: '导出' }));
    await user.click(screen.getByRole('button', { name: '选择位置并导出' }));
    const overlay = screen.getByRole('status');
    expect(overlay).toHaveTextContent('正在排版并校验内容完整性…');
    expect(overlay.className).toContain('inset-0');
    expect(overlay.querySelector('span')?.className).toContain('font-semibold');

    resolveExport(null);
    await waitFor(() => {
      expect(screen.queryByRole('status')).not.toBeInTheDocument();
    });
  });
});
