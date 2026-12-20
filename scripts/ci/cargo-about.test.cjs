const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');
const { test } = require('node:test');

for (const file of ['ci.yml', 'release.yml']) {
  test(`${file} verifies the pinned tool even after a cache hit`, () => {
    const workflow = readFileSync(join(__dirname, '../../.github/workflows', file), 'utf8');
    const job = workflow.split('\n  typecheck:\n')[1].split(/\n  [\w-]+:\n/)[0];
    assert.doesNotMatch(job, /cargo-about@/);
    assert.ok(job.includes("hashFiles('scripts/ci/cargo-about.rev', 'scripts/ci/cargo-about.cjs')"));
    assert.match(job, /cache-directories: \.local\/cargo-about/);
    assert.match(job, /- name: Install cargo-about\n        run: node scripts\/ci\/cargo-about.cjs install\n[\s\S]*run: cargo xtask lint/);
  });
}

test('only the pinned Git install can generate notices, even with stock tools on PATH',
  { skip: process.platform === 'win32' }, t => {
    const dir = mkdtempSync(join(process.cwd(), 'target-about-test-'));
    t.after(() => rmSync(dir, { recursive: true, force: true }));
    const scripts = join(dir, 'scripts/ci');
    mkdirSync(scripts, { recursive: true });
    const tool = join(scripts, 'cargo-about.cjs');
    copyFileSync(join(__dirname, 'cargo-about.cjs'), tool);
    const rev = 'a'.repeat(40);
    const url = 'https://github.com/huntharo/cargo-about.git';
    const pin = join(scripts, 'cargo-about.rev');
    writeFileSync(pin, rev);
    const root = join(dir, '.local/cargo-about');
    const source = `git+${url}?rev=${rev}#${rev}`;
    const binary = join(root, 'bin/cargo-about');
    const metadata = src => JSON.stringify({ installs: {
      [`cargo-about 0.9.3 (${src})`]: { bins: ['cargo-about'], features: ['cli'] },
    } });
    const executable = (path, body) => writeFileSync(path, '#!/bin/sh\nset -eu\n' + body, { mode: 0o755 });
    executable(join(dir, 'cargo-about'), 'echo stock');
    executable(join(dir, 'cargo'), `
echo "$@" >> calls
mkdir -p .local/cargo-about/bin
echo '${metadata(source)}' > .local/cargo-about/.crates2.json
printf '#!/bin/sh\\necho pinned "$@"\\n' > .local/cargo-about/bin/cargo-about
chmod +x .local/cargo-about/bin/cargo-about
`);
    const run = (...args) => execFileSync(process.execPath, [tool, ...args], {
      cwd: dir, env: { ...process.env, PATH: dir + ':' + process.env.PATH },
      encoding: 'utf8', stdio: 'pipe',
    }).trim();
    const generate = () => run('generate', '--locked', '--fail');
    assert.throws(generate, /cargo-about.cjs install/);
    run('install');
    run('install');
    assert.equal(readFileSync(join(dir, 'calls'), 'utf8').trim(),
      `install --locked --features cli --git ${url} --rev ${rev} cargo-about --root ${root} --force`);
    assert.equal(generate(), 'pinned generate --locked --fail');
    for (const wrong of ['registry+stock', source.replace('huntharo', 'other'),
      source.replace('rev=a', 'rev=b'), source.replace('#a', '#b')]) {
      writeFileSync(join(root, '.crates2.json'), metadata(wrong));
      assert.throws(generate, /cargo-about.cjs install/);
    }
    run('install');
    assert.equal(generate(), 'pinned generate --locked --fail');
    executable(binary, 'echo stock');
    assert.throws(generate, /cargo-about.cjs install/);
    run('install');
    assert.equal(generate(), 'pinned generate --locked --fail');
    // A new pin must invalidate a previously good cache. Our mock installer
    // only produces the original commit, so reinstallation must fail too.
    writeFileSync(pin, 'b'.repeat(40));
    assert.throws(() => run('check'), /cargo-about.cjs install/);
    assert.throws(() => run('install'), /Expected cargo-about from/);
    writeFileSync(pin, rev.slice(0, 8));
    assert.throws(() => run('install'), /40/);
  });
