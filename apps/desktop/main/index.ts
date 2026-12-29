import { app, BrowserWindow, dialog, ipcMain, Menu, session, shell } from 'electron';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import {
  cleanupOrphanSessions,
  isAllowedRequestUrl,
  purgeIncognitoArtifacts,
  shouldDisableHardwareAcceleration,
} from './security';
import { DaemonSidecarClient } from './sidecar';

const sessionsRoot = path.join(os.tmpdir(), 'duanwen-sessions');
const gpuCrashMarker = path.join(os.tmpdir(), 'duanwen-gpu-crash.flag');
const currentSessionId = crypto.randomUUID();
const currentSessionDir = path.join(sessionsRoot, currentSessionId);
let incognitoMode = true;

function getAutosaveDir(): string {
  return path.join(app.getPath('userData'), 'autosave');
}

function getAutosaveDraftPath(): string {
  return path.join(getAutosaveDir(), 'latest-draft.gdoc');
}

function getCustomProfilesDir(): string {
  return path.join(app.getPath('userData'), 'custom-profiles');
}

if (shouldDisableHardwareAcceleration(process.env, gpuCrashMarker)) {
  app.disableHardwareAcceleration();
}

const daemon = new DaemonSidecarClient(DaemonSidecarClient.resolveBinaryPath(), () => ({
  DUANWEN_PROFILES_DIR: getCustomProfilesDir(),
}));
const devServerUrl = process.env.DUANWEN_DEV_URL;

function registerSecurityHandlers(): void {
  const allowDev = Boolean(devServerUrl);
  session.defaultSession.webRequest.onBeforeRequest((details, callback) => {
    const allowed = isAllowedRequestUrl(details.url, allowDev);
    callback({ cancel: !allowed });
  });
}

function registerIpcHandlers(): void {
  ipcMain.handle('duanwen:inspect-env', (_event, profileId?: string, comEnginePriority?: string) =>
    daemon.call('env.inspect', {
      ...(profileId ? { profileId } : {}),
      ...(comEnginePriority ? { comEnginePriority } : {}),
    }),
  );

  ipcMain.handle('duanwen:install-user-fonts', async (_event, profileId?: string) => {
    const res = await dialog.showOpenDialog({
      title: '选择企业国标字库目录（免管理员安装）',
      properties: ['openDirectory'],
    });
    if (res.canceled || res.filePaths.length === 0) {
      return null;
    }
    return daemon.call('font.install_user', {
      sourceDir: res.filePaths[0],
      ...(profileId ? { profileId } : {}),
    });
  });

  ipcMain.handle(
    'duanwen:ingest-text',
    (_event, text: string, allowStripLeadingLayoutIndent = true, profileId = 'gbt-9704-2012') =>
      daemon.call('doc.ingest', {
        sourceType: 'clipboard',
        text,
        profileId,
        allowStripLeadingLayoutIndent,
      }),
  );

  ipcMain.handle(
    'duanwen:ingest-file',
    (
      _event,
      filePath: string,
      allowStripLeadingLayoutIndent = true,
      comEnginePriority = 'wps_first',
      profileId = 'gbt-9704-2012',
    ) => {
      const ext = path.extname(filePath).toLowerCase();
      if (ext === '.gdoc') {
        return daemon.call('doc.open_snapshot', {
          filePath,
          sessionDir: path.join(currentSessionDir, crypto.randomUUID()),
        });
      }
      const sourceType =
        ext === '.docx' ? 'docx' : ext === '.doc' ? 'doc' : ext === '.md' ? 'md' : 'txt';
      return daemon.call('doc.ingest', {
        sourceType,
        filePath,
        profileId,
        sessionDir: path.join(currentSessionDir, crypto.randomUUID()),
        allowStripLeadingLayoutIndent,
        comEnginePriority,
      });
    },
  );

  ipcMain.handle(
    'duanwen:ingest-txt-file',
    (_event, filePath: string, allowStripLeadingLayoutIndent = true, profileId = 'gbt-9704-2012') =>
      daemon.call('doc.ingest', {
        sourceType: 'txt',
        filePath,
        profileId,
        allowStripLeadingLayoutIndent,
      }),
  );

  ipcMain.handle('duanwen:pick-source-file', async () => {
    const res = await dialog.showOpenDialog({
      title: '打开文档或端文项目',
      properties: ['openFile'],
      filters: [
        { name: '全部支持格式（公文 / 项目）', extensions: ['docx', 'doc', 'md', 'txt', 'gdoc'] },
        { name: 'Word 文档', extensions: ['docx', 'doc'] },
        { name: 'Markdown / 纯文本', extensions: ['md', 'txt'] },
        { name: '端文项目文件', extensions: ['gdoc'] },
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

  ipcMain.handle('duanwen:import-profile-text', (_event, content: string) =>
    daemon.call('profile.import', { content }),
  );

  ipcMain.handle('duanwen:delete-profile', (_event, profileId: string) =>
    daemon.call('profile.delete', { profileId }),
  );

  ipcMain.handle(
    'duanwen:apply-review-fix',
    (_event, ir: unknown, fixId: string, action: 'accept' | 'ignore') =>
      daemon.call('doc.apply_review_fix', { ir, fixId, action }),
  );

  ipcMain.handle(
    'duanwen:apply-review-fixes-batch',
    (_event, ir: unknown, fixIds: string[], action: 'accept' | 'ignore') =>
      daemon.call('doc.apply_review_fixes_batch', { ir, fixIds, action }),
  );

  ipcMain.handle('duanwen:reclassify-doc', (_event, ir: unknown, profileId: string) =>
    daemon.call('doc.reclassify', { ir, profileId }),
  );

  ipcMain.handle('duanwen:set-incognito', (_event, enabled: boolean) => {
    incognitoMode = Boolean(enabled);
    if (incognitoMode) {
      fs.rmSync(getAutosaveDir(), { recursive: true, force: true });
    }
    return { incognito: incognitoMode };
  });

  ipcMain.handle('duanwen:check-autosave', () => {
    const draftPath = getAutosaveDraftPath();
    return { hasDraft: fs.existsSync(draftPath) };
  });

  ipcMain.handle('duanwen:restore-autosave', () => {
    const draftPath = getAutosaveDraftPath();
    if (!fs.existsSync(draftPath)) {
      return null;
    }
    return daemon.call('doc.open_snapshot', {
      filePath: draftPath,
      sessionDir: path.join(currentSessionDir, crypto.randomUUID()),
    });
  });

  ipcMain.handle('duanwen:discard-autosave', () => {
    fs.rmSync(getAutosaveDraftPath(), { force: true });
    return { discarded: true };
  });

  ipcMain.handle('duanwen:autosave-draft', (_event, ir: unknown, sessionDir?: string) => {
    if (incognitoMode) {
      return { skipped: true };
    }
    const draftPath = getAutosaveDraftPath();
    fs.mkdirSync(getAutosaveDir(), { recursive: true });
    return daemon.call('doc.save_snapshot', {
      ir,
      outputPath: draftPath,
      ...(sessionDir ? { sessionDir } : {}),
    });
  });

  ipcMain.handle('duanwen:save-project', async (_event, ir: unknown, sessionDir?: string) => {
    const res = await dialog.showSaveDialog({
      title: '保存项目文件',
      defaultPath: '端文项目备份.gdoc',
      filters: [{ name: '端文项目文件', extensions: ['gdoc'] }],
    });
    if (res.canceled || !res.filePath) {
      return null;
    }
    return daemon.call('doc.save_snapshot', {
      ir,
      outputPath: res.filePath,
      ...(sessionDir ? { sessionDir } : {}),
    });
  });

  ipcMain.handle('duanwen:open-project', async () => {
    const res = await dialog.showOpenDialog({
      title: '打开项目文件',
      properties: ['openFile'],
      filters: [{ name: '端文项目文件', extensions: ['gdoc'] }],
    });
    if (res.canceled || res.filePaths.length === 0) {
      return null;
    }
    return daemon.call('doc.open_snapshot', {
      filePath: res.filePaths[0],
      sessionDir: path.join(currentSessionDir, crypto.randomUUID()),
    });
  });

  ipcMain.handle('duanwen:pick-attachment-file', async () => {
    const res = await dialog.showOpenDialog({
      title: '选择附件文件',
      properties: ['openFile'],
      filters: [
        { name: '常用附件（表格 / 图片 / 文档）', extensions: ['xlsx', 'xls', 'png', 'jpg', 'jpeg', 'docx', 'pdf'] },
        { name: '所有文件', extensions: ['*'] },
      ],
    });
    if (res.canceled || res.filePaths.length === 0) {
      return null;
    }
    return res.filePaths[0];
  });

  ipcMain.handle(
    'duanwen:add-attachment',
    (_event, ir: unknown, filePath: string, sessionDir?: string) =>
      daemon.call('attachment.add', {
        ir,
        filePath,
        sessionDir: sessionDir || path.join(currentSessionDir, crypto.randomUUID()),
      }),
  );

  ipcMain.handle('duanwen:sync-attachments', (_event, ir: unknown) =>
    daemon.call('attachment.sync', { ir }),
  );

  ipcMain.handle('duanwen:preview-pages', async (_event, ir: unknown, sessionDir?: string) => {
    const res = await daemon.call<{
      pdfPath: string;
      pageCount: number;
      isOddPages: boolean;
      engineUsed: string;
      oddPageWarning?: string | null;
    }>('doc.preview_pages', {
      ir,
      ...(sessionDir ? { sessionDir } : {}),
    });
    let pdfBytes: Uint8Array | undefined;
    let pdfUrl: string | undefined;
    if (res?.pdfPath) {
      try {
        pdfUrl = pathToFileURL(res.pdfPath).toString();
      } catch {
        // fallback to renderer encoding
      }
      try {
        if (fs.existsSync(res.pdfPath)) {
          const buf = fs.readFileSync(res.pdfPath);
          pdfBytes = new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength);
        }
      } catch {
        // fallback to file URL
      }
    }
    return {
      ...res,
      ...(pdfUrl ? { pdfUrl } : {}),
      ...(pdfBytes ? { pdfBytes } : {}),
    };
  });

  ipcMain.handle('duanwen:open-file-external', async (_event, filePath: string) => {
    if (!filePath || !fs.existsSync(filePath)) {
      return { ok: false, error: '目标文件不存在' };
    }
    const err = await shell.openPath(filePath);
    return err ? { ok: false, error: err } : { ok: true };
  });

  ipcMain.handle(
    'duanwen:export-docx',
    async (_event, ir: unknown, defaultFileName?: string, sessionDir?: string) => {
      const res = await dialog.showSaveDialog({
        title: '导出排版成品',
        defaultPath: defaultFileName || '未命名文档_端文排版.docx',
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

function resolveBrandAssetPath(fileName: string): string | undefined {
  const resourcesPath = (process as NodeJS.Process & { resourcesPath?: string }).resourcesPath;
  const candidates = [
    resourcesPath ? path.join(resourcesPath, 'brand', fileName) : '',
    path.resolve(__dirname, '../../../../assets/brand', fileName),
    path.resolve(__dirname, '../../dist-renderer/brand', fileName),
  ];
  return candidates.find((p) => p && fs.existsSync(p));
}

function createSplashWindow(iconPath?: string): BrowserWindow | null {
  const splashImg = resolveBrandAssetPath('duanwen-splash-dark-16x9.png');
  if (!splashImg) {
    return null;
  }
  const splash = new BrowserWindow({
    width: 640,
    height: 360,
    frame: false,
    resizable: false,
    alwaysOnTop: true,
    backgroundColor: '#1E293B',
    icon: iconPath,
    show: true,
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });
  const imgUrl = `file:///${splashImg.replace(/\\/g, '/')}`;
  const html = `<!doctype html><html><body style="margin:0;background:#1E293B;overflow:hidden;"><img src="${imgUrl}" style="width:100vw;height:100vh;object-fit:cover;display:block;"/></body></html>`;
  void splash.loadURL(`data:text/html;charset=utf-8,${encodeURIComponent(html)}`);
  return splash;
}

function createMainWindow(): BrowserWindow {
  const iconPath = resolveBrandAssetPath('duanwen.ico');
  const splash = createSplashWindow(iconPath);

  const win = new BrowserWindow({
    width: 1280,
    height: 840,
    minWidth: 960,
    minHeight: 640,
    title: '端文（Duanwen）',
    backgroundColor: '#FAF9F6',
    icon: iconPath,
    autoHideMenuBar: true,
    show: false,
    webPreferences: {
      preload: path.join(__dirname, '../preload/index.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      plugins: true,
    },
  });
  win.removeMenu();

  win.once('ready-to-show', () => {
    if (splash && !splash.isDestroyed()) {
      splash.close();
    }
    win.show();
  });

  if (devServerUrl) {
    void win.loadURL(devServerUrl);
  } else {
    void win.loadFile(path.resolve(__dirname, '../../dist-renderer/index.html'));
  }

  return win;
}

app.whenReady().then(() => {
  Menu.setApplicationMenu(null);
  cleanupOrphanSessions(sessionsRoot, currentSessionId);
  fs.mkdirSync(currentSessionDir, { recursive: true });
  registerSecurityHandlers();
  daemon.start();
  registerIpcHandlers();
  createMainWindow();
});

app.on('before-quit', () => {
  daemon.stop();
  if (incognitoMode) {
    purgeIncognitoArtifacts(currentSessionDir, getAutosaveDir());
  } else {
    fs.rmSync(currentSessionDir, { recursive: true, force: true });
  }
});

app.on('window-all-closed', () => {
  app.quit();
});
