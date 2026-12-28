const assert: typeof import('node:assert/strict') = require('node:assert/strict');
const { test }: typeof import('node:test') = require('node:test');
const { inspect, scan }: import('./audit_nepl_sources.cjs').Audit = require('./audit_nepl_sources.cts');

function parentheses(file: string, text: string) {
    return inspect(file, text).filter(f => f.kind === 'parentheses');
}

test('NEPL source, directives and documentation examples obey the same delimiter rule', () => {
    const rows = parentheses('library.nepl', ['//: ```neplg2', String.raw`//:| #entry main()
//:     bad (fn)
`.trim(), '//: ```', String.raw`#extern "host()" "print" fn emit %fn str unit
#intrinsic "load" <i32> (ptr)
#if[target=core&(wasm|llvm)]
fn value %fn void i32 \void: add (mul 2 3) 4
`.trim()].join('\n'));
    assert.deepEqual(rows.map(f => [f.line, f.context]), [
        [2, 'example'], [3, 'example'], [6, 'implementation'],
        [7, 'implementation'], [8, 'implementation'],
    ]);
});

test('quotes, comments, multiline text, and non-NEPL bodies retain parentheses', () => {
    assert.deepEqual(parentheses('library.nepl', String.raw`let text "a\"(b)"
let character '('
let literal mlstr:
    ##: literal ()
#wasm:
    (local.get 0)
#llvmir:
    call void @run()
#intrinsic "emit" ")"  // (not code)
//: () is documentation.
`), []);
});

test('the raw block header and the first line after the body use NEPL syntax', () => {
    const rows = parentheses('library.nepl', [
        '#wasm: (bad)',
        '    (i32.const 0)',
        '#llvmir: "文字(列)" )',
        '    call void @run()',
        '#wasm: // (comment)',
        '    (i32.const 1)',
        'let x (f 2)',
    ].join('\n'));
    assert.deepEqual(rows.map(f => f.line), [1, 3, 7]);
});

test('ordinary Markdown checks NEPL examples and leaves prose, diagnostics and other languages alone', () => {
    const rows = inspect('doc/neplg2/guide.md', [
        '暫定案の記録と診断の引用 `bad (x)`',
        '> error[parser.parentheses_not_allowed] bad (x)',
        '```text', '1 | bad (x)', '```',
        '~~~rust', 'fn example() {}', '~~~',
        '````markdown', '```neplg2', 'bad (x)', '```', '````',
        'neplg2:test[compile_fail]', 'diag_code: parser.parentheses_not_allowed',
        '上記の診断とは独立した用例を示す。',
        '```neplg2',
        'let text "文字(列)" // comment (x)',
        "let character ')'",
        'let value (f 2)',
        '```',
        '~~~nepl', '#entry main()', '~~~',
        '```neplg3', 'let a (f 3)', '```',
    ].join('\n'));
    assert.deepEqual(rows.map(f => [f.line, f.context, f.kind]), [
        [20, 'example', 'parentheses'],
        [23, 'example', 'parentheses'],
        [26, 'example', 'parentheses'],
    ]);
});

test('a compile failure must explicitly test the parentheses diagnostic', () => {
    const block = ['```neplg2', 'let a (f 2)', '```'];
    const text = [
        'neplg2:test[compile_fail]', 'diag_codes: parser.parentheses_not_allowed', ...block,
        'neplg2:test[compile_fail]', 'diag_codes: type.overload.no_match', ...block,
        'neplg2:test', ...block,
        'diag_code: parser.parentheses_not_allowed', ...block,
    ].join('\n');
    for (const file of ['sample.n.md', 'doc/neplg2/guide.md']) {
        const rows = parentheses(file, text);
        assert.deepEqual(rows.map(f => [f.context, !!f.expectedParentheses]), [
            ['negative', true], ['negative', false], ['example', false], ['example', false],
        ], file);
    }
});

test('repository NEPL files and code examples reserve parentheses for syntax errors', () => {
    const { findings, counts } = scan();
    assert.ok(counts['tests'] > 0 && counts['stdlib/core'] > 0);
    assert.ok(counts['doc/neplg2'] > 0);
    const rows = findings.filter(f => f.kind === 'parentheses');
    assert.ok(rows.some(f => f.expectedParentheses));
    assert.deepEqual(rows.filter(f => !f.expectedParentheses), []);
});
