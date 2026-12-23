import { contextBridge, ipcRenderer } from 'electron';

const duanwenApi = {
  inspectEnv: (profileId?: string) => ipcRenderer.invoke('duanwen:inspect-env', profileId),
  listProfiles: () => ipcRenderer.invoke('duanwen:list-profiles'),
  importProfile: () => ipcRenderer.invoke('duanwen:import-profile'),
  ingestText: (text: string, allowStripLeadingLayoutIndent = true) =>
    ipcRenderer.invoke('duanwen:ingest-text', text, allowStripLeadingLayoutIndent),
  ingestFile: (filePath: string, allowStripLeadingLayoutIndent = true) =>
    ipcRenderer.invoke('duanwen:ingest-file', filePath, allowStripLeadingLayoutIndent),
  ingestTxtFile: (filePath: string, allowStripLeadingLayoutIndent = true) =>
    ipcRenderer.invoke('duanwen:ingest-txt-file', filePath, allowStripLeadingLayoutIndent),
  pickSourceFile: () => ipcRenderer.invoke('duanwen:pick-source-file'),
  pickTxtFile: () => ipcRenderer.invoke('duanwen:pick-txt-file'),
  applyReviewFix: (ir: unknown, fixId: string, action: 'accept' | 'ignore') =>
    ipcRenderer.invoke('duanwen:apply-review-fix', ir, fixId, action),
  exportDocx: (ir: unknown, defaultFileName?: string, sessionDir?: string) =>
    ipcRenderer.invoke('duanwen:export-docx', ir, defaultFileName, sessionDir),
};

contextBridge.exposeInMainWorld('duanwenApi', duanwenApi);
