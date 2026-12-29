import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../renderer/App';
import type { DuanwenApi } from '../renderer/types';

describe('T10 Brand visual assets, redesigned StartPage, pure 4 tabs in editor, & Settings modal', () => {
  beforeEach(() => {
    const mockApi: DuanwenApi = {
      ingestText: vi.fn().mockResolvedValue({
        ir: {
          schemaVersion: '1.2.0',
          docId: 'doc_t10',
          profileId: 'gbt-9704-2012',
          sourceFingerprint: { visibleCharSha256: 'h10', visibleCharCount: 10 },
          userExplicitEditsCount: 0,
          bodyBlocks: [
            {
              id: 'blk_1',
              kind: 'text',
              role: 'main_title',
              content: '测试公文标题',
              confidence: 1,
              userConfirmed: true,
            },
          ],
        },
      }),
      ingestTxtFile: vi.fn(),
      pickTxtFile: vi.fn(),
      exportDocx: vi.fn(),
    };
    window.duanwenApi = mockApi;
  });

  it('renders brand icon, prototype StartPage without splash banner, Settings modal with About v1.0.2, and pure 4 tabs after opening a doc', async () => {
    const user = userEvent.setup();
    render(<App />);

    const logo = screen.getByAltText('端文标识');
    expect(logo).toHaveAttribute('src', './brand/duanwen-logo-icon.png');

    // 启动页采用居中两步式新建排版任务卡片，不再渲染巨型深色横幅与空态左侧四栏
    expect(screen.getByTestId('start-page')).toBeInTheDocument();
    expect(screen.queryByAltText('端文（Duanwen）离线公文排版启动横幅')).not.toBeInTheDocument();
    expect(screen.queryAllByRole('tab')).toHaveLength(0);

    // Top bar has Settings instead of standalone About button
    expect(screen.queryByRole('button', { name: '关于' })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: '设置' }));
    const dialog = screen.getByRole('dialog', { name: '设置' });
    expect(dialog).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '关于端文' }));
    expect(screen.getByAltText('端文（Duanwen）横版品牌标识')).toHaveAttribute(
      'src',
      './brand/duanwen-lockup-light-16x9.png',
    );
    expect(dialog).toHaveTextContent('端文（Duanwen）v1.0.2');
    expect(dialog).toHaveTextContent('不捆绑任何商业字体文件');

    await user.click(screen.getByRole('button', { name: '完成' }));
    expect(screen.queryByRole('dialog', { name: '设置' })).not.toBeInTheDocument();

    // 进入排版工作台后展示纯净 4 栏：大纲 / 建议 / 版式 / 附件
    await user.click(screen.getByTestId('start-mode-paste'));
    await user.type(screen.getByLabelText('待排版文稿'), '测试公文标题');
    await user.click(screen.getByTestId('start-formatting-btn'));
    await waitFor(() => {
      expect(screen.getAllByRole('tab')).toHaveLength(4);
    });
    const tabs = screen.getAllByRole('tab');
    expect(tabs.map((t) => t.textContent?.replace(/\d+/g, '').trim())).toEqual([
      '大纲',
      '建议',
      '版式',
      '附件',
    ]);
  });
});
