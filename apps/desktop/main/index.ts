import { app, BrowserWindow, dialog, ipcMain, session } from 'electron';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  cleanupOrphanSessions,
  isAllowedRequestUrl,
  shouldDisableHardwareAcceleration,
} from './security';
import { DaemonSidecarClient } from './sidecar';

const sessionsRoot = path.join(os.tmpdir(), 'duanwen-sessions');
const gpuCrashMarker = path.join(os.tmpdir(), 'duanwen-gpu-crash.flag');
const currentSessionId = crypto.randomUUID();
const currentSessionDir = path.join(sessionsRoot, currentSessionId);

if (shouldDisableHardwareAcceleration(process.env, gpuCrashMarker)) {
  app.disableHardwareAcceleration();
}

const daemon = new DaemonSidecarClient(DaemonSidecarClient.resolveBinaryPath());
const devServerUrl = process.env.DUANWEN_DEV_URL;

function registerSecurityHandlers(): void {
  const allowDev = Boolean(devServerUrl);
  session.defaultSession.webRequest.onBeforeRequest((details, callback) => {
    const allowed = isAllowedRequestUrl(details.url, allowDev);
    callback({ cancel: !allowed });
  });
}

function registerIpcHandlers(): void {
  ipcMain.handle('duanwen:inspect-env', (_event, profileId?: string) =>
    daemon.call('env.inspect', profileId ? { profileId } : {}),
  );

  ipcMain.handle('duanwen:ingest-text', (_event, text: string, allowStripLeadingLayoutIndent = true) =>
    daemon.call('doc.ingest', {
      sourceType: 'clipboard',
      text,
      profileId: 'by-xz-41-a-2020',
      allowStripLeadingLayoutIndent,
    }),
  );

  ipcMain.handle(
    'duanwen:ingest-file',
    (_event, filePath: string, allowStripLeadingLayoutIndent = true) => {
      const ext = path.extname(filePath).toLowerCase();
      const sourceType = ext === '.docx' ? 'docx' : ext === '.md' ? 'md' : 'txt';
      return daemon.call('doc.ingest', {
        sourceType,
        filePath,
        profileId: 'by-xz-41-a-2020',
        sessionDir: path.join(currentSessionDir, crypto.randomUUID()),
        allowStripLeadingLayoutIndent,
      });
    },
  );

  ipcMain.handle(
    'duanwen:ingest-txt-file',
    (_event, filePath: string, allowStripLeadingLayoutIndent = true) =>
      daemon.call('doc.ingest', {
        sourceType: 'txt',
        filePath,
        profileId: 'by-xz-41-a-2020',
        allowStripLeadingLayoutIndent,
      }),
  );

  ipcMain.handle('duanwen:pick-source-file', async () => {
    const res = await dialog.showOpenDialog({
      title: '选择待排版文档',
      properties: ['openFile'],
      filters: [
        { name: '支持的公文源文件', extensions: ['docx', 'md', 'txt'] },
        { name: 'Word 文档', extensions: ['docx'] },
        { name: 'Markdown / 纯文本', extensions: ['md', 'txt'] },
      ],
    });
    if (res.canceled || res.filePaths.length === 0) {
      return null;
    }
    return res.filePaths[0];
  });

  ipcMain.handle('duanwen:pick-txt-file', async () => {
    const res = await dialog.showOpenDialog({
      title: '选择待排版文本文件',
      properties: ['openFile'],
      filters: [{ name: '纯文本文件', extensions: ['txt'] }],
    });
    if (res.canceled || res.filePaths.length === 0) {
      return null;
    }
    return res.filePaths[0];
  });

  ipcMain.handle('duanwen:list-profiles', () => daemon.call('profile.list', {}));

  ipcMain.handle('duanwen:import-profile', async () => {
    const res = await dialog.showOpenDialog({
      title: '导入自定义公文规范配置',
      properties: ['openFile'],
      filters: [{ name: '规范配置文件', extensions: ['json', 'toml'] }],
    });
    if (res.canceled || res.filePaths.length === 0) {
      return null;
    }
    return daemon.call('profile.import', { filePath: res.filePaths[0] });
  });

  ipcMain.handle(
    'duanwen:apply-review-fix',
    (_event, ir: unknown, fixId: string, action: 'accept' | 'ignore') =>
      daemon.call('doc.apply_review_fix', { ir, fixId, action }),
  );

  ipcMain.handle(
    'duanwen:export-docx',
    async (_event, ir: unknown, defaultFileName?: string, sessionDir?: string) => {
      const res = await dialog.showSaveDialog({
        title: '导出排版成品',
        defaultPath: defaultFileName || '端文公文成品.docx',
        filters: [{ name: 'Word 文档', extensions: ['docx'] }],
      });
      if (res.canceled || !res.filePath) {
        return null;
      }
      return daemon.call('doc.export', {
        ir,
        outputPath: res.filePath,
        ...(sessionDir ? { sessionDir } : {}),
      });
    },
  );
}

function createMainWindow(): BrowserWindow {
  const win = new BrowserWindow({
    width: 1280,
    height: 840,
    minWidth: 960,
    minHeight: 640,
    title: '端文（Duanwen）',
    backgroundColor: '#FAF9F6',
    webPreferences: {
      preload: path.join(__dirname, '../preload/index.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });

  if (devServerUrl) {
    void win.loadURL(devServerUrl);
  } else {
    void win.loadFile(path.resolve(__dirname, '../../dist-renderer/index.html'));
  }

  return win;
}

app.whenReady().then(() => {
  cleanupOrphanSessions(sessionsRoot, currentSessionId);
  fs.mkdirSync(currentSessionDir, { recursive: true });
  registerSecurityHandlers();
  daemon.start();
  registerIpcHandlers();
  createMainWindow();
});

app.on('before-quit', () => {
  daemon.stop();
  fs.rmSync(currentSessionDir, { recursive: true, force: true });
});

app.on('window-all-closed', () => {
  app.quit();
});
