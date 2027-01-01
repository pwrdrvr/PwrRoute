// Keep each tool inside this checkout, independent of PATH and shared Cargo targets.
const { execFileSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const { accessSync, constants, readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');

function main({ tool, features = [], command, args = [command] }, [action, ...rest]) {
  const rev = readFileSync(join(__dirname, `${tool}.rev`), 'utf8').trim();
  if (!/^[0-9a-f]{40}$/.test(rev)) throw new Error('Expected a 40-digit Git revision');
  const url = `https://github.com/huntharo/${tool}.git`;
  const root = join(__dirname, '../../.local', tool);
  const name = process.platform === 'win32' ? `${tool}.exe` : tool;
  const binary = join(root, 'bin', name);
  const checksum = join(root, 'binary.sha256');

  function verify(installed) {
    const { installs } = JSON.parse(readFileSync(join(root, '.crates2.json'), 'utf8'));
    const source = `(git+${url}?rev=${rev}#${rev})`;
    const owners = Object.entries(installs).filter(([, pkg]) => pkg.bins.includes(name));
    const [id, pkg] = owners[0] ?? [];
    if (owners.length !== 1 || !id.startsWith(tool + ' ') || !id.endsWith(' ' + source)
        || !features.every(feature => pkg.features.includes(feature))) {
      throw new Error(`Expected ${tool} from ${source}`);
    }
    accessSync(binary, constants.X_OK);
    // Detect a replaced binary even if Cargo's install record is still current.
    const hash = createHash('sha256').update(readFileSync(binary)).digest('hex');
    if (installed) writeFileSync(checksum, hash);
    else if (readFileSync(checksum, 'utf8') !== hash) throw new Error(`${tool} binary changed`);
  }

  try {
    verify(false);
  } catch (error) {
    if (action !== 'install') throw new Error(`${error.message}\nRun node scripts/ci/${tool}.cjs install`);
    const flags = features.length ? ['--features', features.join(',')] : [];
    execFileSync('cargo', ['install', '--locked', ...flags, '--git', url,
      '--rev', rev, tool, '--root', root, '--force'], { stdio: 'inherit' });
    verify(true);
  }
  if (action === 'install' || action === 'check') console.log(`${tool} ${url} at ${rev}`);
  else if (action === command) execFileSync(binary, [...args, ...rest], { stdio: 'inherit' });
  else throw new Error(`Expected install, check or ${command}`);
}

module.exports = function cargoTool(options) {
  try {
    main(options, process.argv.slice(2));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
};
