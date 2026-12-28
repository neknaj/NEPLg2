const fs = require('fs');
const path = require('path');
const assert = require('assert');
const { readDiagSource } = require('./selfhost_diag_sources');
const { stripNeplComments, fnSignaturePattern } = require('./source_policy/nepl_source_view');

const root = path.resolve(__dirname, '..');

function read(rel) {
  return fs.readFileSync(path.join(root, rel), 'utf8');
}

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function declarationBody(src, declarationPattern, label) {
  const match = declarationPattern.exec(src);
  assert(match, `${label} declaration must exist`);
  const bodyStart = src.indexOf('\n', match.index) + 1;
  const rest = src.slice(bodyStart);
  const nextDeclaration = rest.search(/^(?:#import|\/\/:|(?:pub\s+)?(?:enum|impl|struct|fn)\s)/m);
  return nextDeclaration < 0 ? rest : rest.slice(0, nextDeclaration);
}

function enumVariants(enumName) {
  const body = declarationBody(
    diag,
    new RegExp(`^(?:pub\\s+)?enum\\s+${escapeRegExp(enumName)}:\\s*$`, 'm'),
    enumName,
  );
  return body
    .split(/\r?\n/)
    .map((line) => line.match(/^\s{4}([A-Za-z][A-Za-z0-9_]*)(?:\s|$)/)?.[1])
    .filter(Boolean);
}

function functionBody(fnName) {
  return declarationBody(
    diag,
    new RegExp(`^(?:pub\\s+)?fn\\s+${escapeRegExp(fnName)}\\b`, 'm'),
    fnName,
  );
}

// 同じ診断は両処理系で識別子を共有する。内部の列挙名が異なるものだけ対応を記録する。
const checkerVariants = new Map([
  ['InvalidDereference', 'DerefInvalid'],
  ['CapturingFunctionValue', 'FunctionValueCapturingUnsupported'],
  ['FunctionReferenceRequiresCallable', 'FunctionRefRequiresCallable'],
  ['InvalidInteger', 'LiteralIntInvalid'],
  ['InvalidField', 'FieldInvalidAccess'],
]);
const rustCodes = new Map();
for (const [, variant, code] of read('nepl-core/src/diagnostic_codes.rs').matchAll(
  /\b(?:Type|Effect)DiagnosticCode::(\w+)\s*=>\s*\{?\s*"((?:type|effect)\.[\w.]+)"/g,
)) {
  assert(!rustCodes.has(variant), 'duplicate Rust diagnostic variant ' + variant);
  rustCodes.set(variant, code);
}

function assertLeafCodeMapping({ enumName, functionName, prefix }) {
  const variants = enumVariants(enumName);
  assert(variants.length > 0, `${enumName} must declare diagnostic variants`);
  const body = functionBody(functionName);
  assert.match(body, /^\s{4}match\s+code:/m, `${functionName} must match on code`);
  assert.doesNotMatch(body, /^\s{8}_:/m, `${functionName} must not use a wildcard arm`);
  for (const variant of variants) {
    const references = body.match(
      new RegExp(`${escapeRegExp(enumName)}::${escapeRegExp(variant)}\\s*:`, 'g'),
    ) ?? [];
    assert.equal(
      references.length,
      1,
      `${functionName} must map ${enumName}::${variant} exactly once`,
    );
  }
  const arms = [...body.matchAll(new RegExp(
    escapeRegExp(enumName) + '::(\\w+)\\s*:\\s*"([^"]+)"',
    'g',
  ))];
  assert.equal(arms.length, variants.length, functionName + ' must return one code per variant');
  const seen = new Set();
  for (const [, variant, code] of arms) {
    assert(!seen.has(code), functionName + ' repeats the code ' + code);
    seen.add(code);
    if (enumName === 'SelfhostCheckerDiagnosticCode') {
      const expected = rustCodes.get(checkerVariants.get(variant) ?? variant);
      if (expected !== undefined) {
        assert.equal(code, expected, 'Rust and self-host disagree on ' + variant);
        continue;
      }
    }
    assert(code.startsWith(prefix), functionName + ' returned ' + code + ', expected ' + prefix);
  }
}

const diag = stripNeplComments(readDiagSource(root));
const reporter = [
  read('stdlib/neplg2/cli/reporter/render/single.nepl'),
  read('stdlib/neplg2/cli/reporter/render/collection.nepl'),
].map(stripNeplComments).join('\n');
const lexer = stripNeplComments(read('stdlib/neplg2/core/syntax/lexer.nepl'));
const neplg2Files = [];

function walk(dir) {
  for (const entry of fs.readdirSync(path.join(root, dir), { withFileTypes: true })) {
    const rel = path.join(dir, entry.name).replace(/\\/g, '/');
    if (entry.isDirectory()) {
      walk(rel);
    } else if (entry.isFile() && rel.endsWith('.nepl')) {
      neplg2Files.push(rel);
    }
  }
}

walk('stdlib/neplg2');

const categories = ['Loader', 'Lexer', 'Parser', 'Resolve', 'Checker', 'Cli'];
assert.deepEqual(
  enumVariants('SelfhostDiagnosticCode'),
  categories,
  'SelfhostDiagnosticCode category additions must update the self-host diagnostic policy',
);
assert.match(diag, /code\s+%SelfhostDiagnosticCode\b/, 'SelfhostDiagnostic.code must be typed');
assert.doesNotMatch(diag, /code\s+%str\b/, 'SelfhostDiagnostic.code must not be a raw string');
for (const name of ['new', 'info', 'warning', 'error']) {
  const params = ['SelfhostDiagnosticCode', 'str'];
  if (name === 'new') params.unshift('SelfhostDiagSeverity');
  assert.match(diag, new RegExp(fnSignaturePattern('selfhost_diag_' + name, params, 'SelfhostDiagnostic')));
}
assert.match(diag, new RegExp(fnSignaturePattern('selfhost_diag_code_name', ['SelfhostDiagnosticCode'], 'str')));
const converter = functionBody('selfhost_diag_code_name');
assert.doesNotMatch(converter, /^\s*_:/m, 'SelfhostDiagnosticCode string conversion must not use a wildcard arm');
for (const category of categories) {
  assert.match(diag, new RegExp('^    ' + category + '\\s+%Selfhost' + category + 'DiagnosticCode$', 'm'));
  assert.match(converter, new RegExp(
    'SelfhostDiagnosticCode::' + category + '\\s+(\\w+):\\s+selfhost_' +
    category.toLowerCase() + '_diag_code_name\\s+\\1\\b',
  ));
}
[
  {
    enumName: 'SelfhostLoaderDiagnosticCode',
    functionName: 'selfhost_loader_diag_code_name',
    prefix: 'loader.',
  },
  {
    enumName: 'SelfhostLexerDiagnosticCode',
    functionName: 'selfhost_lexer_diag_code_name',
    prefix: 'lexer.',
  },
  {
    enumName: 'SelfhostParserDiagnosticCode',
    functionName: 'selfhost_parser_diag_code_name',
    prefix: 'parser.',
  },
  {
    enumName: 'SelfhostResolveDiagnosticCode',
    functionName: 'selfhost_resolve_diag_code_name',
    prefix: 'resolve.',
  },
  {
    enumName: 'SelfhostCheckerDiagnosticCode',
    functionName: 'selfhost_checker_diag_code_name',
    prefix: 'checker.',
  },
  {
    enumName: 'SelfhostCliDiagnosticCode',
    functionName: 'selfhost_cli_diag_code_name',
    prefix: 'cli.',
  },
].forEach(assertLeafCodeMapping);
assert.match(
  reporter,
  /selfhost_diag_code_name\s+\*field::get_ref\s+diag\s+"code"/,
  'reporter must render diagnostic codes through selfhost_diag_code_name',
);
assert.doesNotMatch(lexer, /\b(?:pub\s+)?enum\s+LexErrorCode:/, 'lexer must use the shared selfhost lexer diagnostic enum');
assert.doesNotMatch(lexer, /\blex_error_code_name\b/, 'lexer must not stringify codes before SelfhostDiagnostic');

for (const rel of neplg2Files) {
  const src = stripNeplComments(read(rel));
  assert.doesNotMatch(
    src,
    /selfhost_diag_(?:new|info|warning|error)\s+"[^"]+"/,
    `${rel} must pass typed SelfhostDiagnosticCode values`,
  );
}

console.log('selfhost diagnostic code enum regression passed');
