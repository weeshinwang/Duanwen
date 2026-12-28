import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..');
const desktopPkgRel = 'apps/desktop/package.json';
const desktopPkgAbs = path.join(repoRoot, desktopPkgRel);

function git(args) {
  try {
    return execFileSync('git', args, {
      cwd: repoRoot,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    }).trim();
  } catch {
    return null;
  }
}

function readVersionAtRef(ref) {
  const raw = git(['show', `${ref}:${desktopPkgRel}`]);
  if (!raw) return null;
  try {
    const parsed = JSON.parse(raw);
    return typeof parsed.version === 'string' ? parsed.version.trim() : null;
  } catch {
    return null;
  }
}

export function resolveBuildTag(env = process.env) {
  if (env.DUANWEN_BUILD_TAG && env.DUANWEN_BUILD_TAG.trim()) {
    return env.DUANWEN_BUILD_TAG.trim();
  }

  const pkg = JSON.parse(fs.readFileSync(desktopPkgAbs, 'utf8'));
  const version = String(pkg.version || '0.0.0').trim();
  const baseTag = version.startsWith('v') ? version : `v${version}`;

  const githubRef = env.GITHUB_REF || '';
  if (githubRef.startsWith('refs/tags/v')) {
    return githubRef.slice('refs/tags/'.length);
  }

  // Determine comparison ref to check whether the version was bumped
  let previousVersion = null;
  const baseRef = env.GITHUB_BASE_REF;
  if (baseRef) {
    previousVersion =
      readVersionAtRef(`origin/${baseRef}`) || readVersionAtRef(baseRef);
  }
  if (!previousVersion) {
    previousVersion = readVersionAtRef('HEAD~1');
  }

  // If version matches an existing tag for this version (e.g., v1.0.2 already released),
  // also treat it as not upgraded when HEAD is not that exact tag.
  const versionTagExists = Boolean(git(['rev-parse', '--verify', '--quiet', `refs/tags/${baseTag}`]));
  const versionUpgraded =
    previousVersion !== null && previousVersion !== version && !versionTagExists;

  if (versionUpgraded) {
    return baseTag;
  }

  const shortSha =
    (env.DUANWEN_COMMIT_SHA ? env.DUANWEN_COMMIT_SHA.slice(0, 7) : null) ||
    (env.GITHUB_SHA ? env.GITHUB_SHA.slice(0, 7) : null) ||
    git(['rev-parse', '--short=7', 'HEAD']) ||
    'local';
  return `${baseTag}-${shortSha}`;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.stdout.write(`${resolveBuildTag()}\n`);
}
