import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  cleanupOrphanSessions,
  isAllowedRequestUrl,
  shouldDisableHardwareAcceleration,
} from '../main/security';

describe('Electron 主进程离线安全与内网韧性', () => {
  it('拦截一切外部出站网络请求，仅放行本地协议、内置 PDF 阅读器与开发回环地址', () => {
    expect(isAllowedRequestUrl('file:///C:/duanwen/index.html', false)).toBe(true);
    expect(isAllowedRequestUrl('data:image/png;base64,AAAA', false)).toBe(true);
    expect(isAllowedRequestUrl('blob:file:///1234', false)).toBe(true);
    expect(
      isAllowedRequestUrl(
        'chrome-extension://mhjfbmdgcfjbbpaeojofohoefgiehjai/index.html',
        false,
      ),
    ).toBe(true);
    expect(isAllowedRequestUrl('chrome://resources/css/text_defaults.css', false)).toBe(true);
    expect(isAllowedRequestUrl('chrome-extension://otherextensionid123456/a.js', false)).toBe(
      false,
    );
    expect(isAllowedRequestUrl('https://example.com/telemetry', false)).toBe(false);
    expect(isAllowedRequestUrl('http://10.0.0.5/api', true)).toBe(false);
    expect(isAllowedRequestUrl('http://127.0.0.1:5173/', false)).toBe(false);
    expect(isAllowedRequestUrl('http://127.0.0.1:5173/', true)).toBe(true);
  });

  it('在远程桌面、云桌面环境或存在 GPU 崩溃标记时自动启用软渲染退避', () => {
    expect(shouldDisableHardwareAcceleration({})).toBe(false);
    expect(shouldDisableHardwareAcceleration({ SESSIONNAME: 'RDP-Tcp#1' })).toBe(true);
    expect(shouldDisableHardwareAcceleration({ CITRIX_CLIENT_NAME: 'VDI01' })).toBe(true);
    expect(shouldDisableHardwareAcceleration({ DUANWEN_DISABLE_GPU: '1' })).toBe(true);

    const marker = path.join(os.tmpdir(), `duanwen-gpu-test-${Date.now()}.flag`);
    fs.writeFileSync(marker, 'crashed');
    try {
      expect(shouldDisableHardwareAcceleration({}, marker)).toBe(true);
    } finally {
      fs.rmSync(marker, { force: true });
    }
  });

  it('启动期清扫历史崩溃残留会话目录，但保留当前活跃会话', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'duanwen-sessions-test-'));
    fs.mkdirSync(path.join(root, 'stale-session-1'));
    fs.mkdirSync(path.join(root, 'stale-session-2'));
    fs.mkdirSync(path.join(root, 'active-session'));

    try {
      const removed = cleanupOrphanSessions(root, 'active-session');
      expect(removed).toBe(2);
      expect(fs.existsSync(path.join(root, 'stale-session-1'))).toBe(false);
      expect(fs.existsSync(path.join(root, 'active-session'))).toBe(true);
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  });
});
