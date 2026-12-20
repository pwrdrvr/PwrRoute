// Keep the tool inside this checkout, independent of PATH and shared Cargo targets.
const { execFileSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const { accessSync, constants, readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');

const url = 'https://github.com/huntharo/cargo-about.git';
const root = join(__dirname, '../../.local/cargo-about');
const name = process.platform === 'win32' ? 'cargo-about.exe' : 'cargo-about';
const binary = join(root, 'bin', name);
const checksum = join(root, 'binary.sha256');
const digest = () => createHash('sha256').update(readFileSync(binary)).digest('hex');

function verify(rev, installed) {
  const { installs } = JSON.parse(readFileSync(join(root, '.crates2.json'), 'utf8'));
  const source = `(git+${url}?rev=${rev}#${rev})`;
  const owners = Object.entries(installs).filter(([, pkg]) => pkg.bins.includes(name));
  const [id, pkg] = owners[0] ?? [];
  if (owners.length !== 1 || !id.startsWith('cargo-about ') || !id.endsWith(' ' + source)
      || !pkg.features.includes('cli')) {
    throw new Error(`Expected cargo-about from ${source}`);
  }
  accessSync(binary, constants.X_OK);
  // Detect a replaced binary even if Cargo's install record is still current.
  const hash = digest();
  if (installed) writeFileSync(checksum, hash);
  else if (readFileSync(checksum, 'utf8') !== hash) throw new Error('cargo-about binary changed');
}

function main([command, ...args]) {
  const rev = readFileSync(join(__dirname, 'cargo-about.rev'), 'utf8').trim();
  if (!/^[0-9a-f]{40}$/.test(rev)) throw new Error('Expected a 40-digit Git revision');
  try {
    verify(rev, false);
  } catch (error) {
    if (command !== 'install') throw new Error(`${error.message}\nRun node scripts/ci/cargo-about.cjs install`);
    execFileSync('cargo', ['install', '--locked', '--features', 'cli', '--git', url,
      '--rev', rev, 'cargo-about', '--root', root, '--force'], { stdio: 'inherit' });
    verify(rev, true);
  }
  if (command === 'install' || command === 'check') console.log(`cargo-about ${url} at ${rev}`);
  else if (command === 'generate') execFileSync(binary, [command, ...args], { stdio: 'inherit' });
  else throw new Error('Expected install, check or generate');
}

try {
  main(process.argv.slice(2));
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
