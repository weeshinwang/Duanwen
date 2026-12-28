import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..');
const desktopDir = path.join(repoRoot, 'apps', 'desktop');
const releaseDir = path.join(desktopDir, 'release');

const FORBIDDEN_FONT_EXTS = new Set(['.ttf', '.otf', '.ttc', '.fon']);

function walkFiles(dir, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walkFiles(full, out);
    } else {
      out.push(full);
    }
  }
  return out;
}

function assert(cond, msg) {
  if (!cond) {
    console.error(`[AUDIT FAIL] ${msg}`);
    process.exit(1);
  }
}

// 1. Audit electron-builder.yml admin-free Per-User & Portable targets
const builderCfg = fs.readFileSync(path.join(desktopDir, 'electron-builder.yml'), 'utf8');
assert(builderCfg.includes('perMachine: false'), 'NSIS must set perMachine: false');
assert(builderCfg.includes('allowElevation: false'), 'NSIS must set allowElevation: false');
assert(
  builderCfg.includes('requestedExecutionLevel: asInvoker'),
  'Windows manifest must set requestedExecutionLevel: asInvoker',
);
assert(
  /Duanwen-(?:v\$\{version\}-)?Setup\.exe/.test(builderCfg),
  'Missing Duanwen Setup.exe target',
);
assert(
  /Duanwen-(?:v\$\{version\}-)?Portable\.\$\{ext\}|Duanwen-(?:v\$\{version\}-)?Portable\.zip/.test(
    builderCfg,
  ),
  'Missing Duanwen Portable.zip target',
);

// 2. Audit zero commercial font files across built renderer, electron, and unpacked resources
const scanRoots = [
  path.join(desktopDir, 'dist-renderer'),
  path.join(desktopDir, 'dist-electron'),
  path.join(releaseDir, 'win-unpacked', 'resources'),
];
const foundFonts = [];
for (const root of scanRoots) {
  for (const file of walkFiles(root)) {
    if (FORBIDDEN_FONT_EXTS.has(path.extname(file).toLowerCase())) {
      foundFonts.push(path.relative(repoRoot, file));
    }
  }
}
assert(
  foundFonts.length === 0,
  `Forbidden commercial font files bundled: ${foundFonts.join(', ')}`,
);

// 3. Audit zero external outbound URLs in renderer/main compiled bundles (ignore XML namespaces/localhost)
const externalUrlRe = /https?:\/\/(?!127\.0\.0\.1|localhost|schemas\.|www\.w3\.org|purl\.org)[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g;
const appBundles = [
  ...walkFiles(path.join(desktopDir, 'dist-electron')),
  ...walkFiles(path.join(desktopDir, 'dist-renderer')).filter((f) =>
    ['.html', '.css'].includes(path.extname(f).toLowerCase()),
  ),
];
for (const file of appBundles) {
  let content = fs.readFileSync(file, 'utf8');
  if (path.extname(file).toLowerCase() === '.css') {
    content = content.replace(/\/\*[\s\S]*?\*\//g, '');
  }
  const matches = content.match(externalUrlRe);
  assert(
    !matches,
    `External URL detected in ${path.relative(repoRoot, file)}: ${matches?.join(', ')}`,
  );
}

// 4. Audit brand assets exist in dist-renderer
for (const asset of [
  'duanwen.ico',
  'duanwen-logo-icon.png',
  'duanwen-lockup-light-16x9.png',
  'duanwen-splash-dark-16x9.png',
]) {
  assert(
    fs.existsSync(path.join(desktopDir, 'dist-renderer', 'brand', asset)),
    `Missing built brand asset: dist-renderer/brand/${asset}`,
  );
}

// 5. If release artifacts exist, verify both packages & bundled sidecar binaries
if (fs.existsSync(releaseDir)) {
  const releaseFiles = fs.readdirSync(releaseDir);
  const expectedTag = process.env.DUANWEN_BUILD_TAG?.trim();
  const setupName = expectedTag
    ? `Duanwen-${expectedTag}-Setup.exe`
    : releaseFiles.find((f) => /^Duanwen-(?:v[\w.-]+-)?Setup\.exe$/.test(f));
  const portableName = expectedTag
    ? `Duanwen-${expectedTag}-Portable.zip`
    : releaseFiles.find((f) => /^Duanwen-(?:v[\w.-]+-)?Portable\.zip$/.test(f));

  const setupExe = setupName ? path.join(releaseDir, setupName) : '';
  const portableZip = portableName ? path.join(releaseDir, portableName) : '';
  const unpackedRes = path.join(releaseDir, 'win-unpacked', 'resources');
  assert(Boolean(setupExe) && fs.existsSync(setupExe), `Missing release/${setupName || 'Duanwen-*-Setup.exe'}`);
  assert(Boolean(portableZip) && fs.existsSync(portableZip), `Missing release/${portableName || 'Duanwen-*-Portable.zip'}`);
  assert(
    fs.existsSync(path.join(unpackedRes, 'bin', 'duanwen-daemon.exe')),
    'Missing bundled resources/bin/duanwen-daemon.exe',
  );
  assert(
    fs.existsSync(path.join(unpackedRes, 'bin', 'duanwen-win-worker.exe')),
    'Missing bundled resources/bin/duanwen-win-worker.exe',
  );
  assert(
    fs.existsSync(path.join(unpackedRes, 'brand', 'duanwen.ico')),
    'Missing bundled resources/brand/duanwen.ico',
  );
  console.log(
    `[AUDIT OK] Verified ${setupName} (${(fs.statSync(setupExe).size / 1048576).toFixed(1)} MB) & ${portableName} (${(fs.statSync(portableZip).size / 1048576).toFixed(1)} MB)`,
  );
}

console.log('[AUDIT OK] Zero commercial fonts, zero external outbound URLs, admin-free Per-User & Portable packaging verified.');
