import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../renderer/App';
import type { DuanwenApi } from '../renderer/types';

describe('T10 Brand visual assets, pure 4 tabs, & Settings modal (v1.0.1)', () => {
  beforeEach(() => {
    const mockApi: DuanwenApi = {
      ingestText: vi.fn(),
      ingestTxtFile: vi.fn(),
      pickTxtFile: vi.fn(),
      exportDocx: vi.fn(),
    };
    window.duanwenApi = mockApi;
  });

  it('renders brand icon, pure 4 tabs, dark splash banner, and Settings modal with About v1.0.1', async () => {
    const user = userEvent.setup();
    render(<App />);

    const logo = screen.getByAltText('端文标识');
    expect(logo).toHaveAttribute('src', './brand/duanwen-logo-icon.png');

    const splash = screen.getByAltText('端文（Duanwen）离线公文排版启动横幅');
    expect(splash).toHaveAttribute('src', './brand/duanwen-splash-dark-16x9.png');

    // Pure 4 tabs: 大纲 / 建议 / 版式 / 附件
    const tabs = screen.getAllByRole('tab');
    expect(tabs).toHaveLength(4);
    expect(tabs.map((t) => t.textContent?.replace(/\d+/g, '').trim())).toEqual([
      '大纲',
      '建议',
      '版式',
      '附件',
    ]);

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
  });
});
