import { contextBridge, ipcRenderer, webUtils } from 'electron';

const duanwenApi = {
  inspectEnv: (profileId?: string, comEnginePriority?: string) =>
    ipcRenderer.invoke('duanwen:inspect-env', profileId, comEnginePriority),
  installUserFonts: (profileId?: string) =>
    ipcRenderer.invoke('duanwen:install-user-fonts', profileId),
  listProfiles: () => ipcRenderer.invoke('duanwen:list-profiles'),
  importProfile: () => ipcRenderer.invoke('duanwen:import-profile'),
  importProfileText: (content: string) =>
    ipcRenderer.invoke('duanwen:import-profile-text', content),
  deleteProfile: (profileId: string) =>
    ipcRenderer.invoke('duanwen:delete-profile', profileId),
  ingestText: (text: string, allowStripLeadingLayoutIndent = true, profileId?: string) =>
    ipcRenderer.invoke('duanwen:ingest-text', text, allowStripLeadingLayoutIndent, profileId),
  ingestFile: (
    filePath: string,
    allowStripLeadingLayoutIndent = true,
    comEnginePriority?: string,
    profileId?: string,
  ) =>
    ipcRenderer.invoke(
      'duanwen:ingest-file',
      filePath,
      allowStripLeadingLayoutIndent,
      comEnginePriority,
      profileId,
    ),
  ingestTxtFile: (filePath: string, allowStripLeadingLayoutIndent = true, profileId?: string) =>
    ipcRenderer.invoke('duanwen:ingest-txt-file', filePath, allowStripLeadingLayoutIndent, profileId),
  pickSourceFile: () => ipcRenderer.invoke('duanwen:pick-source-file'),
  pickTxtFile: () => ipcRenderer.invoke('duanwen:pick-txt-file'),
  applyReviewFix: (ir: unknown, fixId: string, action: 'accept' | 'ignore') =>
    ipcRenderer.invoke('duanwen:apply-review-fix', ir, fixId, action),
  applyReviewFixesBatch: (ir: unknown, fixIds: string[], action: 'accept' | 'ignore') =>
    ipcRenderer.invoke('duanwen:apply-review-fixes-batch', ir, fixIds, action),
  reclassifyDocument: (ir: unknown, profileId: string) =>
    ipcRenderer.invoke('duanwen:reclassify-doc', ir, profileId),
  saveProject: (ir: unknown, sessionDir?: string) =>
    ipcRenderer.invoke('duanwen:save-project', ir, sessionDir),
  openProject: () => ipcRenderer.invoke('duanwen:open-project'),
  autosaveDraft: (ir: unknown, sessionDir?: string) =>
    ipcRenderer.invoke('duanwen:autosave-draft', ir, sessionDir),
  checkAutosave: () => ipcRenderer.invoke('duanwen:check-autosave'),
  restoreAutosave: () => ipcRenderer.invoke('duanwen:restore-autosave'),
  discardAutosave: () => ipcRenderer.invoke('duanwen:discard-autosave'),
  setIncognito: (enabled: boolean) => ipcRenderer.invoke('duanwen:set-incognito', enabled),
  pickAttachmentFile: () => ipcRenderer.invoke('duanwen:pick-attachment-file'),
  addAttachment: (ir: unknown, filePath: string, sessionDir?: string) =>
    ipcRenderer.invoke('duanwen:add-attachment', ir, filePath, sessionDir),
  syncAttachments: (ir: unknown) => ipcRenderer.invoke('duanwen:sync-attachments', ir),
  previewPages: (ir: unknown, sessionDir?: string) =>
    ipcRenderer.invoke('duanwen:preview-pages', ir, sessionDir),
  openFileExternal: (filePath: string) =>
    ipcRenderer.invoke('duanwen:open-file-external', filePath),
  getPathForFile: (file: File) => {
    try {
      return webUtils.getPathForFile(file);
    } catch {
      return '';
    }
  },
  exportDocx: (ir: unknown, defaultFileName?: string, sessionDir?: string) =>
    ipcRenderer.invoke('duanwen:export-docx', ir, defaultFileName, sessionDir),
};

contextBridge.exposeInMainWorld('duanwenApi', duanwenApi);
