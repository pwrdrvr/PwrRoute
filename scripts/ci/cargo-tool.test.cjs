const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');
const { test } = require('node:test');

for (const file of ['ci.yml', 'release.yml']) {
  test(`${file} verifies both pinned tools even after a cache hit`, () => {
    const workflow = readFileSync(join(__dirname, '../../.github/workflows', file), 'utf8');
    const job = workflow.split('\n  typecheck:\n')[1].split(/\n  [\w-]+:\n/)[0];
    assert.doesNotMatch(job, /cargo-(?:about|deny)@/);
    assert.ok(job.includes("hashFiles('scripts/ci/cargo-*.rev', 'scripts/ci/cargo-*.cjs', '!scripts/ci/*.test.cjs')"));
    const cache = job.match(/cache-directories: \|\n(?: {12}.*\n)+/)?.[0];
    assert.ok(cache, 'expected both checkout-local installs in the Rust cache');
    for (const tool of ['cargo-about', 'cargo-deny']) {
      assert.ok(cache.includes(`.local/${tool}\n`));
      const install = `- name: Install ${tool}\n        run: node scripts/ci/${tool}.cjs install\n`;
      assert.ok(job.indexOf(install) > job.indexOf('cache-directories:'));
      assert.ok(job.indexOf(install) < job.indexOf('run: cargo xtask lint'));
    }
  });
}

for (const { tool, version, features, action, expected } of [
  { tool: 'cargo-about', version: '0.9.3', features: ['cli'],
    action: ['generate', '--locked', '--fail'], expected: 'generate --locked --fail' },
  { tool: 'cargo-deny', version: '0.22.3', features: [],
    action: ['lint'], expected: '--log-level error check' },
]) {
  test(`${tool} runs only its pinned Git install, even with stock tools on PATH`,
    { skip: process.platform === 'win32' }, t => {
      const dir = mkdtempSync(join(process.cwd(), 'target-tool-test-'));
      t.after(() => rmSync(dir, { recursive: true, force: true }));
      const scripts = join(dir, 'scripts/ci');
      mkdirSync(scripts, { recursive: true });
      for (const file of ['cargo-tool.cjs', `${tool}.cjs`]) {
        copyFileSync(join(__dirname, file), join(scripts, file));
      }
      const rev = 'a'.repeat(40);
      const url = `https://github.com/huntharo/${tool}.git`;
      const pin = join(scripts, `${tool}.rev`);
      writeFileSync(pin, rev);
      const root = join(dir, '.local', tool);
      const source = `git+${url}?rev=${rev}#${rev}`;
      const binary = join(root, 'bin', tool);
      const metadata = (src, enabled = features) => JSON.stringify({ installs: {
        [`${tool} ${version} (${src})`]: { bins: [tool], features: enabled },
      } });
      const executable = (path, body) => writeFileSync(path, '#!/bin/sh\nset -eu\n' + body, { mode: 0o755 });
      executable(join(dir, tool), `echo stock ${version}`);
      executable(join(dir, 'cargo'), `
echo "$@" >> calls
mkdir -p .local/${tool}/bin
echo '${metadata(source)}' > .local/${tool}/.crates2.json
cat > .local/${tool}/bin/${tool} <<'SCRIPT'
#!/bin/sh
echo pinned "$@"
echo "$CARGO_BUILD_JOBS $RUST_TEST_THREADS $RAYON_NUM_THREADS $TOKIO_WORKER_THREADS" > budget
exit "$TOOL_STATUS"
SCRIPT
chmod +x .local/${tool}/bin/${tool}
`);
      const env = {
        ...process.env, PATH: dir + ':' + process.env.PATH, TOOL_STATUS: '0',
        CARGO_BUILD_JOBS: '1', RUST_TEST_THREADS: '2', RAYON_NUM_THREADS: '3', TOKIO_WORKER_THREADS: '4',
      };
      const run = (...args) => execFileSync(process.execPath, [join(scripts, `${tool}.cjs`), ...args], {
        cwd: dir, env, encoding: 'utf8', stdio: 'pipe',
      }).trim();
      const invoke = () => run(...action);
      const needsInstall = new RegExp(`${tool}.cjs install`);
      assert.throws(invoke, needsInstall);
      run('install');
      run('install');
      const flags = features.length ? ' --features cli' : '';
      assert.equal(readFileSync(join(dir, 'calls'), 'utf8').trim(),
        `install --locked${flags} --git ${url} --rev ${rev} ${tool} --root ${root} --force`);
      assert.equal(invoke(), `pinned ${expected}`);
      assert.equal(readFileSync(join(dir, 'budget'), 'utf8').trim(), '1 2 3 4');
      env.TOOL_STATUS = '7';
      assert.throws(invoke, /Command failed/);
      env.TOOL_STATUS = '0';

      // The version is identical for every source, including the registry build.
      for (const wrong of ['registry+stock', source.replace('huntharo', 'other'),
        source.replace('rev=a', 'rev=b'), source.replace('#a', '#b')]) {
        writeFileSync(join(root, '.crates2.json'), metadata(wrong));
        assert.throws(invoke, needsInstall);
      }
      if (features.length) {
        writeFileSync(join(root, '.crates2.json'), metadata(source, []));
        assert.throws(invoke, needsInstall);
      }
      run('install');
      assert.equal(invoke(), `pinned ${expected}`);
      executable(binary, 'echo stock');
      assert.throws(invoke, needsInstall);
      run('install');
      assert.equal(invoke(), `pinned ${expected}`);
      // The mock installer can only produce the original commit.
      writeFileSync(pin, 'b'.repeat(40));
      assert.throws(() => run('check'), needsInstall);
      assert.throws(() => run('install'), new RegExp(`Expected ${tool} from`));
      writeFileSync(pin, rev.slice(0, 8));
      assert.throws(() => run('install'), /40/);
    });
}
