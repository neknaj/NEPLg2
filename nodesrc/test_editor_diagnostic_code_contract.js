#!/usr/bin/env node
// Editor update payload must preserve compiler diagnostic stable codes.

const assert = require('assert');
const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');
const { pathToFileURL } = require('url');

async function main() {
  const repo = path.resolve(__dirname, '..');
  const build = process.platform === 'win32'
    ? spawnSync('cmd.exe', ['/d', '/s', '/c', 'npm --prefix web run build:ts'], {
        cwd: repo,
        stdio: 'inherit',
      })
    : spawnSync('npm', ['--prefix', 'web', 'run', 'build:ts'], {
        cwd: repo,
        stdio: 'inherit',
      });
  if (build.error) {
    throw build.error;
  }
  if (build.status !== 0) {
    throw new Error(`npm --prefix web run build:ts failed with status ${build.status}`);
  }

  const bridgePath = path.join(repo, 'web', 'dist_ts', 'editor-core', 'language-analysis.js');
  if (!fs.existsSync(bridgePath)) {
    throw new Error(`language analysis bridge not found: ${bridgePath}\nrun 'npm --prefix web run build:ts' first.`);
  }
  const bridge = await import(pathToFileURL(bridgePath).href);

  const text = 'fn main %fn void i32 \\void:\n    missing_symbol\n';
  const snapshot = {
    semantics: {
      diagnostics: [{
        severity: 'error',
        code: 'resolve.identifier.undefined',
        code_message: 'undefined identifier',
        message: 'undefined identifier',
        span: {
          start: text.indexOf('missing_symbol'),
          end: text.indexOf('missing_symbol') + 'missing_symbol'.length,
          start_line: 1,
          start_col: 4,
          end_line: 1,
          end_col: 18,
        },
      }],
    },
  };

  const payload = bridge.buildEditorUpdatePayloadFromAnalysis(text, snapshot);
  assert.equal(payload.diagnostics.length, 1);
  assert.equal(payload.diagnostics[0].code, 'resolve.identifier.undefined');
  assert.equal(payload.diagnostics[0].codeMessage, 'undefined identifier');

  const remapped = bridge.remapEditorUpdatePayloadForTextChange(
    text,
    `// header\n${text}`,
    payload,
  );
  assert.equal(remapped.diagnostics.length, 1);
  assert.equal(remapped.diagnostics[0].code, 'resolve.identifier.undefined');
  assert.equal(remapped.diagnostics[0].codeMessage, 'undefined identifier');

  const pathInEditor = '/virtual/entry.nepl';
  const source = '// 𠮷\nfn combine %fn bool fn bool bool \\p\\_: p\nfn main %fn void i32 \\void:\n    combine true 2\n';
  const label = { file_path: pathInEditor, start_line: 1, start_col: 3, end_line: 1, end_col: 10 };
  const mixed = bridge.buildEditorUpdatePayloadFromAnalysis(source, {
    activePath: pathInEditor,
    semantics: { diagnostics: [{
      severity: 'error',
      code: 'type.overload.no_match',
      message: 'argument 1 of `combine` has type `bool`, expected `i32`',
      primary: { file_path: pathInEditor, start_line: 3, start_col: 12, end_line: 3, end_col: 16 },
      secondary: [
        { span: label, message: 'local declaration' },
        { span: { ...label, file_path: '/lib/a.nepl' }, message: 'imported declaration' },
      ],
      notes: ['the call must return `i32`'],
      helps: ['use `i32` for both arguments'],
    }] },
  });
  const [item] = mixed.diagnostics;
  assert.equal(source.slice(item.startIndex, item.endIndex), 'true');
  assert.deepEqual(item.notes, ['the call must return `i32`']);
  assert.deepEqual(item.helps, ['use `i32` for both arguments']);
  const [local, imported] = item.secondary;
  assert.equal(source.slice(local.range.startIndex, local.range.endIndex), 'combine');
  assert.equal(imported.location, '/lib/a.nepl:2:4');
  assert.equal(imported.range, null);
  const shiftedSource = '// あいう\n' + source;
  const shifted = bridge.remapEditorUpdatePayloadForTextChange(source, shiftedSource, mixed);
  const [changed] = shifted.diagnostics;
  assert.equal(shiftedSource.slice(changed.startIndex, changed.endIndex), 'true');
  const [moved, fixed] = changed.secondary;
  assert.equal(shiftedSource.slice(moved.range.startIndex, moved.range.endIndex), 'combine');
  assert.deepEqual(fixed, imported);
  assert.deepEqual(changed.helps, item.helps);
  const renamed = bridge.remapEditorUpdatePayloadForTextChange(source, source.replace('combine', 'plus'), mixed);
  assert.deepEqual(renamed.diagnostics, []);

  console.log('editor diagnostic code contract regression passed');
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : String(error));
  process.exit(1);
});
