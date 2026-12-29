import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { purgeIncognitoArtifacts } from '../main/security';
import { App } from '../renderer/App';
import type { DuanwenApi, OfficialDocumentIR } from '../renderer/types';

function makeSnapshotIr(): OfficialDocumentIR {
  return {
    schemaVersion: '1.2.0',
    docId: '00000000-0000-4000-8000-000000000066',
    profileId: 'by-xz-41-a-2020',
    sourceFingerprint: {
      visibleCharSha256: 'snap66',
      visibleCharCount: 20,
    },
    userExplicitEditsCount: 0,
    bodyBlocks: [
      {
        id: 'blk_0001',
        kind: 'text',
        role: 'main_title',
        content: '上次未完成草稿标题',
        confidence: 0.95,
        userConfirmed: false,
      },
    ],
    reviewFixes: [],
  };
}

describe('T6 工程快照往返、崩溃草稿恢复与无痕模式', () => {
  let mockApi: DuanwenApi;

  beforeEach(() => {
    mockApi = {
      ingestText: vi.fn().mockResolvedValue({ ir: makeSnapshotIr(), sessionDir: 'C:\\tmp\\s6' }),
      ingestFile: vi.fn().mockResolvedValue({ ir: makeSnapshotIr(), sessionDir: 'C:\\tmp\\s6' }),
      ingestTxtFile: vi.fn().mockResolvedValue({ ir: makeSnapshotIr() }),
      pickSourceFile: vi.fn().mockResolvedValue('C:\\docs\\draft.txt'),
      pickTxtFile: vi.fn().mockResolvedValue('C:\\docs\\draft.txt'),
      saveProject: vi.fn().mockResolvedValue({ outputPath: 'C:\\docs\\backup.gdoc' }),
      openProject: vi.fn().mockResolvedValue({ ir: makeSnapshotIr(), sessionDir: 'C:\\tmp\\s7' }),
      autosaveDraft: vi.fn().mockResolvedValue({}),
      checkAutosave: vi.fn().mockResolvedValue({ hasDraft: true }),
      restoreAutosave: vi
        .fn()
        .mockResolvedValue({ ir: makeSnapshotIr(), sessionDir: 'C:\\tmp\\restored' }),
      discardAutosave: vi.fn().mockResolvedValue({ discarded: true }),
      setIncognito: vi.fn().mockResolvedValue({ incognito: true }),
      exportDocx: vi.fn().mockResolvedValue(null),
    };
    window.duanwenApi = mockApi;
  });

  it('启动检测到崩溃草稿后提示恢复，且支持保存/打开项目与无痕模式切换', async () => {
    const user = userEvent.setup();
    render(<App />);

    await waitFor(() => {
      expect(screen.getByTestId('autosave-banner')).toHaveTextContent('检测到上次未完成草稿');
    });

    await user.click(screen.getByRole('button', { name: '恢复上次草稿' }));
    await waitFor(() => {
      expect(screen.getByTestId('block-main_title')).toHaveTextContent('上次未完成草稿标题');
    });

    await user.click(screen.getByRole('button', { name: '保存' }));
    await waitFor(() => {
      expect(mockApi.saveProject).toHaveBeenCalledTimes(1);
    });

    // 默认已开启隐私无痕模式
    expect(screen.getByTestId('incognito-indicator')).toHaveTextContent('无痕');

    await user.click(screen.getByRole('button', { name: '设置' }));
    const incognitoCheckbox = screen.getByLabelText('无痕模式') as HTMLInputElement;
    expect(incognitoCheckbox.checked).toBe(true);

    // 关闭无痕模式
    await user.click(incognitoCheckbox);
    await waitFor(() => {
      expect(mockApi.setIncognito).toHaveBeenCalledWith(false);
    });
    expect(screen.queryByTestId('incognito-indicator')).not.toBeInTheDocument();

    // 重新开启无痕模式
    await user.click(incognitoCheckbox);
    await waitFor(() => {
      expect(mockApi.setIncognito).toHaveBeenCalledWith(true);
    });
    await user.click(screen.getByRole('button', { name: '完成' }));
    expect(screen.getByTestId('incognito-indicator')).toHaveTextContent('无痕');

    // Zero raw extension leakage in UI
    expect(document.body.textContent ?? '').not.toContain('.gdoc');
  });

  it('无痕模式退出清理彻底删除会话目录与自动暂存目录', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'duanwen-incognito-'));
    const sessionDir = path.join(root, 'session');
    const autosaveDir = path.join(root, 'autosave');
    fs.mkdirSync(sessionDir, { recursive: true });
    fs.mkdirSync(autosaveDir, { recursive: true });
    fs.writeFileSync(path.join(autosaveDir, 'latest-draft.gdoc'), 'secret');

    purgeIncognitoArtifacts(sessionDir, autosaveDir);
    expect(fs.existsSync(sessionDir)).toBe(false);
    expect(fs.existsSync(autosaveDir)).toBe(false);
    fs.rmSync(root, { recursive: true, force: true });
  });
});
