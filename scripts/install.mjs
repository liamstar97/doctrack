#!/usr/bin/env node

import { createHash } from 'node:crypto';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const DEFAULT_RELEASE_BASE = 'https://github.com/Imminent-Latency/doctrack/releases';
const REPO_GIT_URL = 'https://github.com/Imminent-Latency/doctrack.git';

function printHelp() {
  console.log(`doctrack single-command installer

USAGE:
    npx github:Imminent-Latency/doctrack [OPTIONS]
    node scripts/install.mjs [OPTIONS]

OPTIONS:
    -g, --global        Install the Agent Skill into ~/.agents/skills/doctrack/
                        (default: ./.agents/skills/doctrack/ in current directory)
    --no-lsp            Skip installing doctrack-lsp
    --binaries-only     Install binaries only (skip installing the Agent Skill)
    --skill-only        Copy the bundled Agent Skill without downloading binaries
    --bin-dir <DIR>     Install directory for binaries (default: ~/.local/bin)
    --version <TAG>     Install a specific release tag (default: latest release)
    --force             Replace an existing symlinked skill directory
    -h, --help          Show this help message

ENVIRONMENT:
    DOCTRACK_INSTALL_DIR        Override default ~/.local/bin install directory
    DOCTRACK_VERSION            Pin release tag
    DOCTRACK_GLOBAL             Set to 1/true for global skill install
    DOCTRACK_NO_LSP             Set to 1/true to skip doctrack-lsp
    DOCTRACK_BINARIES_ONLY      Set to 1/true to skip skill installation
    DOCTRACK_RELEASE_BASE_URL   Override GitHub Releases base URL`);
}

function isTruthyEnv(name) {
  const val = process.env[name];
  if (!val) return false;
  return ['1', 'true', 'yes', 'on'].includes(val.toLowerCase());
}

function parseArgs(argv) {
  const opts = {
    global: isTruthyEnv('DOCTRACK_GLOBAL'),
    noLsp: isTruthyEnv('DOCTRACK_NO_LSP'),
    binariesOnly: isTruthyEnv('DOCTRACK_BINARIES_ONLY'),
    skillOnly: false,
    binDir: process.env.DOCTRACK_INSTALL_DIR || '',
    version: process.env.DOCTRACK_VERSION || '',
    force: false,
    help: false,
  };

  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    switch (arg) {
      case '-g':
      case '--global':
        opts.global = true;
        break;
      case '--no-lsp':
        opts.noLsp = true;
        break;
      case '--binaries-only':
        opts.binariesOnly = true;
        break;
      case '--skill-only':
        opts.skillOnly = true;
        break;
      case '--force':
        opts.force = true;
        break;
      case '-h':
      case '--help':
        opts.help = true;
        break;
      case '--bin-dir': {
        const val = argv[++i];
        if (!val) fail('`--bin-dir` requires a directory path');
        opts.binDir = val;
        break;
      }
      case '--version': {
        const val = argv[++i];
        if (!val) fail('`--version` requires a release tag');
        opts.version = val;
        break;
      }
      default:
        fail(`Unknown option: ${arg}`);
    }
  }

  return opts;
}

function fail(msg) {
  console.error(`doctrack-installer: ${msg}`);
  process.exit(1);
}

function detectTarget() {
  const plat = process.platform;
  const arch = process.arch;

  if (plat === 'darwin') {
    if (arch === 'arm64') return { target: 'aarch64-apple-darwin', ext: 'tar.gz', isWin: false };
    if (arch === 'x64') {
      try {
        const translated = execFileSync('sysctl', ['-n', 'sysctl.proc_translated'], {
          encoding: 'utf8',
          stdio: ['ignore', 'pipe', 'ignore'],
        }).trim();
        if (translated === '1') {
          return { target: 'aarch64-apple-darwin', ext: 'tar.gz', isWin: false };
        }
      } catch {
        // Native Intel Mac
      }
      return { target: 'x86_64-apple-darwin', ext: 'tar.gz', isWin: false };
    }
  } else if (plat === 'linux') {
    const isMusl = (() => {
      if (fs.existsSync('/etc/alpine-release')) return true;
      const ldd = spawnSync('ldd', ['--version'], { encoding: 'utf8' });
      const text = `${ldd.stdout || ''}${ldd.stderr || ''}`.toLowerCase();
      return text.includes('musl');
    })();
    if (isMusl) return null;
    if (arch === 'x64') return { target: 'x86_64-unknown-linux-gnu', ext: 'tar.gz', isWin: false };
    if (arch === 'arm64') return { target: 'aarch64-unknown-linux-gnu', ext: 'tar.gz', isWin: false };
  } else if (plat === 'win32') {
    if (arch === 'x64') return { target: 'x86_64-pc-windows-msvc', ext: 'zip', isWin: true };
  }

  return null;
}

function normalizeTag(raw) {
  const trimmed = raw.trim();
  return trimmed.startsWith('v') ? trimmed : `v${trimmed}`;
}

async function resolveLatestTag(baseUrl) {
  const latestUrl = `${baseUrl}/latest`;
  const res = await fetch(latestUrl, {
    redirect: 'follow',
    headers: { 'User-Agent': 'doctrack-installer' },
  });
  if (!res.ok) {
    throw new Error(`HTTP ${res.status} resolving ${latestUrl}`);
  }
  const finalUrl = res.url.replace(/\/+$/, '');
  const idx = finalUrl.lastIndexOf('/tag/');
  if (idx !== -1) {
    const tag = finalUrl.slice(idx + '/tag/'.length);
    if (tag && !tag.includes('/')) {
      return tag;
    }
  }
  throw new Error(`Could not extract release tag from redirected URL: ${res.url}`);
}

async function downloadBuffer(url) {
  const res = await fetch(url, {
    redirect: 'follow',
    headers: { 'User-Agent': 'doctrack-installer' },
  });
  if (!res.ok) {
    throw new Error(`HTTP ${res.status} downloading ${url}`);
  }
  return Buffer.from(await res.arrayBuffer());
}

function expectedSha256(checksumsText, archiveName) {
  for (const line of checksumsText.split(/\r?\n/)) {
    const parts = line.trim().split(/\s+/);
    if (parts.length < 2) continue;
    const hash = parts[0].toLowerCase();
    const file = parts[1].replace(/^\*/, '');
    if (file === archiveName || file.endsWith(`/${archiveName}`)) {
      return hash;
    }
  }
  return null;
}

function installBinaryAtomic(srcPath, destPath, isWin) {
  fs.mkdirSync(path.dirname(destPath), { recursive: true });
  if (isWin) {
    const oldPath = `${destPath}.old`;
    try {
      fs.rmSync(oldPath, { force: true });
    } catch {
      // ignore
    }
    if (fs.existsSync(destPath)) {
      try {
        fs.renameSync(destPath, oldPath);
      } catch {
        // ignore if locked; copyFileSync below will report if fatal
      }
    }
    fs.copyFileSync(srcPath, destPath);
    return;
  }

  const tmpDest = path.join(
    path.dirname(destPath),
    `.${path.basename(destPath)}.tmp.${process.pid}`,
  );
  fs.copyFileSync(srcPath, tmpDest);
  fs.chmodSync(tmpDest, 0o755);
  fs.renameSync(tmpDest, destPath);
}

function hasCargo() {
  const res = spawnSync('cargo', ['--version'], { stdio: 'ignore' });
  return res.status === 0;
}

function cargoInstallFallback(noLsp) {
  console.log('Falling back to building from source via `cargo install`...');
  const crates = noLsp ? ['doctrack'] : ['doctrack', 'dt-lsp'];
  for (const crateName of crates) {
    const res = spawnSync('cargo', ['install', '--git', REPO_GIT_URL, crateName, '--force'], {
      stdio: 'inherit',
    });
    if (res.status !== 0) {
      fail(`cargo install failed for ${crateName}`);
    }
  }
  const cargoBin = process.env.CARGO_HOME
    ? path.join(process.env.CARGO_HOME, 'bin')
    : path.join(os.homedir(), '.cargo', 'bin');
  return cargoBin;
}

function copySkillFromRepo(opts) {
  const here = path.dirname(fileURLToPath(import.meta.url));
  const bundledSkill = path.resolve(here, '..', 'skills', 'doctrack');
  if (!fs.existsSync(path.join(bundledSkill, 'SKILL.md'))) {
    fail(`Bundled skill directory not found at ${bundledSkill}`);
  }

  const targetDir = opts.global
    ? path.join(os.homedir(), '.agents', 'skills', 'doctrack')
    : path.join(process.cwd(), '.agents', 'skills', 'doctrack');

  try {
    const st = fs.lstatSync(targetDir);
    if (st.isSymbolicLink()) {
      if (!opts.force) {
        console.log(
          `Skipped symlinked skill directory at ${targetDir}. Pass --force to replace it.`,
        );
        return;
      }
      fs.rmSync(targetDir, { recursive: true, force: true });
    }
  } catch {
    // Does not exist yet
  }

  fs.mkdirSync(targetDir, { recursive: true });
  fs.cpSync(bundledSkill, targetDir, { recursive: true, force: true });
  console.log(`Installed doctrack Agent Skill into ${targetDir}`);
}

function reportPathGuidance(binDir, isWin) {
  const pathEnv = process.env.PATH || '';
  const resolvedBinDir = path.resolve(binDir);
  const pathEntries = pathEnv.split(path.delimiter).filter(Boolean);
  const resolvedEntries = pathEntries.map((entry) => path.resolve(entry));

  const cliName = isWin ? 'doctrack.exe' : 'doctrack';
  const expectedCli = path.join(resolvedBinDir, cliName);

  for (const entry of resolvedEntries) {
    if (entry === resolvedBinDir) break;
    const candidate = path.join(entry, cliName);
    if (fs.existsSync(candidate) && candidate !== expectedCli) {
      console.log(
        `\nWarning: ${candidate} appears earlier in PATH and may shadow ${expectedCli}.`,
      );
      break;
    }
  }

  if (!resolvedEntries.includes(resolvedBinDir)) {
    console.log(`\nNote: ${binDir} is not currently on your PATH.`);
    if (isWin) {
      console.log(`Add it in PowerShell with:`);
      console.log(`  [Environment]::SetEnvironmentVariable("Path", "$env:Path;${binDir}", "User")`);
    } else {
      const shell = path.basename(process.env.SHELL || 'sh');
      const rcFile =
        shell === 'zsh' ? '~/.zshrc' : shell === 'bash' ? '~/.bashrc' : 'your shell profile';
      console.log(`Add it to ${rcFile}:`);
      console.log(`  export PATH="${binDir}:$PATH"`);
    }
  }
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (opts.help) {
    printHelp();
    return;
  }

  if (opts.skillOnly) {
    copySkillFromRepo(opts);
    return;
  }

  const baseUrl = (process.env.DOCTRACK_RELEASE_BASE_URL || DEFAULT_RELEASE_BASE).replace(
    /\/+$/,
    '',
  );
  const binDir = path.resolve(opts.binDir || path.join(os.homedir(), '.local', 'bin'));
  const platformInfo = detectTarget();

  let installedBinDir = binDir;
  let isWin = process.platform === 'win32';

  if (!platformInfo) {
    if (!hasCargo()) {
      fail(
        `No prebuilt binary available for ${process.platform}/${process.arch} (glibc Linux, macOS, or Windows x64 required) and cargo was not found.`,
      );
    }
    installedBinDir = cargoInstallFallback(opts.noLsp);
  } else {
    isWin = platformInfo.isWin;
    let tag;
    try {
      tag = opts.version ? normalizeTag(opts.version) : await resolveLatestTag(baseUrl);
    } catch (err) {
      if (!opts.version && hasCargo()) {
        console.warn(`Could not resolve GitHub release (${err.message}).`);
        installedBinDir = cargoInstallFallback(opts.noLsp);
      } else {
        fail(`Failed to resolve release tag: ${err.message}`);
      }
    }

    if (tag) {
      const folderName = `doctrack-${tag}-${platformInfo.target}`;
      const archiveName = `${folderName}.${platformInfo.ext}`;
      const archiveUrl = `${baseUrl}/download/${tag}/${archiveName}`;
      const checksumsUrl = `${baseUrl}/download/${tag}/checksums.txt`;

      console.log(`Downloading ${archiveName} (${tag})...`);
      const [archiveBuf, checksumsBuf] = await Promise.all([
        downloadBuffer(archiveUrl),
        downloadBuffer(checksumsUrl),
      ]);

      const expected = expectedSha256(checksumsBuf.toString('utf8'), archiveName);
      if (!expected) {
        fail(`${archiveName} was not found in checksums.txt`);
      }
      const actual = createHash('sha256').update(archiveBuf).digest('hex').toLowerCase();
      if (actual !== expected) {
        fail(`SHA256 mismatch for ${archiveName}: expected ${expected}, got ${actual}`);
      }

      const workDir = fs.mkdtempSync(path.join(os.tmpdir(), 'doctrack-install-'));
      try {
        const archivePath = path.join(workDir, archiveName);
        const extractDir = path.join(workDir, 'out');
        fs.writeFileSync(archivePath, archiveBuf);
        fs.mkdirSync(extractDir, { recursive: true });

        if (platformInfo.ext === 'tar.gz') {
          execFileSync('tar', ['-xzf', archivePath, '-C', extractDir], { stdio: 'inherit' });
        } else {
          execFileSync(
            'powershell',
            [
              '-NoProfile',
              '-Command',
              `Expand-Archive -Path '${archivePath}' -DestinationPath '${extractDir}' -Force`,
            ],
            { stdio: 'inherit' },
          );
        }

        const pkgDir = path.join(extractDir, folderName);
        const bins = opts.noLsp
          ? [isWin ? 'doctrack.exe' : 'doctrack']
          : [
              isWin ? 'doctrack.exe' : 'doctrack',
              isWin ? 'doctrack-lsp.exe' : 'doctrack-lsp',
            ];
        for (const bin of bins) {
          installBinaryAtomic(path.join(pkgDir, bin), path.join(binDir, bin), isWin);
        }
        console.log(
          `Installed ${bins.join(' and ')} (${tag}) into ${binDir}`,
        );
      } finally {
        fs.rmSync(workDir, { recursive: true, force: true });
      }
    }
  }

  if (!opts.binariesOnly) {
    const cliExe = path.join(installedBinDir, isWin ? 'doctrack.exe' : 'doctrack');
    const skillArgs = ['install-skill'];
    if (opts.global) skillArgs.push('--global');
    if (opts.force) skillArgs.push('--force');
    const res = spawnSync(cliExe, skillArgs, { stdio: 'inherit' });
    if (res.status !== 0) {
      fail(`\`${cliExe} install-skill\` failed with exit code ${res.status}`);
    }
  }

  if (fs.existsSync(path.join(process.cwd(), '.doctrack'))) {
    const cliExe = path.join(installedBinDir, isWin ? 'doctrack.exe' : 'doctrack');
    const chk = spawnSync(cliExe, ['migrate', '--check'], { stdio: 'ignore' });
    if (chk.status === 1) {
      console.log(
        '\nNote: Legacy v2/v3 doctrack layout detected in this project. Preview with: doctrack migrate --dry-run',
      );
    }
  }

  reportPathGuidance(installedBinDir, isWin);
}

main().catch((err) => {
  fail(err?.message || String(err));
});
