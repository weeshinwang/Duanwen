import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { resolveBuildTag } from './resolve-build-tag.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const desktopDir = path.resolve(__dirname, '..', 'apps', 'desktop');
const buildTag = resolveBuildTag();

console.log(`[package:win] Resolved build tag: ${buildTag}`);

function runPnpm(args) {
  const pnpmBin = process.platform === 'win32' ? 'pnpm.cmd' : 'pnpm';
  const res = spawnSync(pnpmBin, args, {
    cwd: desktopDir,
    stdio: 'inherit',
    shell: process.platform === 'win32',
    env: {
      ...process.env,
      DUANWEN_BUILD_TAG: buildTag,
    },
  });
  if (res.error) {
    console.error(res.error);
    process.exit(1);
  }
  if (res.status !== 0) {
    process.exit(res.status ?? 1);
  }
}

runPnpm(['run', 'build']);
runPnpm([
  'exec',
  'electron-builder',
  '--win',
  '--config',
  'electron-builder.yml',
  `-c.win.artifactName=Duanwen-${buildTag}-Portable.zip`,
  `-c.nsis.artifactName=Duanwen-${buildTag}-Setup.exe`,
]);
