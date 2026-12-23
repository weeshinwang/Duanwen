import { contextBridge, ipcRenderer } from 'electron';

const duanwenApi = {
  inspectEnv: (profileId?: string) => ipcRenderer.invoke('duanwen:inspect-env', profileId),
  ingestText: (text: string, allowStripLeadingLayoutIndent = true) =>
    ipcRenderer.invoke('duanwen:ingest-text', text, allowStripLeadingLayoutIndent),
  ingestTxtFile: (filePath: string, allowStripLeadingLayoutIndent = true) =>
    ipcRenderer.invoke('duanwen:ingest-txt-file', filePath, allowStripLeadingLayoutIndent),
  pickTxtFile: () => ipcRenderer.invoke('duanwen:pick-txt-file'),
  exportDocx: (ir: unknown, defaultFileName?: string) =>
    ipcRenderer.invoke('duanwen:export-docx', ir, defaultFileName),
};

contextBridge.exposeInMainWorld('duanwenApi', duanwenApi);
