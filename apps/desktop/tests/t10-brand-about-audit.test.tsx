import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../renderer/App';
import type { DuanwenApi } from '../renderer/types';

describe('T10 Brand visual assets & About modal', () => {
  beforeEach(() => {
    const mockApi: DuanwenApi = {
      ingestText: vi.fn(),
      ingestTxtFile: vi.fn(),
      pickTxtFile: vi.fn(),
      exportDocx: vi.fn(),
    };
    window.duanwenApi = mockApi;
  });

  it('renders brand icon, dark splash banner on empty paper, and opens About modal with light lockup', async () => {
    const user = userEvent.setup();
    render(<App />);

    const logo = screen.getByAltText('端文标识');
    expect(logo).toHaveAttribute('src', './brand/duanwen-logo-icon.png');

    const splash = screen.getByAltText('端文（Duanwen）离线公文排版启动横幅');
    expect(splash).toHaveAttribute('src', './brand/duanwen-splash-dark-16x9.png');

    await user.click(screen.getByRole('button', { name: '关于' }));
    const dialog = screen.getByRole('dialog', { name: '关于端文' });
    expect(dialog).toBeInTheDocument();
    expect(screen.getByAltText('端文（Duanwen）横版品牌标识')).toHaveAttribute(
      'src',
      './brand/duanwen-lockup-light-16x9.png',
    );
    expect(dialog).toHaveTextContent('不捆绑任何商业字体文件');

    await user.click(screen.getByRole('button', { name: '关闭' }));
    expect(screen.queryByRole('dialog', { name: '关于端文' })).not.toBeInTheDocument();
  });
});
