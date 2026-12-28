#!/usr/bin/env node

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { legacyTypeSyntaxView, stripNeplComments } = require('./source_policy/nepl_source_view');

const repoRoot = path.resolve(__dirname, '..');
const relPaths = {
    root: 'stdlib/alloc/diag/error.nepl',
    types: 'stdlib/alloc/diag/error/types.nepl',
    diag: 'stdlib/alloc/diag/error/diag.nepl',
    diags: 'stdlib/alloc/diag/error/diags.nepl',
    outcome: 'stdlib/alloc/diag/error/outcome.nepl',
    renderer: 'stdlib/alloc/diag/diag.nepl',
};

const src = Object.fromEntries(
    Object.entries(relPaths).map(([name, relPath]) => [
        name,
        fs.readFileSync(path.join(repoRoot, relPath), 'utf8'),
    ]),
);

const code = Object.fromEntries(
    Object.entries(src).map(([name, text]) => [
        name,
        legacyTypeSyntaxView(text),
    ]),
);

const implementationCode = [code.types, code.diag, code.diags, code.outcome, code.renderer].join('\n');
const allCode = [code.root, implementationCode].join('\n');

function escapeRegExp(text) {
    return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function assertDiagsByValueObserverClosesOwner(name, valueType) {
    const escapedName = escapeRegExp(name);
    const escapedValueType = escapeRegExp(valueType);
    const ident = '([A-Za-z_][A-Za-z0-9_]*)';
    const pattern = new RegExp(
        String.raw`fn\s+${escapedName}\s+<\(Diags\)\*>${escapedValueType}>\s+\(ds\):[\s\S]*?let\s+${ident}\s+<${escapedValueType}>\s+${escapedName}\s+&ds[\s\S]*?diags_free\s+ds[\s\S]*?\b\1\b`,
    );

    assert.match(
        code.diags,
        pattern,
        `by-value ${name} must close the Diags owner after observation and return the observed value`,
    );
}

function assertDiagsPushClosesRecoveredVecOwner() {
    const ident = '([A-Za-z_][A-Za-z0-9_]*)';
    const pattern = new RegExp(
        String.raw`fn\s+diags_push\s+<\(Diags,Diag\)\*>Diags>\s+\(ds,\s*d\):[\s\S]*?let\s+${ident}\s+<Vec<Diag>>\s+field::get\s+ds\s+"items"[\s\S]*?match\s+vec_push::push\s+\1\s+d:[\s\S]*?Result::Err\s+e:[\s\S]*?vec_cleanup::free\s+vec_push::into_owner\s+e[\s\S]*?Diags\s+vec_view::empty\b`,
    );

    assert.match(
        code.diags,
        pattern,
        'diags_push must close the recovered Vec owner before converting grow failure to an empty Diags sentinel',
    );
}

const forbidden = [
    /\bunwrap\b/,
    /\bunwrap_ok\b/,
    /\bunwrap_err\b/,
    /\buwok\b/,
    /\buwerr\b/,
    /#intrinsic\s+"unreachable"/,
];

for (const pattern of forbidden) {
    assert.doesNotMatch(allCode, pattern, `alloc/diag/error modules must not use unsafe unwrap helpers in implementation code`);
}

assert.match(code.root, /pub\s+#import\s+"\.\/*error\/types"\s+as\s+\*/, 'root facade must re-export diagnostic value types');
assert.match(code.root, /pub\s+#import\s+"\.\/*error\/diag"\s+as\s+\*/, 'root facade must re-export single-diagnostic helpers');
assert.match(code.root, /pub\s+#import\s+"\.\/*error\/diags"\s+as\s+\*/, 'root facade must re-export Diags owner helpers');
assert.match(code.root, /pub\s+#import\s+"\.\/*error\/outcome"\s+as\s+\*/, 'root facade must re-export Outcome helpers');
assert.doesNotMatch(code.root, /^\s*(fn|struct|enum|impl)\b/m, 'alloc/diag/error.nepl must stay a public facade without implementation bodies');
assert.doesNotMatch(code.diags, /#import\s+"core\/mem(?:\/(?:internal|raw))?"\s+as\b/, 'Diags owner helpers must not import raw memory modules for read-only observers');
assert.doesNotMatch(code.diags, /\b(?:mem_ptr_addr|data_mem_(?:ptr|view)|load<Diag>|size_of<Diag>)\b/, 'Diags read-only observers must not scan Vec storage through raw memory');
assert.doesNotMatch(code.types, /#import\s+"alloc\/collections\/vec"\s+as\s+v/, 'Diag type definitions must not import the broad Vec root facade just to name Vec-backed fields');
assert.doesNotMatch(code.diags, /#import\s+"alloc\/collections\/vec"\s+as\s+v/, 'Diags owner helpers must not import the broad Vec root facade');
assert.match(code.types, /#import\s+"alloc\/collections\/vec\/types"\s+as\s+\*/, 'Diag type definitions must import Vec types directly');
assert.match(code.diags, /#import\s+"alloc\/collections\/vec\/storage\/view"\s+as\s+vec_view/, 'Diags fallback storage must import Vec empty storage directly');
assert.match(code.diags, /#import\s+"alloc\/collections\/vec\/storage\/api"\s+as\s+vec_alloc/, 'Diags allocation must import Vec constructors directly');
assert.match(code.diags, /#import\s+"alloc\/collections\/vec\/mutation\/push"\s+as\s+vec_push/, 'Diags append must import Vec push directly');
assert.match(code.diags, /#import\s+"alloc\/collections\/vec\/mutation\/cleanup"\s+as\s+vec_cleanup/, 'Diags cleanup must import Vec cleanup directly');
assert.match(code.diags, /#import\s+"alloc\/collections\/vec\/access\/header"\s+as\s+vec_header/, 'Diags observers must import Vec header observers directly');
assert.match(code.diags, /#import\s+"alloc\/collections\/vec\/query\/get"\s+as\s+vec_get/, 'Diags error scan must import Vec get directly');
assert.match(code.diags, /fn\s+diags_has_errors\s+<\(&Diags\)->bool>[\s\S]*vec_header::len\s+items[\s\S]*diags_has_errors_loop\s+items\s+items_len\s+0/, 'diags_has_errors must observe Diags through the borrowed Vec boundary');
assert.match(code.diags, /fn\s+diags_has_errors_loop\s+<\(&Vec<Diag>,i32,i32\)->bool>[\s\S]*match\s+vec_get::get\s+items\s+i:/, 'diags_has_errors traversal must use Vec.get rather than raw loads');
assert.doesNotMatch(code.diag, /\b(?:mem_ptr_addr|load<Diag>)\b/, 'single diagnostic helpers must not carry direct raw memory evidence');
assert.doesNotMatch(code.renderer, /#import\s+"core\/mem(?:\/(?:internal|raw))?"\s+as\b/, 'diagnostic renderer must not import raw memory modules');
assert.doesNotMatch(code.renderer, /\b(?:mem_ptr_addr|data_mem_(?:ptr|view)|load<Diag>|size_of<Diag>)\b/, 'diagnostic renderer must not scan Diags through raw Vec storage');
const renderer = stripNeplComments(src.renderer);
assert.match(renderer, /fn\s+format\s+%fn\s+&Diags\s+str\s+\\ds:[\s\S]*v::len\s+items[\s\S]*diags_to_string_loop\s+items\s+items_len\s+0\s+""/, 'diagnostic renderer must observe Diags through the borrowed Vec boundary');
assert.match(renderer, /fn\s+diags_to_string_loop\s+%fn\s+&Vec\s+Diag\s+fn\s+i32\s+fn\s+i32\s+fn\s+str\s+str\s+\\items\\n\\i\\acc:[\s\S]*match\s+v::get\s+items\s+i:/, 'diagnostic traversal must use Vec.get');

assert.match(code.types, /enum\s+DiagLevel:[\s\S]*DiagLevel::Error:[\s\S]*"error"/, 'DiagLevel must remain enum-backed and stringified through exhaustive match arms');
assert.match(code.types, /struct\s+Diag:[\s\S]*notes\s+<str>[\s\S]*help\s+<str>/, 'Diag notes/help must use string fields in the current compact diagnostic layout');
assert.doesNotMatch(code.types, /struct\s+Diag:[\s\S]*notes\s+<Vec<str>>/, 'Diag notes must not silently reintroduce Vec<str> storage without a checked fallback policy');
assert.doesNotMatch(code.types, /struct\s+Diag:[\s\S]*help\s+<Vec<str>>/, 'Diag help must not silently reintroduce Vec<str> storage without a checked fallback policy');
assert.match(code.types, /struct\s+Diags:[\s\S]*items\s+<Vec<Diag>>/, 'Diags must remain the sole Vec-backed diagnostic group owner');
assert.doesNotMatch(code.types, /struct\s+Outcome/, 'Outcome must live in the outcome module, not in the shared type/core diagnostic group module');

assert.match(code.diag, /fn\s+diag_new\s+<\(DiagKind,str\)\*>Diag>\s+\(kind,\s*message\):\s+Diag\s+kind\s+message\s+none\s+""\s+""\s+none/, 'diag_new must initialize note/help text without allocating Vec<str>');
assert.match(code.diag, /fn\s+diag_add_note\s+<\(Diag,str\)\*>Diag>\s+\(d,\s*note\):\s+Diag[\s\S]*\snote\s+/, 'diag_add_note must store an owner-neutral note fragment directly');
assert.match(code.diag, /fn\s+diag_add_help\s+<\(Diag,str\)\*>Diag>\s+\(d,\s*help_item\):\s+Diag[\s\S]*\shelp_item\s+/, 'diag_add_help must store an owner-neutral help fragment directly');
assert.doesNotMatch(code.diag, /fn\s+diag_add_note\s+<\(Diag,str\)\*>Diag>[\s\S]*?\n\s*fn\s+diag_add_help[\s\S]*?concat/, 'Diag note/help mutation must not build owned concatenated text blocks');
assert.match(code.diag, /fn\s+diag_out_of_memory\s+<\(\)\*>Diag>\s+\(\):\s+diag_error\s+StdErrorKind::OutOfMemory\s+"allocation failed"/, 'diag_out_of_memory must be zero-argument and static-message based');
assert.match(code.diag, /fn\s+diag_empty_collection\s+<\(\)\*>Diag>\s+\(\):\s+diag_error\s+StdErrorKind::EmptyCollection\s+"collection is empty"/, 'diag_empty_collection must be zero-argument and static-message based');
assert.match(code.diag, /fn\s+diag_capacity_exceeded\s+<\(\)\*>Diag>\s+\(\):\s+diag_error\s+StdErrorKind::CapacityExceeded\s+"capacity exceeded"/, 'diag_capacity_exceeded must be zero-argument and static-message based');
assert.match(code.diag, /fn\s+diag_key_not_found\s+<\(\)\*>Diag>\s+\(\):\s+diag_error\s+StdErrorKind::KeyNotFound\s+"key not found"/, 'diag_key_not_found must be zero-argument and static-message based');

assert.match(
    stripNeplComments(src.diags),
    /pub fn diags_new %impure fn void Diags \\void:\s+let created %Result Vec Diag StdErrorKind vec_alloc::new\s+match created:\s+Result::Ok items: Diags items\s+Result::Err _: Diags vec_view::empty\b/,
    'Diags must retain a successful allocation and use allocation-free Vec storage only on failure',
);
assert.match(code.diags, /fn\s+diags_free\s+<\(Diags\)\*>unit>\s+\(ds\):\s+vec_cleanup::free\s+field::get\s+ds\s+"items"/, 'Diags must provide an explicit impure by-value consumption helper');
assertDiagsByValueObserverClosesOwner('diags_len', 'i32');
assertDiagsByValueObserverClosesOwner('diags_has_errors', 'bool');
assert.match(code.diags, /match\s+level:[\s\S]*DiagLevel::Error:[\s\S]*DiagLevel::Log:[\s\S]*DiagLevel::Info:[\s\S]*DiagLevel::Warn:/, 'diags_has_errors_loop must branch by exhaustive DiagLevel match arms');
assert.match(code.diags, /fn\s+diags_one\s+<\(Diag\)\*>Diags>\s+\(d\):[\s\S]*match\s+vec_push::push\s+items0\s+d:[\s\S]*Result::Err\s+e:[\s\S]*vec_cleanup::free\s+vec_push::into_owner\s+e[\s\S]*Diags\s+vec_view::empty\b/, 'diags_one must close the recovered Vec owner before converting push failure to an empty Diags sentinel');
assertDiagsPushClosesRecoveredVecOwner();

assert.match(code.outcome, /struct\s+Outcome<\.T,\s*\.E>:[\s\S]*result\s+<Result<\.T,\s*\.E>>[\s\S]*diags\s+<Option<Diags>>/, 'Outcome must keep result and Diags as separate axes');
const outcome = stripNeplComments(src.outcome);
const outcomeDeclarations = outcome.split(/(?=^pub fn )/m);
function outcomeFunction(signature) {
    const candidates = outcomeDeclarations.filter((block) => block.startsWith('pub fn ' + signature + ' \\'));
    assert.equal(candidates.length, 1, 'expected one Outcome operation: ' + signature);
    return candidates[0].trim();
}

assert.match(outcome, /^pub #import "core\/result" as \{ is_ok, is_err \}/m,
    'Result predicates must reuse the core definitions');
assert.doesNotMatch(outcome, /^pub fn (?:result_like_\w+|result_to_outcome|into_outcome|outcome_(?:result|is_ok|is_err))\b/m,
    'Common result operations must not be duplicated by input type');
assert.match(
    outcomeFunction('with_diags <.T, .E> %impure fn Outcome .T .E impure fn Diags Outcome .T .E'),
    /field::get o "result"\s+match field::get o "diags":\s+Option::Some old_ds:\s+diags_free old_ds\s+Option::None:\s+unit\s+Outcome result some ds$/,
    'Replacing diagnostics must keep the result and release the previous owner',
);
assert.match(
    outcomeFunction('convert <.T, .E> %impure fn Outcome .T .E Result .T .E'),
    /field::get o "result"\s+match field::get o "diags":\s+Option::Some ds:\s+diags_free ds\s+Option::None:\s+unit\s+result$/,
    'Consuming an Outcome must release its diagnostics before returning the result',
);
assert.match(
    outcomeFunction('convert <.T: Copy, .E: Copy> %fn &Outcome .T .E Result .T .E'),
    /\\o:\s+\*field::get_ref o "result"$/,
    'Borrowed conversion must copy only the result and retain the diagnostic owner',
);
for (const name of ['is_ok', 'is_err']) {
    const owned = outcomeFunction(name + ' <.T, .E> %impure fn Outcome .T .E bool');
    assert.ok(owned.endsWith('plain::' + name + ' convert o'),
        'Consuming an Outcome must release the diagnostic owner through the owned conversion');
    const borrowed = outcomeFunction(name + ' <.T, .E> %fn &Outcome .T .E bool');
    assert.ok(borrowed.endsWith('plain::' + name + ' field::get_ref o "result"'),
        'Observing an Outcome must borrow its result without copying either payload');
}
assert.doesNotMatch(code.outcome, /fn\s+diag_level_str/, 'DiagLevel stringification belongs to the enum/types module');

console.log('stdlib diag error module boundary regression passed');
