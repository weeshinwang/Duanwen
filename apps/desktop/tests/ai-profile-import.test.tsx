import '@testing-library/jest-dom/vitest';
import { cleanup, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import React from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from '../renderer/App';
import { AI_PROFILE_GENERATION_PROMPT } from '../renderer/profilePrompt';
import type { DuanwenApi } from '../renderer/types';

describe('AI 规范生成提示词与粘贴导入管理', () => {
  afterEach(() => {
    cleanup();
    delete window.duanwenApi;
    vi.restoreAllMocks();
  });

  it('AI_PROFILE_GENERATION_PROMPT 内含缺项追问要求与可解析的完整 JSON 示例', () => {
    expect(AI_PROFILE_GENERATION_PROMPT).toContain('信息缺失时必须先追问');
    expect(AI_PROFILE_GENERATION_PROMPT).toContain('structureMode');
    expect(AI_PROFILE_GENERATION_PROMPT).toContain('marginsCm');

    const match = /```json\s*([\s\S]*?)```/.exec(AI_PROFILE_GENERATION_PROMPT);
    expect(match).not.toBeNull();
    const parsed = JSON.parse(match![1]);
    expect(parsed.profileId).toBeTruthy();
    expect(parsed.displayName).toBeTruthy();
    expect(parsed.structureMode).toBe('regulation');
    expect(parsed.page.lineSpacingPt).toBeGreaterThan(0);
    expect(Array.isArray(parsed.requiredFonts)).toBe(true);
    expect(parsed.requiredFonts.length).toBeGreaterThan(0);
  });

  it('在设置 → 规范预设中支持复制 AI 提示词、粘贴 JSON 导入与删除自定义规范', async () => {
    const mockApi: DuanwenApi = {
      inspectEnv: vi.fn().mockResolvedValue({
        allRequiredFontsInstalled: true,
        fonts: [],
        comEngines: [],
        preferredEngineAvailable: true,
      }),
      listProfiles: vi.fn().mockResolvedValue({
        presets: [
          {
            profileId: 'gbt-9704-2012',
            displayName: '党政机关公文（GB/T 9704-2012）',
            isBuiltin: true,
            structureMode: 'official',
          },
          {
            profileId: 'regulation-writing-spec',
            displayName: '制度编写规范',
            isBuiltin: true,
            structureMode: 'regulation',
          },
        ],
      }),
      importProfile: vi.fn().mockResolvedValue(null),
      importProfileText: vi.fn().mockResolvedValue({
        profile: {
          profileId: 'acme-regulation-2026',
          displayName: '博云内部制度规范',
          isBuiltin: false,
          structureMode: 'regulation',
        },
      }),
      deleteProfile: vi.fn().mockResolvedValue({
        deleted: true,
        profileId: 'acme-regulation-2026',
      }),
      ingestText: vi.fn(),
      ingestFile: vi.fn(),
      ingestTxtFile: vi.fn(),
      pickSourceFile: vi.fn().mockResolvedValue(null),
      pickTxtFile: vi.fn().mockResolvedValue(null),
      exportDocx: vi.fn().mockResolvedValue(null),
    };
    window.duanwenApi = mockApi;

    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, 'writeText').mockResolvedValue(undefined);
    render(<App />);

    // 打开设置并切换到「规范预设」
    await user.click(screen.getByRole('button', { name: '设置' }));
    await user.click(screen.getByRole('button', { name: '规范预设' }));

    // 1. 点击复制 AI 生成提示词
    await user.click(screen.getByTestId('copy-ai-profile-prompt-btn'));
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith(AI_PROFILE_GENERATION_PROMPT);
    });
    expect(screen.getByTestId('ai-prompt-copied-hint')).toBeInTheDocument();

    // 2. 点击粘贴 JSON 导入并提交
    await user.click(screen.getByTestId('toggle-paste-profile-btn'));
    const textarea = screen.getByLabelText('规范配置 JSON 内容');
    await user.click(textarea);
    await user.paste('```json\n{"profileId":"acme-regulation-2026"}\n```');
    await user.click(screen.getByTestId('confirm-paste-profile-btn'));

    await waitFor(() => {
      expect(mockApi.importProfileText).toHaveBeenCalledWith(
        '```json\n{"profileId":"acme-regulation-2026"}\n```',
      );
    });

    // 自定义规范出现在列表中，且带有制度体例标签和删除按钮；内置规范无删除按钮
    const customRow = await screen.findByTestId('profile-row-acme-regulation-2026');
    expect(customRow).toHaveTextContent('博云内部制度规范');
    expect(customRow).toHaveTextContent('制度体例');
    expect(screen.queryByRole('button', { name: /删除规范 制度编写规范/ })).not.toBeInTheDocument();

    // 3. 删除自定义规范
    await user.click(screen.getByRole('button', { name: '删除规范 博云内部制度规范' }));
    await waitFor(() => {
      expect(mockApi.deleteProfile).toHaveBeenCalledWith('acme-regulation-2026');
    });
    expect(screen.queryByTestId('profile-row-acme-regulation-2026')).not.toBeInTheDocument();
  });
});
