require('./cargo-tool.cjs')({
  tool: 'cargo-deny',
  command: 'lint',
  args: ['--log-level', 'error', 'check'],
});
