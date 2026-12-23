import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { DaemonSidecarClient } from '../main/sidecar';

const exeName = process.platform === 'win32' ? 'duanwen-daemon.exe' : 'duanwen-daemon';
const debugDaemonPath = path.resolve(__dirname, '../../../target/debug', exeName);

describe('Electron Main ↔ duanwen-daemon 实机 NDJSON Sidecar 通信', () => {
  it.skipIf(!fs.existsSync(debugDaemonPath))(
    '通过真实 stdin/stdout NDJSON 完成导入、BY/XZ-41-A-2020 导出与阶段 6.5 校验',
    async () => {
      const client = new DaemonSidecarClient(debugDaemonPath);
      const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'duanwen-sidecar-e2e-'));
      const outPath = path.join(tmpDir, 'result.docx');

      try {
        const ingest = await client.call<{
          ir: {
            schemaVersion: string;
            sourceFingerprint: { visibleCharCount: number };
            bodyBlocks: Array<{ role: string; content: string }>;
          };
        }>('doc.ingest', {
          sourceType: 'clipboard',
          text: '关于开展设备巡检的通知\n一、工作目标\n各班组按时完成日常巡检记录。',
          profileId: 'by-xz-41-a-2020',
          allowStripLeadingLayoutIndent: true,
        });

        expect(ingest.ir.schemaVersion).toBe('1.2.0');
        expect(ingest.ir.bodyBlocks[0].role).toBe('main_title');
        expect(ingest.ir.bodyBlocks[1].role).toBe('h1');

        const exported = await client.call<{
          outputPath: string;
          integrityReport: { visibleCharCount: number };
        }>('doc.export', {
          ir: ingest.ir,
          outputPath: outPath,
        });

        expect(exported.integrityReport.visibleCharCount).toBe(
          ingest.ir.sourceFingerprint.visibleCharCount,
        );
        expect(fs.existsSync(outPath)).toBe(true);
      } finally {
        client.stop();
        fs.rmSync(tmpDir, { recursive: true, force: true });
      }
    },
  );
});
