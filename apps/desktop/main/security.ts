import fs from 'node:fs';
import path from 'node:path';

const CHROMIUM_PDF_VIEWER_EXTENSION_ID = 'mhjfbmdgcfjbbpaeojofohoefgiehjai';

/**
 * 零网络外联白名单判定：生产环境仅允许本地文件与 Chromium 内置离线协议
 * （含内置 PDF 阅读器扩展，避免真实分页预览被拦截黑屏）；
 * 开发模式额外允许本机回环地址，其余一切外联请求全部拦截。
 */
export function isAllowedRequestUrl(rawUrl: string, allowDevServer: boolean): boolean {
  let parsed: URL;
  try {
    parsed = new URL(rawUrl);
  } catch {
    return false;
  }

  if (
    parsed.protocol === 'file:' ||
    parsed.protocol === 'devtools:' ||
    parsed.protocol === 'data:' ||
    parsed.protocol === 'blob:' ||
    parsed.protocol === 'chrome:' ||
    parsed.protocol === 'chrome-untrusted:'
  ) {
    return true;
  }

  if (
    parsed.protocol === 'chrome-extension:' &&
    parsed.hostname === CHROMIUM_PDF_VIEWER_EXTENSION_ID
  ) {
    return true;
  }

  if (allowDevServer && (parsed.protocol === 'http:' || parsed.protocol === 'ws:')) {
    return parsed.hostname === '127.0.0.1' || parsed.hostname === 'localhost';
  }

  return false;
}

/**
 * 云桌面 / 远程桌面 / 历史 GPU 崩溃退避检测。
 * 返回 true 时，Electron 主进程必须在 app.whenReady() 前调用 disableHardwareAcceleration()。
 */
export function shouldDisableHardwareAcceleration(
  env: Record<string, string | undefined>,
  crashMarkerPath?: string,
): boolean {
  if (env.DUANWEN_DISABLE_GPU === '1') {
    return true;
  }

  const sessionName = (env.SESSIONNAME ?? '').toUpperCase();
  if (sessionName.startsWith('RDP-') || sessionName.startsWith('ICA-')) {
    return true;
  }

  if (env.CITRIX_CLIENT_NAME || env.ViewClient_IP_Address || env.SANGFOR_VDI) {
    return true;
  }

  if (crashMarkerPath && fs.existsSync(crashMarkerPath)) {
    return true;
  }

  return false;
}

/**
 * 启动期清扫上次异常崩溃残留的会话临时目录，保留当前会话目录。
 */
export function cleanupOrphanSessions(sessionsRoot: string, keepSessionId?: string): number {
  if (!fs.existsSync(sessionsRoot)) {
    return 0;
  }

  let removed = 0;
  for (const entry of fs.readdirSync(sessionsRoot, { withFileTypes: true })) {
    if (!entry.isDirectory()) {
      continue;
    }
    if (keepSessionId && entry.name === keepSessionId) {
      continue;
    }
    const target = path.join(sessionsRoot, entry.name);
    fs.rmSync(target, { recursive: true, force: true });
    removed += 1;
  }
  return removed;
}

/**
 * 无痕模式退出清理：彻底销毁当前会话临时目录及自动暂存草稿，做到磁盘零残留。
 */
export function purgeIncognitoArtifacts(sessionDir: string, autosaveDir: string): void {
  fs.rmSync(sessionDir, { recursive: true, force: true });
  fs.rmSync(autosaveDir, { recursive: true, force: true });
}
