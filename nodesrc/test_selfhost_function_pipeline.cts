// 同一の入力を Rust 版とセルフホスト版のモジュール検査器に渡す。
// 成功例では式が検査されたことを、失敗例では診断コードと UTF-8 バイト範囲を確認する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromCandidates } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const { collectCases } = require("./run_selfhost_doctest_check.js");

type Input = { name: string; source: string; code?: string; marked?: string; first?: string; counts?: [number, number, number] };
type Diagnostic = { severity: string; code: string; primary: { start: number; end: number } };

function fixture(name: string, index: number, code?: string, marked?: string): Input {
    const cases: { index: number; source: string; tags: string[] }[] =
        collectCases(path.resolve(__dirname, "../tests/compiler", name + ".n.md"));
    const found = cases.find(c => c.index === index);
    assert.ok(found, name + "#" + index);
    assert.equal(found.tags.includes("compile_fail"), !!code);
    return { name: name + "#" + index, source: found.source, code, marked };
}

function expected(input: Input) {
    if (!input.marked) return { code: "", start: 0, end: 0 };
    const index = input.first ? input.source.indexOf(input.first + input.marked) : input.source.lastIndexOf(input.marked);
    assert.ok(index >= 0, input.name);
    const start = Buffer.byteLength(input.source.slice(0, index + (input.first?.length || 0)));
    return { code: input.code, start, end: start + Buffer.byteLength(input.marked) };
}

const accepted = "#entry main\n#target core\n#no_prelude\n";
const choose = "fn pick <.T> %fn fn .T .T fn .T i32 \\f\\x: 99\n";
const pair = "fn pair <.T> %fn fn .T .T fn fn .T .T i32 \\f\\g: 99\n";
const use = "fn main %fn void i32 \\void: ";
const identities = ["fn id %fn i32 i32 \\x: x\n", "fn id %fn bool bool \\x: x\n"];

function genericCalls(order: string[]): Input[] {
    const source = accepted + order.join("");
    const selected: [number, number, number] = [3, 0, 1];
    return [
        { name: "type from later argument", source: source + choose + use + "pick @id true\n", counts: selected },
        { name: "type from pipe suffix", source: source + choose + use + "@id |> pick true\n", counts: selected },
        {
            name: "type from left operand",
            source: source + "fn call <.T> %fn .T fn fn .T .T i32 \\x\\f: 99\n" + use + "9 |> call @id\n",
            counts: selected,
        },
        {
            name: "type from another function value",
            source: source + "fn other %fn i32 i32 \\x: x\n" + pair + use + "pair @id @other\n",
            counts: [4, 0, 1],
        },
        {
            name: "multiple unresolved function values",
            source: source + "fn other %fn i32 i32 \\x: x\nfn other %fn str str \\x: x\n" + pair + use + "pair @id @other\n",
            code: "type.overload.ambiguous", marked: "id",
        },
        {
            name: "no type for pipe input",
            source: source + "fn consume <.T> %fn fn .T .T i32 \\f: 99\n" + use + "@id |> consume\n",
            code: "type.overload.ambiguous", marked: "id",
        },
        {
            name: "type absent from declarations",
            source: source + choose + use + "pick @id \"text\"\n",
            code: "type.overload.no_match", marked: "id",
        },
    ];
}

function unaryCalls(): Input[] {
    const identity = "fn identity <.T> %fn .T .T \\v: v\n";
    const source = "fn source %fn void bool \\void: true\nfn source %fn void i32 \\void: 3\n";
    const selected = accepted + identity + identities.join("");
    const nested = accepted + identity + source;
    return [
        { name: "nested unary result", source: selected + use + "identity id 1\n", counts: [3, 0, 1] },
        {
            name: "incompatible unary result",
            source: selected + use + "identity id true\n",
            code: "type.overload.no_match", marked: "true",
        },
        { name: "unary expected result", source: nested + use + "identity source\n", counts: [3, 0, 1] },
        {
            name: "ambiguous unary argument",
            source: nested + use.trimEnd() + "\n    let x identity source\n    0\n",
            code: "type.overload.ambiguous", marked: "source",
        },
    ];
}

function functionEffects(): Input[] {
    const noise = "fn noise %impure fn i32 i32 \\x: x\n";
    const plain = "fn plain %fn i32 i32 \\x: x\n";
    const applyPure = "fn apply %fn fn i32 i32 i32 \\f: f 2\n";
    const applyImpure = "fn apply %impure fn impure fn i32 i32 i32 \\f: f 2\n";
    const main = "fn main %impure fn void i32 \\void:\n    ";
    const mismatch = "type.annotation.mismatch";
    const unavailable = "type.overload.no_match";
    return [
        fixture("function_value_arguments", 13, unavailable, "f"),
        {
            name: "impure function as a local value",
            source: accepted + noise + main + "let f %impure fn i32 i32 @noise\n    f 2\n",
            counts: [3, 0, 0],
        },
        {
            name: "impure does not match pure",
            source: accepted + noise + main + "let f %fn i32 i32 @noise\n    f 2\n",
            code: mismatch, marked: "%fn i32 i32",
        },
        {
            name: "pure does not match impure",
            source: accepted + plain + main + "let f %impure fn i32 i32 @plain\n    f 2\n",
            code: mismatch, marked: "%impure fn i32 i32",
        },
        {
            name: "pure callback required",
            source: accepted + noise + applyPure + main + "apply @noise\n",
            code: unavailable, marked: "noise",
        },
        {
            name: "impure callback required",
            source: accepted + plain + applyImpure + main + "apply @plain\n",
            code: unavailable, marked: "plain",
        },
        {
            name: "callback effect selects the first overload",
            source: accepted + noise + applyImpure + applyPure + main + "apply @noise\n",
            counts: [4, 0, 0],
        },
        {
            name: "callback effect selects the last overload",
            source: accepted + noise + applyPure + applyImpure + main + "apply @noise\n",
            counts: [4, 0, 0],
        },
        {
            name: "pure returns an impure function",
            source: accepted + noise + "fn make %fn i32 impure fn i32 i32 \\x: @noise\n" + main + "let f make 1\n    f 2\n",
            counts: [4, 0, 0],
        },
        {
            name: "impure returns a pure function",
            source: accepted + plain + "fn make %impure fn i32 fn i32 i32 \\x: @plain\n" + main + "let f make 1\n    f 2\n",
            counts: [4, 0, 0],
        },
        {
            name: "two impure parameters",
            source: accepted + "fn sum2 %impure fn i32 impure fn i32 i32 \\a\\b: b\n" + main + "sum2 1 2\n",
            counts: [2, 0, 0],
        },
        {
            name: "generic impure callback",
            source: accepted + noise + "fn use <.T> %impure fn impure fn .T i32 impure fn .T i32 \\f\\x: f x\n" + main + "use @noise 2\n",
            counts: [2, 0, 1],
        },
        {
            name: "generic pure callback",
            source: accepted + noise + "fn use <.T> %fn fn .T i32 fn .T i32 \\f\\x: f x\n" + main + "use @noise 2\n",
            code: unavailable, marked: "noise",
        },
        {
            name: "generic nullary return",
            source: accepted + "fn answer %fn void i32 \\void: 7\nfn keep <.T> %fn fn void .T fn void .T \\f: @f\n" + main + "let f keep @answer\n    f\n",
            counts: [3, 0, 1],
        },
    ];
}

function contextualCharacters(): Input[] {
    const main = "fn main %impure fn void i32 \\void:\n    ";
    const consume = (parameter: string) => accepted + "fn consume %fn " + parameter + " i32 \\x: 7\n" + main;
    const checked: [number, number, number] = [2, 0, 0];
    const unavailable = "type.overload.no_match";
    return [
        { name: "escaped newline fits u8", source: consume("u8") + "consume '\\n'\n", counts: checked },
        { name: "Unicode scalar fits i32", source: consume("i32") + "consume 'あ'\n", counts: checked },
        { name: "upper u8 bound", source: consume("u8") + "consume 'ÿ'\n", counts: checked },
        { name: "upper u8 escape", source: accepted + main + "let b %u8 '\\u{FF}'\n    0\n", counts: checked },
        { name: "code point above u8", source: consume("u8") + "consume 'Ā'\n", code: unavailable, marked: "'Ā'" },
        { name: "escape above u8", source: consume("u8") + "consume '\\u{100}'\n", code: unavailable, marked: "'\\u{100}'" },
        {
            name: "u8 annotation points to the type",
            source: accepted + main + "let b %u8 'Ā'\n    0\n",
            code: "type.annotation.mismatch", marked: "%u8",
        },
        { name: "no implicit conversion of a char binding", source: consume("i32") + "let c 'x'\n    consume c\n", code: unavailable, marked: "c" },
        { name: "char cannot become bool", source: consume("bool") + "consume '0'\n", code: unavailable, marked: "'0'" },
    ];
}

function pureContexts(): Input[] {
    const common = accepted + "fn noise %impure fn i32 i32 \\x: x\nfn identity %fn i32 i32 \\x: x\n";
    const main = "fn main %fn void i32 \\void:\n    ";
    const code = "effect.pure.calls_impure";
    const rejected = (call: string, marked = "noise"): Input => ({
        name: "pure caller of " + call,
        source: common + main + "let _ " + call + "\n    0\n",
        code, marked,
    });
    const callback = "fn apply %fn impure fn i32 i32 i32 \\task:\n    let _ ";
    return [
        rejected("noise 2"),
        rejected("identity noise 3"),
        rejected("3 |> noise"),
        rejected("identity 3 |> noise"),
        rejected("3 |> identity |> noise"),
        {
            name: "pure caller of a local function value",
            source: common + main + "let f @noise\n    let _ f 2\n    0\n",
            code, marked: "f",
        },
        {
            name: "a reference performs no call",
            source: common + main + "let _ @noise\n    0\n",
            counts: [4, 0, 0],
        },
        {
            name: "impure callback invoked in pure context",
            source: common + callback + "task 2\n    0\n" + main + "apply @noise\n",
            code, marked: "task",
        },
        {
            name: "impure callback reference in pure context",
            source: common + callback + "@task\n    0\n" + main + "apply @noise\n",
            counts: [5, 0, 0],
        },
        {
            name: "impure generic call",
            source: common + "fn use <.T> %impure fn .T .T \\x: x\n" + main + "let _ use 2\n    0\n",
            code, marked: "use",
        },
        {
            name: "impure nullary call",
            source: common + "fn log %impure fn void i32 \\void: 1\n" + main + "let _ log\n    0\n",
            code, marked: "log",
        },
    ];
}

function references(): Input[] {
    const source = accepted +
        "fn read %fn &i32 i32 \\x: *x\nfn change %fn &mut i32 i32 \\x: *x\nfn pass %fn i32 i32 \\x: x\n" +
        "fn main %fn void i32 \\void:\n    let mut x 3\n    let r &x\n    ";
    const mismatch = "type.overload.no_match";
    return [
        { ...fixture("pipe_reference", 1), counts: [3, 0, 0] },
        { ...fixture("pipe_reference", 2), counts: [4, 0, 0] },
        { ...fixture("pipe_reference", 3), counts: [4, 0, 0] },
        { ...fixture("pipe_reference", 4), counts: [5, 1, 0] },
        fixture("pipe_reference", 5, mismatch, "&x"),
        fixture("pipe_reference", 6, mismatch, "*r"),
        ...["read &x", "pass *r", "read r", "&mut x |> change"].map((expr): Input => ({
            name: "reference " + expr, source: source + expr + "\n", counts: [6, 0, 0],
        })),
        { name: "borrow offered to a value parameter", source: source + "pass &x\n", code: mismatch, marked: "&x" },
        { name: "shared parameter", source: source + "read &mut x\n", code: mismatch, marked: "&mut x" },
        { name: "mutable parameter", source: source + "&x |> change\n", code: mismatch, marked: "&x" },
        { name: "invalid dereference", source: source + "read *x\n", code: "type.deref.invalid", marked: "x" },
        { name: "reference result", source: source + "&r\n", code: "type.return.mismatch", marked: "&r" },
    ];
}

function aggregateCalls(): Input[] {
    const ambiguous = fixture("pipe_overload", 8, "type.overload.ambiguous", "source");
    const first = "fn source %fn void Packed i32 bool \\void: Packed::Value 23";
    const second = "fn source %fn void Packed bool i32 \\void: Packed::Value false";
    const nested = fixture("pipe_overload", 6);
    const nestedReverse = nested.source.replace(first + "\n" + second, second + "\n" + first);
    assert.notEqual(nestedReverse, nested.source);
    const reversed = ambiguous.source.replace(first + "\n" + second, second + "\n" + first);
    assert.notEqual(reversed, ambiguous.source);
    const header = accepted + "enum Parcel:\n    Item %i32\n";
    const ordinary = "fn Item %fn i32 fn bool i32 \\v\\flag: v\n";
    return [
        { ...fixture("pipe_overload", 5), counts: [2, 4, 1] },
        { ...nested, counts: [1, 5, 1] },
        { ...nested, name: "reversed nested sources", source: nestedReverse, counts: [1, 5, 1] },
        { ...fixture("pipe_overload", 7), counts: [2, 2, 2] },
        ambiguous,
        { ...ambiguous, name: "reversed sources", source: reversed },
        { ...fixture("constructor_function_values", 1), counts: [2, 1, 0] },
        {
            name: "variant constructor as function",
            source: header + use.trimEnd() + "\n    let make %fn i32 Parcel @Item\n    let parcel make 3\n    0\n",
            counts: [3, 0, 0],
        },
        {
            name: "variant and overloaded function share a prefix",
            source: header + ordinary + use + "0\n",
            code: "type.overload.ambiguous", marked: "Item",
        },
    ];
}

const inputs: Input[] = [
    ...aggregateCalls(),
    ...unaryCalls(),
    ...functionEffects(),
    ...contextualCharacters(),
    ...pureContexts(),
    ...references(),
    ...["cond", "then", "else", "do", "unit", "let", "fn"].map((word, i) => ({
        ...fixture("keywords_reserved", i + 1, "parser.identifier.reserved_keyword", word),
        first: i < 5 ? "let " : i === 5 ? "fn " : "\\",
    })),
    fixture("functions", 19, "type.function_ref.requires_callable", "x"),
    fixture("function_value_arguments", 14, "type.function_ref.requires_callable", "f"),
    {
        name: "argument is not a function",
        source: accepted + "fn bad %fn i32 i32 \\x: @x\nfn main %fn void i32 \\void: bad 1\n",
        code: "type.function_ref.requires_callable", marked: "x",
    },
    fixture("generics", 21, "type.generic_constraint.conflict", "same"),
    fixture("nested_generics", 11, "type.annotation.mismatch", "%fn bool i32"),
    fixture("nested_generics", 12, "type.argument.mismatch", "true"),
    fixture("overload", 29, "type.overload.no_match", "true"),
    fixture("ret_f64_example", 1, "type.return.mismatch", "1.25"),
    fixture("str_i32_boundaries", 1, "type.annotation.mismatch", "%str"),
    fixture("str_i32_boundaries", 2, "type.annotation.mismatch", "%i32"),
    fixture("str_i32_boundaries", 3, "type.return.mismatch", "\"not a pointer\""),
    ...genericCalls(identities),
    ...genericCalls([...identities].reverse()),
    { ...fixture("function_value_arguments", 7), counts: [4, 0, 1] },
    fixture("function_value_arguments", 17, "type.overload.ambiguous", "id"),
    { ...fixture("shadowing", 19), counts: [1, 2, 0] },
    { ...fixture("shadowing", 21), counts: [2, 1, 0] },
    {
        name: "shadowing a protected function",
        source: accepted + "fn noshadow read %fn i32 i32 \\x: x\nfn read %fn i32 i32 \\x: 0\nfn main %fn void i32 \\void: 0\n",
        code: "resolve.shadow.no_shadow_violation", marked: "read",
    },
    {
        name: "protecting an existing signature",
        source: accepted + "fn read %fn i32 i32 \\x: x\nfn noshadow read %fn i32 i32 \\x: 0\nfn main %fn void i32 \\void: 0\n",
        code: "resolve.shadow.no_shadow_conflict", marked: "read",
    },
    fixture("pipe_operator", 1),
    fixture("pipe_overload", 1),
    fixture("pipe_overload", 2),
    fixture("pipe_overload", 3),
    fixture("pipe_overload", 4, "type.overload.ambiguous", "read"),
    fixture("type_wildcards", 3, "type.annotation.mismatch", "%.Item"),
    fixture("type_wildcards", 4),
    fixture("type_wildcards", 10, "type.generic_call.unresolved_type_args", "id"),
    fixture("function_value_arguments", 4),
    fixture("function_value_arguments", 5),
    fixture("function_value_arguments", 8),
    fixture("function_value_arguments", 11),
    fixture("function_value_arguments", 16, "type.overload.ambiguous", "id"),
    fixture("function_value_arguments", 18, "type.overload.no_match", "id"),
    fixture("overload_arity", 3, "type.overload.ambiguous", "choose"),
    {
        name: "continued pipes",
        source: accepted + "fn id %fn i32 i32 \\value: value\nfn main %fn void i32 \\void:\n    2\n    |> id\n    |> id\n",
    },
    {
        name: "repeated type label after UTF-8",
        source: accepted + "fn main %fn void i32 \\void:\n    let _ \"日本語\"\n    let a %.Value 37\n    let b %.Value true\n    a\n",
        code: "type.annotation.mismatch", marked: "%.Value",
    },
    {
        name: "character literal accepts both prefixes",
        source: accepted + "fn put %fn char i32 \\c: 1\nfn put %fn i32 fn bool i32 \\c\\flag: 2\nfn main %fn void i32 \\void: 0\n",
        code: "type.overload.ambiguous", marked: "put",
    },
    {
        name: "external call requires import resolution",
        source: accepted + "#import \"core/math\" as *\nfn main %fn void i32 \\void: add 1 2\n",
        counts: [0, 1, 0],
    },
];

function harness(): string {
    const arms = inputs.map((c, index) => {
        const { code, start, end } = expected(c);
        return "        " + index + ": check_source " + JSON.stringify(c.source) + " " +
            JSON.stringify(code) + " " + start + " " + end + " " + (c.counts || [-1, 0, 0]).join(" ");
    });
    return String.raw`#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/traits/eq" as *
#import "neplg2/core/check/module/function_body" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/module/loader" as *
#import "neplg2/core/pipeline" as *

fn compare_diagnostic %fn SelfhostDiagnostic fn str fn i32 fn i32 i32 \diag\code\start\end:
    match diag.primary_label:
        Option::None: 3
        Option::Some label:
            let same and (eq label.span.start start) (eq label.span.end end)
            if (and same (eq code (selfhost_diag_code_name diag.code))) 0 4

fn check_source %impure fn str impure fn str impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \source\code\start\end\checked\expressions\functions:
    let vfs unwrap_ok selfhost_vfs_add (unwrap_ok selfhost_vfs_new) "main.nepl" source
    let status match selfhost_pipeline_load_root &vfs (selfhost_compile_request_default "main.nepl"):
        Result::Err diag: compare_diagnostic diag code start end
        Result::Ok loaded:
            let verdict match selfhost_pipeline_check_loaded_root &loaded:
                Result::Ok summary:
                    let body summary.functions
                    let same and (eq body.deferred_expressions expressions) (eq body.deferred_functions functions)
                    let count if (lt checked 0) (gt body.checked_expressions 0) (eq body.checked_expressions checked)
                    if:
                        ne code ""
                        then: 1
                        else:
                            if (and same count) 0 2
                Result::Err diag: compare_diagnostic diag code start end
            selfhost_pipeline_loaded_root_free loaded
            verdict
    selfhost_vfs_free vfs
    status

fn main %impure fn i32 i32 \index:
    match index:
${arms.join("\n")}
        _: 5
`;
}

test("前置式、パイプ、関数値と型ラベルをソースから検査する", async () => {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs());
    const files = loadStdlibVfsFromFs(path.resolve(__dirname, "../stdlib"));
    const session = new api.CompilerSession();
    try {
        const bytes = session.compile_source_with_vfs_and_profile("/virtual/check.nepl", harness(), files, "release");
        const module = new WebAssembly.Module(Uint8Array.from(bytes));
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        for (const [index, input] of inputs.entries()) {
            const { diagnostics }: { diagnostics: Diagnostic[] } =
                input.first ? api.analyze_parse(input.source) : api.analyze_semantics_with_vfs("/virtual/entry.nepl", input.source, {});
            const errors = diagnostics.filter(d => d.severity === "error");
            if (input.code) {
                const actual = errors.map(d => ({ code: d.code, start: d.primary.start, end: d.primary.end }));
                // Rust 版は構文エラー後に解析を再開する。セルフホスト版とは最初の診断を比較する。
                assert.deepEqual(input.first ? actual.slice(0, 1) : actual, [expected(input)], "Rust " + input.name);
            } else {
                assert.deepEqual(errors, [], "Rust " + input.name);
            }
            const { main } = new WebAssembly.Instance(module).exports;
            assert.equal(typeof main, "function");
            assert.equal((main as (mode: number) => number)(index), 0, "self-host " + input.name);
        }
    } finally {
        session.free();
    }
});
