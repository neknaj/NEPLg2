// 同一の入力を Rust 版とセルフホスト版のモジュール検査器に渡す。
// 成功例では式が検査されたことを、失敗例では診断コードと UTF-8 バイト範囲を確認する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromCandidates, compilerSessionScope } = require("./compiler_loader.js");
const { candidateDistDirs } = require("./util_paths.js");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");
const { collectCases } = require("./run_selfhost_doctest_check.js");

type Expected = { code: string; marked: string; after?: string };
type Input = {
    name: string; source: string; code?: string; marked?: string; first?: string; after?: string;
    additional?: Expected[]; counts?: [number, number, number];
};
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
    const prefix = input.after ?? input.first;
    const index = prefix ? input.source.indexOf(prefix + input.marked) : input.source.lastIndexOf(input.marked);
    assert.ok(index >= 0, input.name);
    const start = Buffer.byteLength(input.source.slice(0, index + (prefix?.length || 0)));
    return { code: input.code, start, end: start + Buffer.byteLength(input.marked) };
}

// Rust 版はエラー後も処理を続ける。セルフホスト版は最初の診断で停止する。
function expectedDiagnostics(input: Input) {
    const rest = (input.additional ?? []).map(item => expected({ source: input.source, name: input.name, ...item }));
    return [expected(input), ...rest];
}

const accepted = "#entry main\n#target core\n#no_prelude\n";
const choose = "fn pick <.T> %fn fn .T .T fn .T i32 \\f\\x: 99\n";
const pair = "fn pair <.T> %fn fn .T .T fn fn .T .T i32 \\f\\g: 99\n";
const use = "fn main %fn void i32 \\void: ";
const identities = ["fn id %fn i32 i32 \\x: x\n", "fn id %fn bool bool \\x: x\n"];

function nestedGenerics(): Input[] {
    const test = (index: number, code?: string, marked?: string) => fixture("nested_generics", index, code, marked);
    return [
        { ...test(1), counts: [3, 0, 0] },
        { ...test(2, "type.return.mismatch", "x"), after: "\\_: " },
        test(3, "type.return.mismatch", "true"),
        {
            ...test(4, "type.annotation.mismatch", "%.K"),
            additional: [{ code: "type.return.mismatch", marked: "b" }],
        },
        { ...test(5), counts: [4, 0, 0] },
        { ...test(6), counts: [5, 0, 0] },
        { ...test(7), counts: [6, 0, 0] },
        test(8, "type.function_value.capturing_unsupported", "forward"),
        { ...test(9), counts: [4, 0, 0] },
        test(10, "type.generic_call.unresolved_type_args", "id"),
        test(11, "type.annotation.mismatch", "%fn bool i32"),
        test(12, "type.argument.mismatch", "true"),
        test(13, "type.trait_bound.unsatisfied", "display"),
        { ...test(14), counts: [4, 0, 0] },
    ];
}

function scopedGenerics(): Input[] {
    const test = (index: number, code?: string, marked?: string) => fixture("scoped_generics", index, code, marked);
    return [
        { ...test(1), counts: [7, 0, 0] },
        { ...test(2), counts: [4, 0, 0] },
        { ...test(3, "type.return.mismatch", "x"), after: "\\_: " },
        test(4, "type.function_value.capturing_unsupported", "read"),
        { ...test(5), counts: [5, 0, 0] },
        test(6, "type.function_value.capturing_unsupported", "forward"),
        { ...test(7), counts: [4, 0, 0] },
        test(8, "resolve.identifier.undefined", "hidden"),
        test(9, "type.return.mismatch", "false"),
        { ...test(10), counts: [5, 0, 0] },
        test(11, "type.return.mismatch", "true"),
        { ...test(12), counts: [7, 0, 0] },
        { ...test(13), counts: [4, 0, 0] },
        test(14, "resolve.identifier.undefined", "hidden"),
        { ...test(15), counts: [5, 0, 0] },
        { ...test(16), counts: [5, 0, 0] },
        test(17, "type.function_value.capturing_unsupported", "pass"),
        { ...test(18), counts: [4, 0, 0] },
    ];
}

function indentedConditionals(): Input[] {
    const main = use.trimEnd() + "\n";
    const run = accepted + main;
    const read = run + "    let x true\n    fn read %fn bool i32 \\b:\n";
    const invoke = "    let f @read\n    f true\n";
    const captures = "type.function_value.capturing_unsupported";
    const branch = "type.if.branches_mismatch";
    const source = ["fn source %fn void i32 \\void: 1\n", "fn source %fn void bool \\void: false\n"];
    const cases: Input[] = [
        {
            name: "indented condition uses a generic function",
            source: run + "    fn id <.T> %fn .T .T \\x: x\n    if id true:\n        then: id 7\n        else: 0\n",
            counts: [2, 0, 0],
        },
        {
            name: "nested else if keeps the outer expectation",
            source: run + "    if true:\n        then: 7\n        else if false:\n            then: 3\n            else: 0\n",
            counts: [1, 0, 0],
        },
        {
            name: "indented condition captures a variable",
            source: read + "        if x:\n            then: if b 7 0\n            else: 0\n" + invoke,
            code: captures, marked: "read",
        },
        {
            name: "indented branch captures a variable",
            source: read + "        if b:\n            then: if x 7 0\n            else: 0\n" + invoke,
            code: captures, marked: "read",
        },
        {
            name: "indented branches use the parameter without capturing",
            source: read + "        if b:\n            then: 7\n            else: 0\n" + invoke, counts: [4, 0, 0],
        },
        {
            name: "condition block requires a boolean",
            source: run + "    if:\n        cond: 1\n        then: 7\n        else: 0\n",
            code: "type.if.condition_mismatch", marked: ": 1",
        },
        {
            name: "indented branch mismatch before result mismatch",
            source: run + "    if true:\n        then: false\n        else: 0\n", code: branch, marked: "0",
        },
        {
            name: "nested branch location",
            source: run + "    if true:\n        then:\n            7\n        else:\n            false\n",
            code: branch, marked: "false",
        },
        {
            name: "discarded first branch points to the semicolon",
            source: run + "    if true:\n        then:\n            7;\n        else:\n            4\n",
            code: branch, marked: ";",
        },
        {
            name: "indented conditional conflicts with return type",
            source: run + "    if true:\n        then: false\n        else: true\n",
            code: "type.return.mismatch", marked: "if",
        },
        {
            name: "indented conditional conflicts with its annotation",
            source: run + "    let x %i32 if true:\n        then: false\n        else: true\n    0\n",
            code: "type.annotation.mismatch", marked: "%i32",
        },
    ];
    for (const [index, definitions] of [source, [...source].reverse()].entries()) {
        const header = accepted + definitions.join("") + main;
        cases.push(
            {
                name: "later indented branch constrains the first " + index,
                source: header + "    let x if true:\n        then: source\n        else: 1\n    x\n",
                counts: [4, 0, 0],
            },
            {
                name: "first indented branch constrains the second " + index,
                source: header + "    let x if true:\n        then: 1\n        else: source\n    x\n",
                counts: [4, 0, 0],
            },
            {
                name: "condition and result select distinct overloads " + index,
                source: header + "    if:\n        cond: source\n        then: source\n        else: source\n",
                counts: [3, 0, 0],
            },
            {
                name: "unmarked indented operands retain their expected types " + index,
                source: header + "    if:\n        source\n        source\n        source\n", counts: [3, 0, 0],
            },
            {
                name: "indented annotation constrains both branches " + index,
                source: header + "    let x %bool if source:\n        then: source\n        else: source\n    if x 7 0\n",
                counts: [4, 0, 0],
            },
        );
    }
    return cases;
}

function conditionalScopes(): Input[] {
    const run = accepted + use;
    const local = run + "\n    let x 7\n";
    const captures = "type.function_value.capturing_unsupported";
    const branch = "type.if.branches_mismatch";
    const read = local + "    fn read %fn bool i32 \\b: if b x 0\n";
    const call = read + "    fn forward %fn bool i32 \\b: if b 1 read true\n";
    const generic = run + "\n    fn inner <.T> %fn .T .T \\x: if true ";
    const choose = accepted + "fn pick %fn bool i32 \\b: 7\nfn pick %fn i32 bool \\n: false\n" + use;
    const source = "fn source %fn void i32 \\void: 1\nfn source %fn void bool \\void: false\n";
    const nested = local + "    fn read %fn bool i32 \\b:\n        block:\n";
    const invoke = "    let f @read\n    f true\n";
    return [
        ...indentedConditionals(),
        { name: "generics in both branches", source: generic + "x x\n    inner 7\n", counts: [2, 0, 0] },
        { name: "generic and concrete branch", source: generic + "x 7\n    inner 2\n", code: branch, marked: "7" },
        { name: "concrete and generic branch", source: generic + "7 x\n    inner 2\n", code: branch, marked: "x" },
        { name: "conditional result type", source: generic + "7 8\n    inner 2\n", code: "type.return.mismatch", marked: "if" },
        { name: "conditional overload arguments", source: choose + "if pick 1 pick true 0\n", counts: [3, 0, 0] },
        { name: "source type from later branch", source: accepted + source + use + "let x if true source 1; x\n", counts: [4, 0, 0] },
        { name: "source type from earlier branch", source: accepted + source + use + "let x if true 1 source; x\n", counts: [4, 0, 0] },
        { name: "condition and branches use result types", source: accepted + source + use + "if source source source\n", counts: [3, 0, 0] },
        { name: "conditional ascriptions", source: accepted + source + use + "if %bool source %i32 source %i32 source\n", counts: [3, 0, 0] },
        { name: "explicit branch markers", source: run + "if cond true then 1 else 0\n", counts: [1, 0, 0] },
        { name: "nested conditional", source: run + "if true if false 0 1 2\n", counts: [1, 0, 0] },
        { name: "invalid condition", source: run + "if 1 2 3\n", code: "type.if.condition_mismatch", marked: "1" },
        { name: "branch precedes result constraint", source: run + "if true false 1\n", code: branch, marked: "1" },
        { name: "branch location after annotation", source: run + "if true false %i32 0\n", code: branch, marked: "0" },
        { name: "conditional capture", source: read + "    let f @read\n    f true\n", code: captures, marked: "read" },
        { name: "transitive conditional capture", source: call + "    let f @forward\n    f true\n", code: captures, marked: "forward" },
        { name: "direct conditional call", source: call + "    forward true\n", counts: [4, 0, 0] },
        { name: "inferred condition result", source: local + "    let a if true x 0\n    a\n", counts: [3, 0, 0] },
        {
            name: "annotated condition result", source: local + "    let a %bool if true x 0\n    0\n",
            code: "type.annotation.mismatch", marked: "%bool",
        },
        {
            name: "indented block capture",
            source: local + "    block:\n        fn read %fn i32 i32 \\_: x\n        let f @read\n        f 7\n",
            code: captures, marked: "read",
        },
        {
            name: "condition in a block reads an outer variable",
            source: nested + "            if b x 0\n" + invoke, code: captures, marked: "read",
        },
        {
            name: "condition in a block reads the shadowing variable",
            source: nested + "            let x 9\n            if b x 0\n" + invoke, counts: [6, 0, 0],
        },
        {
            name: "inferred block result", source: local + "    let y block:\n        let x 1\n        x\n    y\n",
            counts: [5, 0, 0],
        },
        {
            name: "block scope ends before next expression",
            source: local + "    block:\n        let x false\n        1\n    x\n", counts: [5, 0, 0],
        },
        {
            name: "shadow in block result", source: local + "    block:\n        let x false\n        x\n",
            code: "type.return.mismatch", marked: "let x false\n        x",
        },
        {
            name: "block constrains a local type label",
            source: local + "    let a %.T block:\n        true\n    let b %.T 1\n    0\n",
            code: "type.annotation.mismatch", marked: "%.T",
        },
        {
            name: "local type label constrains a block",
            source: local + "    let a %.T 1\n    let b %.T block:\n        true\n    a\n",
            code: "type.annotation.mismatch", marked: "%.T",
        },
        {
            name: "discarded block result points to the semicolon",
            source: local + "    block:\n        7;\n", code: "type.return.mismatch", marked: ";",
        },
    ];
}

function genericCalls(order: string[]): Input[] {
    const source = accepted + order.join("");
    const selected: [number, number, number] = [4, 0, 0];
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
            counts: [5, 0, 0],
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
        { name: "nested unary result", source: selected + use + "identity id 1\n", counts: [4, 0, 0] },
        {
            name: "incompatible unary result",
            source: selected + use + "identity id true\n",
            code: "type.overload.no_match", marked: "true",
        },
        { name: "unary expected result", source: nested + use + "identity source\n", counts: [4, 0, 0] },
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
            counts: [3, 0, 0],
        },
        {
            name: "generic pure callback",
            source: accepted + noise + "fn use <.T> %fn fn .T i32 fn .T i32 \\f\\x: f x\n" + main + "use @noise 2\n",
            code: unavailable, marked: "noise",
        },
        {
            name: "generic nullary return",
            source: accepted + "fn answer %fn void i32 \\void: 7\nfn keep <.T> %fn fn void .T fn void .T \\f: @f\n" + main + "let f keep @answer\n    f\n",
            counts: [4, 0, 0],
        },
    ];
}

function contextualCharacters(): Input[] {
    const main = "fn main %impure fn void i32 \\void:\n    ";
    const consume = (parameter: string) => accepted + "fn consume %fn " + parameter + " i32 \\x: 7\n" + main;
    const checked: [number, number, number] = [2, 0, 0];
    const unavailable = "type.overload.no_match";
    const outOfRange = "type.literal.char_out_of_range";
    const overloaded = (first: string, second: string) => accepted +
        "fn consume %fn " + first + " i32 \\x: 7\nfn consume %fn " + second + " i32 \\x: 8\n" + main;
    const alternatives: Input[] = [];
    for (const wide of ["char", "i32"]) {
        for (const [first, second] of [["u8", wide], [wide, "u8"]]) {
            const source = overloaded(first, second);
            const order = first + " then " + second;
            for (const expression of [
                "consume '雪'", "'雪' |> consume", "consume %. '雪'", "consume %" + wide + " '雪'", "consume %u8 'ÿ'",
            ]) {
                alternatives.push({ name: order + " accepts " + expression, source: source + expression + "\n", counts: [3, 0, 0] });
            }
            alternatives.push({
                name: order + " respects a fixed byte type",
                source: source + "consume %u8 '雪'\n", code: outOfRange, marked: "'雪'",
            });
        }
    }
    for (const [first, second] of [["i32", "u8"], ["u8", "i32"]]) {
        alternatives.push({
            name: first + " and " + second + " both fit the byte boundary",
            source: overloaded(first, second) + "consume 'ÿ'\n", code: "type.overload.ambiguous", marked: "consume",
        });
        alternatives.push({
            name: first + " and " + second + " reject an explicit character",
            source: overloaded(first, second) + "consume %char '雪'\n", code: unavailable, marked: "'雪'",
        });
        alternatives.push({
            name: first + " and " + second + " preserve the invalid annotation",
            source: overloaded(first, second) + "consume %i32 true\n", code: "type.annotation.mismatch", marked: "%i32",
        });
    }
    return [
        { name: "escaped newline fits u8", source: consume("u8") + "consume '\\n'\n", counts: checked },
        { name: "Unicode scalar fits i32", source: consume("i32") + "consume 'あ'\n", counts: checked },
        { name: "upper u8 bound", source: consume("u8") + "consume 'ÿ'\n", counts: checked },
        { name: "char ascription conflicts with u8", source: consume("u8") + "consume %char '雪'\n", code: unavailable, marked: "'雪'" },
        { name: "i32 ascription conflicts with u8", source: consume("u8") + "consume %i32 '雪'\n", code: unavailable, marked: "'雪'" },
        { name: "typed literal conflicts with bool", source: consume("bool") + "consume %i32 42\n", code: unavailable, marked: "42" },
        { name: "typed binding conflicts with u8", source: consume("u8") + "let c %char '雪'\n    consume %char c\n", code: unavailable, marked: "c" },
        { name: "outer wildcard preserves the character", source: consume("u8") + "consume %. %char '雪'\n", code: unavailable, marked: "'雪'" },
        { name: "wildcard forwards the callee byte range", source: consume("u8") + "consume %. '雪'\n", code: outOfRange, marked: "'雪'" },
        { name: "wildcard retains an explicit byte range", source: consume("u8") + "consume %. %u8 '雪'\n", code: outOfRange, marked: "'雪'" },
        { name: "wildcard keeps the byte upper bound", source: consume("u8") + "consume %. 'ÿ'\n", counts: checked },
        { name: "wildcard accepts the annotated byte", source: consume("u8") + "consume %. %u8 'ÿ'\n", counts: checked },
        { name: "outer wildcard preserves i32", source: consume("u8") + "consume %. %i32 '雪'\n", code: unavailable, marked: "'雪'" },
        { name: "repeated wildcard retains the argument position", source: consume("u8") + "consume %. %. true\n", code: unavailable, marked: "true" },
        { name: "wildcard retains the byte annotation position", source: consume("u8") + "consume %u8 %. true\n", code: "type.annotation.mismatch", marked: "%u8" },
        { name: "inner wildcard preserves the character", source: consume("u8") + "consume %char %. '雪'\n", code: unavailable, marked: "'雪'" },
        { name: "bool annotation rejects an integer", source: consume("bool") + "consume %bool 1\n", code: "type.annotation.mismatch", marked: "%bool" },
        { name: "byte annotation rejects a boolean", source: consume("u8") + "consume %u8 true\n", code: "type.annotation.mismatch", marked: "%u8" },
        { name: "upper u8 escape", source: accepted + main + "let b %u8 '\\u{FF}'\n    0\n", counts: checked },
        { name: "code point above u8", source: consume("u8") + "consume 'Ā'\n", code: outOfRange, marked: "'Ā'" },
        { name: "escape above u8", source: consume("u8") + "consume '\\u{100}'\n", code: outOfRange, marked: "'\\u{100}'" },
        {
            name: "u8 annotation points to the literal",
            source: accepted + main + "let b %u8 'Ā'\n    0\n",
            code: outOfRange, marked: "'Ā'",
        },
        { name: "no implicit conversion of a char binding", source: consume("i32") + "let c 'x'\n    consume c\n", code: unavailable, marked: "c" },
        { name: "char cannot become bool", source: consume("bool") + "consume '0'\n", code: unavailable, marked: "'0'" },
        { name: "u8 pipe argument", source: consume("u8") + "'雪' |> consume\n", code: outOfRange, marked: "'雪'" },
        { name: "u8 ascribed operand", source: consume("u8") + "consume %u8 '雪'\n", code: outOfRange, marked: "'雪'" },
        { name: "u8 escaped annotation", source: accepted + main + "let b %u8 '\\u{100}'\n    0\n", code: outOfRange, marked: "'\\u{100}'" },
        { name: "u8 after a UTF-8 prefix", source: accepted + main + "let c '雪'\n    let b %u8 '😀'\n    0\n", code: outOfRange, marked: "'😀'" },
        { name: "u8 assignment", source: accepted + main + "let mut b %u8 'A'\n    set b '雪'\n    0\n", code: outOfRange, marked: "'雪'" },
        { name: "u8 first branch", source: accepted + main + "let b %u8 if true '雪' 'A'\n    0\n", code: outOfRange, marked: "'雪'" },
        { name: "u8 second branch", source: accepted + main + "let b %u8 if false 'A' '雪'\n    0\n", code: outOfRange, marked: "'雪'" },
        { name: "u8 function value", source: consume("u8") + "let f %fn u8 i32 @consume\n    f '雪'\n", code: outOfRange, marked: "'雪'" },
        { name: "u8 via function value pipe", source: consume("u8") + "let f %fn u8 i32 @consume\n    '雪' |> f\n", code: outOfRange, marked: "'雪'" },
        { name: "char binding keeps its type", source: consume("u8") + "let c %char '雪'\n    consume c\n", code: unavailable, marked: "c" },
        { name: "no applicable overload", source: overloaded("u8", "bool") + "consume '雪'\n", code: unavailable, marked: "'雪'" },
        ...alternatives,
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
    const source = accepted + '#import "core/traits/copy" as *\n' +
        "fn read %fn &i32 i32 \\x: *x\nfn change %fn &mut i32 i32 \\x: *x\nfn pass %fn i32 i32 \\x: x\n" +
        "fn main %fn void i32 \\void:\n    let mut x 3\n    let r &x\n    ";
    const mismatch = "type.overload.no_match";
    return [
        { ...fixture("pipe_reference", 1), counts: [3, 0, 0] },
        { ...fixture("pipe_reference", 2), counts: [4, 0, 0] },
        { ...fixture("pipe_reference", 3), counts: [4, 0, 0] },
        { ...fixture("pipe_reference", 4), counts: [6, 0, 0] },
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
    const partial: Input[] = [];
    for (const [order, source] of [nested.source, nestedReverse].entries()) {
        const integer = source.replace("%bool unpack pack unpack source", "%i32 unpack pack unpack source")
            .replace("if x 7 9", "x");
        const common = source.replace(first, "fn source %fn void Packed bool bool \\void: Packed::Value true")
            .replace("unpack pack unpack source", "unpack source");
        const repeated = source.replace(second, "fn source %fn void Packed bool bool \\void: Packed::Value false")
            .replace("fn main ", "fn same <.A> %fn Packed .A .A i32 \\_: 1\nfn main ")
            .replace("%bool unpack pack unpack source", "%i32 same source").replace("if x 7 9", "x");
        const deeper = source.replace(first, "fn source %fn void Packed Packed i32 bool bool \\void: Packed::Value Packed::Value 23")
            .replace(second, "fn source %fn void Packed Packed bool i32 bool \\void: Packed::Value Packed::Value false")
            .replace("unpack pack unpack source", "unpack unpack source");
        partial.push(
            { name: "integer payload " + order, source: integer, counts: [2, 5, 0] },
            { name: "same payload leaves two sources " + order, source: common, code: "type.overload.ambiguous", marked: "source" },
            { name: "repeated type parameter " + order, source: repeated, counts: [3, 5, 0] },
            { name: "nested partial payloads " + order, source: deeper, counts: [2, 5, 0] },
        );
    }
    const header = accepted + "enum Parcel:\n    Item %i32\n";
    const ordinary = "fn Item %fn i32 fn bool i32 \\v\\flag: v\n";
    return [
        { ...fixture("pipe_overload", 5), counts: [2, 5, 0] },
        { ...nested, counts: [2, 5, 0] },
        { ...nested, name: "reversed nested sources", source: nestedReverse, counts: [2, 5, 0] },
        ...partial,
        { ...fixture("pipe_overload", 7), counts: [3, 3, 0] },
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

function singleLineBodies(): Input[] {
    const call = "fn second %fn i32 fn i32 i32 \\a\\b: b\n";
    const source = accepted + call + use;
    const unexpected = "parser.token.unexpected";
    const extra = "type.stack.extra_values";
    const missing = "resolve.identifier.undefined";
    return [
        { name: "decimal suffix", source: source + "1_000\n", code: missing, marked: "_000" },
        { name: "identifier after a literal", source: source + "1 unknown\n", code: missing, marked: "unknown" },
        { name: "identifier before a semicolon", source: source + "1 unknown; 2\n", code: missing, marked: "unknown" },
        { name: "integer after a literal", source: source + "1 2\n", code: extra, marked: "2" },
        { name: "variable after a literal", source: source + "let x 9; 1 x\n", code: extra, marked: "x" },
        { name: "negative second value", source: source + "1 -2\n", code: extra, marked: "-2" },
        { name: "extra value after a block", source: source + "block 1 2\n", code: extra, marked: "2" },
        { name: "extra block", source: source + "block 1 block 2\n", code: extra, marked: "block 2" },
        {
            name: "branch inside a single-line block", source: source + "if true block 1 else block 2\n",
            code: unexpected, marked: "else", first: "block 1 ",
        },
        { name: "separate literal statements", source: source + "1; 2\n", counts: [3, 0, 0] },
        { name: "repeated semicolons", source: source + "1;;; -2\n", counts: [3, 0, 0] },
        { name: "separate block arguments", source: source + "\n    let a block 1\n    let b block 2\n    second a b\n", counts: [4, 0, 0] },
        { name: "nested single-line blocks", source: source + "block block 1\n", counts: [2, 0, 0] },
    ];
}

function shadowedCalls(): Input[] {
    const ints = "fn pick %fn i32 fn i32 i32 \\a\\b: b\n";
    const bools = "fn pick %fn bool fn bool bool \\a\\b: b\n";
    const local = use + "let pick 9; ";
    const source = accepted + ints + local;
    return [
        { name: "same name in operator and first argument", source: source + "pick pick 1\n", counts: [3, 0, 0] },
        { name: "same name in operator and last argument", source: source + "pick 1 pick\n", counts: [3, 0, 0] },
        { name: "same name on each side of a pipe", source: source + "pick |> pick 1\n", counts: [3, 0, 0] },
        { name: "same name after pipe target", source: source + "1 |> pick pick\n", counts: [3, 0, 0] },
        { name: "value alone", source: source + "pick\n", counts: [3, 0, 0] },
        {
            name: "function reference to the local integer", source: source + "@pick\n",
            code: "type.function_ref.requires_callable", marked: "pick",
        },
        {
            name: "parameter shadows a callable", source: accepted + ints + "fn main %fn i32 i32 \\pick: pick pick 1\n",
            counts: [2, 0, 0],
        },
        {
            name: "local function value keeps its arity",
            source: accepted + ints + identities[0] + use + "let pick @id; pick 1\n",
            counts: [4, 0, 0],
        },
        ...[ints + bools, bools + ints].map((order, i): Input => ({
            name: "overloaded call behind a local " + i, source: accepted + order + local + "pick pick 1\n",
            counts: [4, 0, 0],
        })),
    ];
}

function statementBoundaries(): Input[] {
    const header = accepted + use;
    const discarded = "type.return.mismatch";
    return [
        { name: "two statements", source: header + "1; 2\n", counts: [2, 0, 0] },
        { name: "discarded result", source: header + "1;\n", code: discarded, marked: "main" },
        { name: "discarded last statement", source: header + "1; 2;\n", code: discarded, marked: "main" },
        { name: "discarded block", source: header + "block 1;\n", code: discarded, marked: ";" },
        { name: "block sequence", source: header + "block 1; 2; 3\n", counts: [1, 0, 0] },
        { name: "block pair", source: header + "block 1; 2\n", counts: [1, 0, 0] },
        { name: "block pair discards last value", source: header + "block 1; 2;\n", code: discarded, marked: ";" },
        {
            name: "annotation on discarded block", source: header + "\n    let value %i32 block 1;\n    value\n",
            code: "type.annotation.mismatch", marked: "%i32",
        },
        {
            name: "unit from terminator", source: accepted + "fn main %fn void unit \\void: 1;\n",
            counts: [1, 0, 0],
        },
    ];
}

function localInitializers(): Input[] {
    const body = (lines: string) => accepted + use + "\n    " + lines.replaceAll("\n", "\n    ") + "\n";
    const cycle = "resolve.initializer.cycle";
    const mutable = "resolve.initializer.mutable_dependency";
    const missing = "resolve.identifier.undefined";
    const mismatch = "type.assignment.mismatch";
    return [
        { name: "forward read", source: body("let a b\nlet b 2\na"), counts: [3, 0, 0] },
        { name: "forward chain", source: body("let a b\nlet b c\nlet c 3\na"), counts: [4, 0, 0] },
        { name: "shadow after forward read", source: body("let a b\nlet b 2\nlet b true\na"), counts: [4, 0, 0] },
        { name: "mutable already initialized", source: body("let mut n 5\nlet a b\nlet b n\na"), counts: [4, 0, 0] },
        { name: "unknown after terminator", source: accepted + "fn main %fn void unit \\void: 1; unknown\n", code: missing, marked: "unknown" },
        { name: "self initialization", source: body("let x x\n0"), code: missing, marked: "x" },
        { name: "mutable forward read", source: body("let a n\nlet mut n 1\n0"), code: missing, after: "let a ", marked: "n" },
        { name: "cycle", source: body("let a %i32 b\nlet b %i32 a\n0"), code: cycle, marked: "a" },
        { name: "longer cycle", source: body("let a b\nlet b c\nlet c a\n0"), code: cycle, marked: "a" },
        { name: "mutable dependency", source: body("let a b\nlet mut n 5\nlet b n\na"), code: mutable, marked: "n" },
        { name: "mutable cycle", source: body("let mut a b\nlet b a\n0"), code: mutable, marked: "a" },
        {
            name: "protected binding", source: body("let noshadow x 1\nlet x 2\n0"),
            code: "resolve.shadow.no_shadow_violation", marked: "x",
        },
        {
            name: "conflicting new protection", source: body("let x 1\nlet noshadow x 2\n0"),
            code: "resolve.shadow.no_shadow_conflict", marked: "x",
        },
        {
            name: "forward type from initializer", source: body("let a %i32 b\nlet b true\na"),
            code: mismatch, marked: "true",
        },
        {
            name: "forward type through alias", source: body("let a %i32 b\nlet b c\nlet c true\n0"),
            code: mismatch, marked: "true",
        },
        {
            name: "forward type from declaration", source: body("let a %i32 b\nlet b %bool true\n0"),
            code: "type.annotation.mismatch", marked: "%i32",
        },
        {
            name: "type label needs evidence at declaration", source: body("let a %.T b\nlet b 1\na"),
            code: "type.generic_call.unresolved_type_args", marked: ".T",
        },
        {
            name: "discarded last binding", source: body("let a b\nlet b 1"),
            code: "type.return.mismatch", marked: "let b 1",
        },
        {
            name: "forward return type", source: body("let a b\nlet b true\na"),
            code: "type.return.mismatch", marked: "a",
        },
    ];
}

function localFunctions(): Input[] {
    const body = (lines: string) => accepted + use + "\n    " + lines.replaceAll("\n", "\n    ") + "\n";
    const id = "fn id %fn i32 i32 \\x: x";
    const generic = "fn id <.T> %fn .T .T \\x: x";
    const mismatch = "type.return.mismatch";
    const rejected = "type.overload.no_match";
    const two: [number, number, number] = [2, 0, 0];
    return [
        { name: "forward local call", source: body("id 3\n" + id), counts: two },
        { name: "forward local argument", source: body("id true\n" + id), code: rejected, marked: "true" },
        { name: "local pipe", source: body(id + "\n3 |> id"), counts: two },
        { name: "local pipe argument", source: body(id + "\ntrue |> id"), code: rejected, marked: "true" },
        { name: "local function value", source: body(id + "\nlet f @id\nf 7"), counts: [3, 0, 0] },
        { name: "local result", source: body("fn bad %fn i32 i32 \\_: false\n0"), code: mismatch, marked: "false" },
        {
            name: "enclosing value type", source: body("let y true\nfn bad %fn i32 i32 \\x: y\n0"),
            code: mismatch, marked: "y",
        },
        {
            name: "nested result", source: body("fn outer %fn i32 i32 \\n:\n    fn inner %fn i32 i32 \\x: false\n    inner n\nouter 7"),
            code: mismatch, marked: "false",
        },
        {
            name: "same local signature shadows", source: body(id + "\nfn id %fn i32 i32 \\x: 5\nid 1"),
            counts: [3, 0, 0],
        },
        {
            name: "protected local function", source: body("fn noshadow id %fn i32 i32 \\x: x\n" + id + "\nid 1"),
            code: "resolve.shadow.no_shadow_violation", marked: "id", after: "\n    fn ",
        },
        {
            name: "distinct local overloads", source: body("fn id %fn bool bool \\x: x\n" + id + "\nlet f %fn i32 i32 @id\nf 3"),
            counts: [4, 0, 0],
        },
        {
            name: "local generic value needs context", source: body(generic + "\nlet f @id\n0"),
            code: "type.generic_call.unresolved_type_args", marked: "id",
        },
        {
            name: "local generic call conflict", source: body(generic + "\nid true"),
            code: "type.generic_constraint.conflict", marked: "id",
        },
        {
            name: "impure local call", source: body("fn id %impure fn i32 i32 \\n: n\nlet v id 7\n0"),
            code: "effect.pure.calls_impure", marked: "id",
        },
        {
            name: "outer type label in local body", source: body("let a %.K 5\nfn read %fn void i32 \\void:\n    let b %.K true\n    0\na"),
            code: "type.annotation.mismatch", marked: "%.K",
        },
    ];
}

function parameterScopes(): Input[] {
    const outer = (body: string, tail = "x") =>
        accepted + "fn outer <.T> %fn .T .T \\x:\n    " + body + "\n    " + tail + "\n" + use + "outer 7\n";
    const local = (decl: string) => accepted + use + "\n    let a %.K 5\n    " + decl + "\n    a\n";
    const mismatch = "type.return.mismatch";
    const three: [number, number, number] = [3, 0, 0];
    return [
        { name: "inherited result", source: outer("fn inner <.U> %fn .U .T \\_: x", "inner true"), counts: three },
        { name: "independent parameter", source: outer("fn inner <.T> %fn .T .T \\y: y"), counts: three },
        {
            name: "same spelling in two scopes", source: outer("fn inner <.T> %fn .T .T \\_: x"),
            code: mismatch, marked: "x", after: "\\_: ",
        },
        {
            name: "declared parameter order", source: outer("fn inner <.T, .U> %fn .U fn .T .U \\y\\_: y"),
            counts: three,
        },
        {
            name: "different parameter indices", source: outer("fn inner <.T, .U> %fn .U fn .T .U \\_\\y: y"),
            code: mismatch, marked: "y",
        },
        {
            name: "two enclosing scopes",
            source: outer("fn middle <.U> %fn .U .T \\y:\n        fn inner <.V> %fn .V .T \\_: x\n        x"),
            counts: [4, 0, 0],
        },
        {
            name: "different enclosing depths",
            source: outer("fn middle <.U> %fn .U .T \\y:\n        fn inner <.V> %fn .V .U \\_: x\n        x"),
            code: mismatch, marked: "x", after: "\\_: ",
        },
        { name: "rigid local annotation", source: outer("let alias %.T false"), code: "type.annotation.mismatch", marked: "%.T" },
        { name: "inherited local label", source: local("fn read %fn void .K \\void: 7"), counts: three },
        { name: "conflicting local label", source: local("fn read %fn void .K \\void: true"), code: mismatch, marked: "true" },
        { name: "parameter hides a label", source: local("fn read <.K> %fn .K .K \\x: x"), counts: three },
        {
            name: "visible label and independent parameter", source: local("fn read <.U> %fn .U .K \\x: x"),
            code: mismatch, marked: "x",
        },
    ];
}

function capturedFunctions(): Input[] {
    const body = (lines: string) => accepted + use + "\n    " + lines.replaceAll("\n", "\n    ") + "\n";
    const capture = "fn get %fn i32 i32 \\_: x";
    const code = "type.function_value.capturing_unsupported";
    const main = "let x 4\n" + capture + "\n";
    const overload = main + "fn get %fn bool i32 \\_: 5\n";
    const bridge = "fn call %fn i32 i32 \\n: get n\nlet f @call\nf 1";
    return [
        { name: "capture by direct call", source: body(main + "get 1"), counts: [3, 0, 0] },
        { name: "capture by function value", source: body(main + "let f @get\nf 1"), code, marked: "get" },
        {
            name: "capture before declaration", source: body("let x 4\nlet f @get\n" + capture + "\nf 1"),
            code, marked: "get", after: "@",
        },
        {
            name: "capture of parameter",
            source: body("fn outer %fn i32 i32 \\x:\n    " + capture + "\n    let f @get\n    f 1\nouter 2"),
            code, marked: "get",
        },
        {
            name: "direct nested call uses own parameter",
            source: body("fn outer %fn i32 i32 \\x:\n    " + capture + "\n    get 1\nlet f @outer\nf 2"),
            counts: [4, 0, 0],
        },
        {
            name: "unused nested declaration",
            source: body("let x 4\nfn call %fn i32 i32 \\z:\n    " + capture + "\n    z\nlet f @call\nf 1"),
            counts: [5, 0, 0],
        },
        {
            name: "capture by function argument",
            source: body(main + "fn invoke %fn fn i32 i32 i32 \\f: f 1\ninvoke @get"),
            code, marked: "get",
        },
        {
            name: "capture by pipe",
            source: body("let x 4\nfn id %fn i32 i32 \\v: v\nfn call %fn i32 i32 \\_: x |> id\nlet f @call\nf 1"),
            code, marked: "call",
        },
        {
            name: "noncapturing overload", source: body(overload + "let f %fn bool i32 @get\nf true"),
            counts: [5, 0, 0],
        },
        {
            name: "capturing overload", source: body(overload + "let f %fn i32 i32 @get\nf 1"),
            code, marked: "get",
        },
        {
            name: "bridge selects noncapturing overload",
            source: body(overload + "fn call %fn bool i32 \\b: get b\nlet f @call\nf true"),
            counts: [6, 0, 0],
        },
        { name: "bridge selects capturing overload", source: body(overload + bridge), code, marked: "call" },
        {
            name: "mutual recursion without a capture",
            source: body("let x 4\nfn get %fn i32 i32 \\n: call n\n" + bridge), counts: [5, 0, 0],
        },
        {
            name: "mutual recursion with a capture",
            source: body("let x 4\nfn get %fn i32 i32 \\_: call x\n" + bridge), code, marked: "call",
        },
    ];
}

function contextualFunctionValues(): Input[] {
    const body = (decl: string, lines: string) =>
        accepted + use + "\n    " + (decl + "\n" + lines).replaceAll("\n", "\n    ") + "\n";
    const id = "fn id <.T> %fn .T .T \\x: x";
    const concrete = "fn id %fn i32 i32 \\_: x";
    const general = "fn id <.T> %fn .T i32 \\_: 2";
    const invoke = "let f %fn i32 i32 @id\nf 2";
    const ambiguity = "type.overload.ambiguous";
    const mismatch = "type.annotation.mismatch";
    const two = id + "\nfn id %fn i32 i32 \\n: n";
    return [
        { name: "instantiate identity", source: body(id, invoke), counts: [3, 0, 0] },
        {
            name: "independent function values",
            source: body(id, "let f %fn i32 i32 @id\nlet g %fn bool bool @id\nf 4"),
            counts: [4, 0, 0],
        },
        {
            name: "different variable order",
            source: body("fn id <.T, .U> %fn .U fn .T .U \\x\\_: x", "let f %fn i32 fn bool i32 @id\nf 7 true"),
            counts: [3, 0, 0],
        },
        {
            name: "function parameter determines generic reference",
            source: body(id + "\nfn apply %fn fn i32 i32 i32 \\f: f 7", "apply @id"),
            counts: [3, 0, 0],
        },
        {
            name: "repeated generic variable",
            source: body("fn id <.T> %fn .T fn .T .T \\x\\_: x", "let f %fn i32 fn bool i32 @id\n0"),
            code: mismatch, marked: "%fn i32 fn bool i32",
        },
        { name: "generic result conflict", source: body(id, "let f %fn i32 bool @id\n0"), code: mismatch, marked: "%fn i32 bool" },
        {
            name: "generic argument conflict", source: body(id, "let f %fn i32 i32 @id\nf true"),
            code: "type.argument.mismatch", marked: "true",
        },
        { name: "multiple signatures require context", source: body(two, "let f @id\n0"), code: ambiguity, marked: "id" },
        {
            name: "no generic overload has this signature", source: body(two, "let f %fn i32 bool @id\n0"),
            code: "type.overload.no_match", marked: "id",
        },
        {
            name: "ambiguous instantiated signatures",
            source: body(id + "\nfn id <.U> %fn .U bool \\_: true", "let f %fn bool bool @id\n0"),
            code: ambiguity, marked: "id",
        },
        ...[[concrete, general], [general, concrete]].map((decls, i) => ({
            name: "prefer concrete signature " + i, source: body("let x 1\n" + decls.join("\n"), invoke),
            code: "type.function_value.capturing_unsupported", marked: "id",
        })),
    ];
}

function rankedFunctionValues(): Input[] {
    const body = (lines: string) => accepted + use + "\n    " + lines.replaceAll("\n", "\n    ") + "\n";
    const unused = "fn id <.U, .T> %fn .T .T \\x: x\n";
    const unresolved = "type.generic_call.unresolved_type_args";
    const invoke = "\nlet f %fn bool fn bool i32 @id\n0";
    const first = "fn id <.T> %fn .T fn bool i32 \\_\\_: 1";
    const last = "fn id <.T> %fn bool fn .T i32 \\_\\_: 2";
    const one = "fn id <.T> %fn .T fn .T i32 \\_\\_: 5";
    const two = "fn id <.T, .U> %fn .T fn .U i32 \\_\\_: x";
    const ambiguous = "type.overload.ambiguous";
    return [
        { name: "unused type argument", source: body(unused + "let f %fn i32 i32 @id\n0"), code: unresolved, marked: "id" },
        { name: "unused type parameter in a call", source: body(unused + "id 4"), code: unresolved, marked: "id" },
        { name: "unused type parameter in a pipe", source: body(unused + "4 |> id"), code: unresolved, marked: "id" },
        {
            name: "renamed parameters",
            source: body(one + "\nfn id <.U> %fn .U fn .U i32 \\_\\_: 5" + invoke), counts: [4, 0, 0],
        },
        {
            name: "different parameter order",
            source: body("let x 4\n" + two + "\nfn id <.A, .B> %fn .B fn .A i32 \\_\\_: 5" + invoke),
            code: ambiguous, marked: "id",
        },
        {
            name: "different equally specific positions", source: body(first + "\n" + last + invoke),
            code: ambiguous, marked: "id",
        },
        ...[[two, one], [one, two]].map((decls, i) => ({
            name: "prefer fewer type parameters " + i,
            source: body("let x 4\n" + decls.join("\n") + invoke),
            counts: [5, 0, 0] as [number, number, number],
        })),
        ...[[one, first], [first, one]].map((decls, i) => ({
            name: "prefer specific arguments " + i,
            source: body("let x 4\n" + decls.join("\n").replace("_: 5", "_: x") + invoke),
            counts: [5, 0, 0] as [number, number, number],
        })),
    ];
}

function inheritedSignatures(): Input[] {
    const body = (lines: string) => accepted + use + "\n    " + lines.replaceAll("\n", "\n    ") + "\n";
    const id = "let a %.K 1\nfn id %fn .K .K \\x: x\n";
    const outer = "fn outer <.T> %fn .T .T \\u:\n    fn inner %fn .T .T \\x: x\n    ";
    const mismatch = "type.overload.no_match";
    return [
        { name: "inherited label in argument", source: body(id + "let _ id false\n0"), code: mismatch, marked: "false" },
        { name: "inherited label in pipe", source: body(id + "let _ false |> id\n0"), code: mismatch, marked: "false" },
        { name: "inherited label fixes function type", source: body(id + "let f @id\nlet _ f 7\n0"), counts: [5, 0, 0] },
        {
            name: "inherited function argument", source: body(id + "let f @id\nlet _ f false\n0"),
            code: "type.argument.mismatch", marked: "false",
        },
        {
            name: "inherited label type mismatch", source: body(id + "let f %fn str str @id\n0"),
            code: "type.annotation.mismatch", marked: "%fn str str",
        },
        {
            name: "enclosing parameter fixes function type",
            source: body(outer + "let f @inner\n    f u\nlet _ outer 7\n0"), counts: [5, 0, 0],
        },
        {
            name: "rigid argument of inner function", source: body(outer + "inner 1\nlet _ outer true\n0"),
            code: mismatch, marked: "1",
        },
        {
            name: "explicit type parameter shadows enclosing label",
            source: body("let a %.K 5\nfn id <.K> %fn .K .K \\x: x\nlet _ id true\n0"), counts: [4, 0, 0],
        },
        {
            name: "local parameter with enclosing result",
            source: body("let a %.K 1\nfn id <.U> %fn .U .K \\_: a\nid true"), counts: [3, 0, 0],
        },
    ];
}

function callResultLocations(): Input[] {
    const body = (lines: string) => accepted + use + "\n    " + lines.replaceAll("\n", "\n    ") + "\n";
    const code = "type.annotation.mismatch";
    const plain = "fn check %fn i32 bool \\_: true\n";
    const generic = "fn check <.T> %fn .T bool \\_: true\n";
    return [
        { name: "forward return mismatch", source: body("fn use %fn void i32 \\void: check 3\n" + plain + "0"), code, marked: "check", after: "\\void: " },
        { name: "call result mismatch", source: body(plain + "check 7"), code, marked: "check" },
        { name: "generic call result mismatch", source: body(generic + "check 7"), code, marked: "check" },
        { name: "piped result mismatch", source: body(plain + "7 |> check"), code, marked: "check" },
        { name: "generic piped result mismatch", source: body(generic + "7 |> check"), code, marked: "check" },
        { name: "annotation on a call", source: body(plain + "let k %i32 check 7\n0"), code, marked: "%i32" },
        { name: "annotation on a generic call", source: body(generic + "let k %i32 check 7\n0"), code, marked: "%i32" },
        {
            name: "annotation conflicts with inherited result",
            source: body("let a %.K 1\nfn id <.U> %fn .U .K \\_: a\nlet y %bool id true\n0"),
            code, marked: "%bool",
        },
        {
            name: "argument and expected result disagree",
            source: body("fn id <.T> %fn .T .T \\x: x\nlet k %bool id 5\n0"),
            code: "type.generic_constraint.conflict", marked: "id",
        },
    ];
}

function adjacentTypes(): Input[] {
    const definitions =
        "struct A:\n    value %i32\nstruct B:\n    value %i32\nenum Parcel:\n    Empty\n" +
        "struct Cell<.T>:\n    item %.T\n";
    const local = (argument: string, parameter: string) => accepted + definitions + use +
        "\n    fn read %fn " + argument + " i32 \\_: 7\n    let f %fn " + parameter + " i32 @read\n    0\n";
    const checked: [number, number, number] = [3, 0, 0];
    const code = "type.annotation.mismatch";
    return [
        { name: "successive structs", source: local("B", "B"), counts: checked },
        { name: "enum after struct", source: local("Parcel", "Parcel"), counts: checked },
        { name: "generic after enum", source: local("Cell B", "Cell B"), counts: checked },
        { name: "distinct structs", source: local("B", "A"), code, marked: "%fn A i32" },
        { name: "distinct kinds", source: local("Parcel", "B"), code, marked: "%fn B i32" },
        { name: "distinct parameters", source: local("Cell B", "Cell A"), code, marked: "%fn Cell A i32" },
    ];
}

function constructorValues(reverse: boolean): Input[] {
    const structure = "struct Check:\n    value %i32\n";
    const enumeration = "enum Status:\n    Check %i32\n";
    const declarations = reverse ? enumeration + structure : structure + enumeration;
    const expression = (text: string) => accepted + declarations + use + "\n    " + text + "\n    0\n";
    const checked: [number, number, number] = [2, 0, 0];
    const inputs: Input[] = [
        { name: "struct call", source: expression("let value %Check Check 4"), counts: checked },
        { name: "variant call", source: expression("let value %Status Check 8"), counts: checked },
        { name: "struct value", source: expression("let f %fn i32 Check @Check"), counts: checked },
        { name: "variant value", source: expression("let f %fn i32 Status @Check"), counts: checked },
        { name: "ambiguous call", source: expression("let value Check 4"), code: "type.overload.ambiguous", marked: "Check" },
        { name: "invalid result", source: expression("let value %bool Check 4"), code: "type.overload.no_match", marked: "Check" },
        { name: "invalid argument", source: expression("let f %fn bool Status @Check"), code: "type.overload.no_match", marked: "Check" },
    ];
    return inputs.map(input => ({ ...input, name: input.name + (reverse ? " enum first" : " struct first") }));
}

function constructorFields(): Input[] {
    const expression = (text: string) => accepted + "struct Pair:\n    x %i32\n    y %bool\n" + use + "\n    " + text + "\n    0\n";
    return [
        { name: "field order", source: expression("let value %Pair Pair 4 true"), counts: [2, 0, 0] },
        { name: "constructor argument order", source: expression("let f %fn i32 fn bool Pair @Pair"), counts: [2, 0, 0] },
        { name: "reversed fields", source: expression("let value %Pair Pair true 4"), code: "type.overload.no_match", marked: "true" },
        {
            name: "reversed constructor argument types", source: expression("let f %fn bool fn i32 Pair @Pair"),
            code: "type.annotation.mismatch", marked: "%fn bool fn i32 Pair",
        },
    ];
}

function conflictingItems(): Input[] {
    const structure = "struct Clash:\n    field %i32\n";
    const enumeration = "enum Clash:\n    Empty\n";
    const callable = "fn Clash %fn i32 i32 \\x: x\n";
    const check = (items: string) => accepted + items + use + "0\n";
    const code = "resolve.item.name_conflict";
    return [
        fixture("driver_declaration_diagnostics", 3, code, "Foo"),
        fixture("driver_declaration_diagnostics", 4, code, "Foo"),
        { name: "enum after struct conflict", source: check(structure + enumeration), code, marked: "Clash" },
        { name: "struct after enum conflict", source: check(enumeration + structure), code, marked: "Clash" },
        { name: "struct after function conflict", source: check(callable + structure), code, after: "fn ", marked: "Clash" },
        { name: "function after enum conflict", source: check(enumeration + callable), code, marked: "Clash" },
    ];
}

function traitRequirements(): Input[] {
    const trait = "trait Show:\n    fn show %fn Self i32 \\x: 1\n";
    const integer = trait + "impl Show for i32:\n    fn show %fn i32 i32 \\x: x\n";
    const other = "trait Other:\n    fn score %fn Self i32 \\x: 1\nimpl Other for bool:\n    fn score %fn bool i32 \\x: 1\n";
    const display = "    fn display <.T: Show> %fn .T i32 \\_: 3\n";
    const overloaded = "    fn display <.U: Other> %fn .U i32 \\_: 4\n";
    const body = (program: string, environment = integer, functions = display) =>
        accepted + environment + use + "\n" + functions + "    " + program + "\n";
    const code = "type.trait_bound.unsatisfied";
    const marked = "display";
    const bool = "let f %fn bool i32 @display\n    f true";
    const number = "let f %fn i32 i32 @display\n    f 7";
    const both = integer + "impl Show for bool:\n    fn show %fn bool i32 \\x: 1\n" + other;
    const named = "struct Point:\n    x %i32\nstruct Size:\n    x %i32\n";
    const point = named + trait + "impl Show for Point:\n    fn show %fn Point i32 \\x: 1\n";
    const result: Input[] = [
        { name: "trait call", source: body("display 7"), counts: [2, 0, 0] },
        { name: "trait pipe", source: body("7 |> display"), counts: [2, 0, 0] },
        { name: "trait function value", source: body(number), counts: [3, 0, 0] },
        { name: "absent impl in call", source: body("display true"), code, marked },
        { name: "absent impl in pipe", source: body("true |> display"), code, marked },
        { name: "absent impl in function value", source: body(bool), code, marked },
        { name: "trait without impl", source: body(number, trait), code, marked },
        { name: "unknown trait", source: body("display 7", ""), code: "type.trait_bound.unknown", after: "fn display <.", marked: "T" },
        { name: "nominal evidence", source: body("let f %fn Point i32 @display\n    0", point), counts: [3, 0, 0] },
        { name: "distinct nominal evidence", source: body("let f %fn Size i32 @display\n    0", point), code, marked },
        {
            name: "trait reference conflict",
            source: body(bool, integer, "    fn display %fn bool bool \\x: x\n" + display),
            code, marked,
        },
        {
            name: "type parameter names do not distinguish declarations",
            source: body(number, integer, display + "    fn display <.U: Show> %fn .U i32 \\_: 4\n"), counts: [4, 0, 0],
        },
        {
            name: "trait bound distinguishes declarations",
            source: body(number, integer, display + "    fn display <.U> %fn .U i32 \\_: 4\n"),
            code: "type.overload.ambiguous", marked,
        },
    ];
    for (const [index, declarations] of [display + overloaded, overloaded + display].entries()) {
        result.push(
            { name: "trait selected by argument " + index, source: body("display true", integer + other, declarations), counts: [3, 0, 0] },
            { name: "trait selected by value " + index, source: body(number, integer + other, declarations), counts: [4, 0, 0] },
            { name: "ambiguous trait call " + index, source: body("display true", both, declarations), code: "type.overload.ambiguous", marked },
            { name: "ambiguous trait value " + index, source: body(bool, both, declarations), code: "type.overload.ambiguous", marked },
        );
    }
    return result;
}

function rankedCalls(): Input[] {
    const capture = "type.function_value.capturing_unsupported";
    const ambiguous = "type.overload.ambiguous";
    const cases: Input[] = [];
    const pair = (name: string, earlier: string, later: string, code?: string) => {
        const calls = ["id true true", "true |> id true"];
        for (const [order, declarations] of [[earlier, later], [later, earlier]].entries()) {
            const head = accepted + use + "\n    let x 4\n    " + declarations.join("\n    ") + "\n";
            for (const call of calls) {
                const source = head + "    fn invoke %fn i32 i32 \\_: " + call + "\n    let f @invoke\n    0\n";
                const entry = { name: name + " " + order + " " + call, source };
                const captures = code === capture && order === 0;
                if (captures || code === ambiguous) cases.push({ ...entry, code, marked: captures ? "invoke" : "id" });
                else cases.push({ ...entry, counts: [6, 0, 0] });
            }
        }
    };
    const generic = "fn id <.T> %fn .T fn .T i32 \\_\\_: x";
    const specialized = "fn id <.A> %fn .A fn bool i32 \\_\\_: 5";
    const independent = "fn id <.T, .U> %fn .T fn .U i32 \\_\\_: x";
    const renamed = "fn id <.U> %fn .U fn .U i32 \\_\\_: 5";
    pair("first equivalent signature", generic, renamed, capture);
    pair("prefer fewer parameters", independent, renamed);
    pair("prefer more concrete parameter", generic, specialized);
    pair("tied specificity", specialized, "fn id <.T> %fn bool fn .T i32 \\_\\_: 4", ambiguous);
    pair("distinct binding order", independent, "fn id <.A, .B> %fn .B fn .A i32 \\_\\_: 5", ambiguous);
    const head = accepted + "trait Show:\n    fn show %fn Self i32 \\x: 1\nimpl Show for i32:\n    fn show %fn i32 i32 \\x: x\n" +
        use + "\n    let x 1\n";
    const unbounded = "    fn id <.T> %fn .T i32 \\_: x\n";
    const bounded = "    fn id <.T: Show> %fn .T i32 \\_: x\n";
    const concrete = "    fn id %fn i32 i32 \\n: n\n";
    for (let i = 0; i <= 2; i++) {
        const declarations = [unbounded, bounded];
        declarations.splice(i, 0, concrete);
        for (const call of ["id 7", "7 |> id"]) {
            const source = head + declarations.join("") + "    fn invoke %fn i32 i32 \\_: " + call + "\n    let f @invoke\n    0\n";
            cases.push({ name: "concrete preferred over tied generics " + i + " " + call, source, counts: [7, 0, 0] });
        }
    }
    return cases;
}

function captureOrder(): Input[] {
    const body = (...lines: string[]) => accepted + use + "\n    " + lines.join("\n    ") + "\n    0\n";
    const read = "fn read %fn void i32 \\void: ";
    const get = "fn get %fn void i32 \\void: ";
    const bool = "fn read %fn bool i32 \\_: a";
    const integer = "fn read %fn i32 i32 \\_: 1";
    const cycle = "resolve.initializer.cycle";
    const mutable = "resolve.initializer.mutable_dependency";
    const checked: [number, number, number] = [4, 0, 0];
    const result: Input[] = [
        { name: "capture initializer", source: body("let a read", read + "a"), code: cycle, marked: "read", after: "let a " },
        { name: "captured alias", source: body("let a read", "let b a", read + "b"), code: cycle, marked: "a", after: "let b " },
        { name: "captured forward value", source: body("let a b", "let b read", read + "a"), code: cycle, marked: "read", after: "let b " },
        { name: "transitive capture", source: body("let a read", read + "get", get + "a"), code: cycle, marked: "read", after: "let a " },
        { name: "recursion without capture", source: body("let a read", read + "get", get + "read"), counts: checked },
        { name: "immutable capture", source: body("let a read", "let b 1", read + "b"), counts: checked },
        { name: "mutable capture after declaration", source: body("let mut b 1", "let a read", read + "b"), counts: checked },
        { name: "mutable initializer", source: body("let mut a read", read + "a"), code: mutable, marked: "read", after: "let mut a " },
        { name: "early mutable capture", source: body("let a read", "let mut b 1", read + "b"), code: mutable, marked: "read", after: "let a " },
        {
            name: "early transitive mutable capture", source: body("let a read", "let mut b 1", read + "get", get + "b"),
            code: mutable, marked: "read", after: "let a ",
        },
        { name: "captured boolean parameter", source: body("let a read false", bool), code: cycle, marked: "read", after: "let a " },
        { name: "local shadows initializer", source: body("let a read", read, "    let a 4", "    a"), counts: checked },
        { name: "new binding before captured read", source: body("let a read", "let a 3", read + "a"), counts: checked },
        {
            name: "mutually dependent captured values", source: body("let a read", "let b get", read + "b", get + "a"),
            code: cycle, marked: "get", after: "let b ",
        },
    ];
    for (const [i, declarations] of [[bool, integer], [integer, bool]].entries()) {
        result.push(
            {
                name: "selected capture " + i, source: body("let a read true", ...declarations),
                code: cycle, marked: "read", after: "let a ",
            },
            {
                name: "piped capture " + i, source: body("let a true |> read", ...declarations),
                code: cycle, marked: "read", after: "let a true |> ",
            },
            { name: "unselected capture " + i, source: body("let a read 4", ...declarations), counts: checked },
        );
    }
    return result;
}

function forwardCaptures(): Input[] {
    const read = "fn read %fn void i32 \\void: ";
    const body = (...lines: string[]) => accepted + use + "\n    " + lines.join("\n    ") + "\n    0\n";
    const assignment = "type.assignment.mismatch";
    const returned = "type.return.mismatch";
    const address = "type.function_value.capturing_unsupported";
    const checked: [number, number, number] = [3, 0, 0];
    const cases: Input[] = [
        { name: "captured forward declaration", source: body(read + "x", "let x 4"), counts: checked },
        { name: "captured annotated declaration", source: body(read + "x", "let x %i32 4"), counts: checked },
        { name: "capture type requirement", source: body(read + "x", "let x true"), code: assignment, marked: "true" },
        { name: "capture aliases", source: body(read + "x", "let x y", "let y false"), code: assignment, marked: "false" },
        { name: "capture type annotation", source: body(read + "x", "let x %bool true"), code: returned, marked: "x", after: "\\void: " },
        { name: "earlier binding visible", source: body("let x 3", read + "x", "let x false"), counts: [4, 0, 0] },
        { name: "first later binding visible", source: body(read + "x", "let x 1", "let x true"), counts: [4, 0, 0] },
        { name: "parameter shadows capture", source: body("fn read %fn i32 i32 \\x: x", "let x false"), counts: checked },
        { name: "capture after reference", source: body("let f @read", read + "x", "let x 4"), code: address, marked: "read", after: "let f @" },
        { name: "capture before reference", source: body(read + "x", "let f @read", "let x 4"), code: address, marked: "read", after: "let f @" },
        { name: "earlier capture cycle", source: body(read + "x", "let x read"), code: "resolve.initializer.cycle", marked: "read" },
        { name: "unknown name outside function", source: body(read + "4", "let z bad"), code: "resolve.identifier.undefined", marked: "bad" },
    ];
    const take = "fn take %fn i32 i32 \\x: x\n";
    const caller = (value: string) => accepted + take + use + "\n    " + read + "take x\n    let x " + value + "\n    0\n";
    cases.push(
        { name: "capture argument", source: caller("4"), counts: [4, 0, 0] },
        { name: "capture argument type requirement", source: caller("true"), code: assignment, marked: "true" },
        { name: "capture argument annotation", source: caller("%bool true"), code: "type.overload.no_match", marked: "x", after: "take " },
    );
    return cases;
}

function completeValues(): Input[] {
    const local = (expression: string, definitions = "") =>
        accepted + definitions + use + "\n    let x 1\n    " + expression + "\n";
    const code = "type.stack.extra_values";
    const mismatch = "type.overload.no_match";
    const unary = "fn x %fn i32 i32 \\value: value\n";
    const boolean = "fn x %fn bool i32 \\_: 9\n";
    const f = "fn f %fn i32 i32 \\value: value\n";
    const cases: Input[] = [
        { name: "value with extra literal", source: local("x 2"), code, marked: "2" },
        { name: "value with extra boolean", source: local("x true"), code, marked: "true" },
        { name: "value with extra negative literal", source: local("x -2"), code, marked: "-2" },
        { name: "value with extra address", source: local("x @f", f), code, marked: "f" },
        { name: "value with extra annotation", source: local("x %i32 2"), code, marked: "2" },
        { name: "value with unknown name", source: local("x unknown"), code: "resolve.identifier.undefined", marked: "unknown" },
        { name: "value piped to a function", source: local("x |> f", f), counts: [3, 0, 0] },
        { name: "direct function after binding", source: local("x 2", unary), counts: [3, 0, 0] },
        { name: "direct mismatch after binding", source: local("x true", unary), code: mismatch, marked: "true" },
        { name: "direct negative mismatch", source: local("x -2", boolean), code: mismatch, marked: "-2" },
        { name: "direct address mismatch", source: local("x @f", unary + f), code: mismatch, marked: "f" },
        { name: "extra after direct call", source: local("x 2 3", unary), code, marked: "3" },
        { name: "extra after argument", source: local("x 2 @f", unary + f), code, marked: "f" },
        { name: "extra after argument annotation", source: local("x 2 %bool true", unary), code, marked: "true" },
    ];
    for (const [i, declarations] of [unary + boolean, boolean + unary].entries()) {
        cases.push(
            { name: "resolved before extra value " + i, source: local("x 1 false", declarations), code, marked: "false" },
            { name: "resolved before extra literal " + i, source: local("x true -2", declarations), code, marked: "-2" },
            { name: "resolved direct overload " + i, source: local("x true", declarations), counts: [4, 0, 0] },
        );
    }
    return cases;
}

function fieldAndPipeInputs(): Input[] {
    const read = "fn read %fn i32 i32 \\x: x\n";
    const check = (expression: string, value = "2", declarations = "") =>
        accepted + read + declarations + use + "\n    let x " + value + "\n    " + expression + "\n";
    const code = "type.field.invalid_access";
    const pipe = "type.pipe.invalid";
    const returnError = [{ code: "type.return.mismatch", marked: "read" }];
    const declarations = "fn make %fn void i32 \\void: 3\n";
    return [
        { name: "primitive field", source: check("x.field"), code, marked: "x.field" },
        { name: "primitive field chain", source: check("x.field.next", "true"), code, marked: "x.field.next" },
        { name: "primitive field with spaces", source: check("x . data", "\"ab\""), code, marked: "x . data" },
        {
            name: "primitive field as address", source: check("@x.field"), code, marked: "x.field",
            additional: [{ code: "type.function_ref.requires_callable", marked: "x.field" }],
        },
        { name: "primitive field as argument", source: check("read x.field"), code, marked: "x.field" },
        { name: "primitive field as input", source: check("x.field |> read"), code, marked: "x.field" },
        { name: "primitive field before stack check", source: check("read 2 x.field"), code, marked: "x.field" },
        {
            name: "argument before field", source: check("read true x.field"), code: "type.overload.no_match", marked: "true",
            additional: [{ code, marked: "x.field" }],
        },
        { name: "numeric field", source: check("x.0"), code: "parser.identifier.expected", marked: "0", additional: [{ code: "parser.token.unexpected", marked: ".0" }] },
        { name: "numeric nested field", source: check("x.data.3"), code: "parser.identifier.expected", marked: "3", additional: [{ code: "parser.token.unexpected", marked: ".3" }] },
        { name: "extra input before pipe", source: check("x 3 |> read"), code: pipe, marked: "x 3 |> read", additional: returnError },
        { name: "extra call before pipe", source: check("read 2 3 |> read"), code: pipe, marked: "read 2 3 |> read", additional: returnError },
        {
            name: "extra nullary input before pipe", source: check("make 2 |> read", "2", declarations),
            code: pipe, marked: "make 2 |> read", additional: returnError,
        },
        { name: "extra after pipe", source: check("read 2 |> read 3"), code: "type.stack.extra_values", marked: "3" },
    ];
}

function qualifiedConstructors(): Input[] {
    const declaration = "enum Ticket:\n    Open %i32\n    Blank\n";
    const finish = "fn finish %fn Ticket i32 \\t: 1\n";
    const call = (expr: string, more = "") => accepted + declaration + finish + more + use + expr + "\n";
    return [
        { name: "qualified constructor", source: call("finish Ticket::Open 2"), counts: [2, 0, 0] },
        { name: "constructor with negative field", source: call("finish Ticket::Open -2"), counts: [2, 0, 0] },
        { name: "unqualified constructor", source: call("finish Open 2"), counts: [2, 0, 0] },
        { name: "constructor between pipes", source: call("2 |> Ticket::Open |> finish"), counts: [2, 0, 0] },
        { name: "constructor before pipe", source: call("Ticket::Open 2 |> finish"), counts: [2, 0, 0] },
        { name: "constructor with spaces", source: call("finish Ticket :: Open 2"), counts: [2, 0, 0] },
        { name: "variant without payload", source: call("finish Ticket::Blank"), counts: [2, 0, 0] },
        {
            name: "qualified constructor as a function value",
            source: call("apply @Ticket::Open", "fn apply %fn fn i32 Ticket i32 \\f: 1\n"), counts: [3, 0, 0],
        },
        {
            name: "same variant name in distinct enums",
            source: call("finish Ticket::Open 2", "enum Permit:\n    Open %i32\n"), counts: [2, 0, 0],
        },
        {
            name: "same name in function and variant",
            source: call("finish Ticket::Open 2", "fn Open %fn i32 bool \\x: true\n"), counts: [3, 0, 0],
        },
        {
            name: "qualified constructor beside matching function signature",
            source: call("finish Ticket::Open 2", "fn Open %fn i32 Ticket \\x: Ticket::Open x\n"), counts: [3, 0, 0],
        },
        {
            name: "local name does not hide qualified variant",
            source: call("\n    let Open 1\n    finish Ticket::Open 2"), counts: [3, 0, 0],
        },
        {
            name: "qualified constructor result in binding",
            source: call("\n    let t %Ticket Ticket::Open 2\n    t |> finish"), counts: [3, 0, 0],
        },
        { name: "wrong variant payload", source: call("finish Ticket::Open true"), code: "type.overload.no_match", marked: "true" },
        { name: "wrong variant result", source: call("Ticket::Open 2"), code: "type.annotation.mismatch", marked: "Ticket::Open" },
    ];
}

function qualifiedDiagnostics(): Input[] {
    const declaration = "enum Ticket:\n    Open %i32\n";
    const finish = "fn finish %fn Ticket i32 \\t: 1\n";
    const id = "fn id %fn i32 i32 \\x: x\n";
    const permit = "enum Permit:\n    Open %i32\n";
    const call = (expr: string, more = "") => accepted + declaration + finish + id + more + use + expr + "\n";
    const unresolved = "resolve.identifier.undefined";
    const mismatch = "type.annotation.mismatch";
    return [
        { name: "missing variant", source: call("finish Ticket::Missing 2"), code: unresolved, marked: "Ticket::Missing" },
        { name: "ordinary function used as a variant", source: call("Ticket::id 2"), code: unresolved, marked: "Ticket::id" },
        { name: "missing enum", source: call("finish Other::Open 2"), code: unresolved, marked: "Other::Open" },
        { name: "missing enum on a pipe", source: call("2 |> Other::Open |> finish"), code: unresolved, marked: "Other::Open" },
        { name: "missing enum with extra whitespace", source: call("finish Other :: Open 2"), code: unresolved, marked: "Other :: Open" },
        { name: "missing module alias", source: call("finish Other::Ticket::Open 2"), code: unresolved, marked: "Other::Ticket::Open" },
        { name: "unresolved qualified function", source: call("Other::id 2"), code: unresolved, marked: "Other::id" },
        { name: "qualified local", source: call("\n    let x 2\n    Other::x"), code: unresolved, marked: "Other::x" },
        {
            name: "unresolved qualified initializer",
            source: call("\n    let n %i32 Other::id 2\n    n"), code: unresolved, marked: "Other::id",
        },
        {
            name: "unresolved qualified function value",
            source: call("apply @Other::Open", "fn apply %fn fn i32 Ticket i32 \\_: 1\n"), code: unresolved, marked: "Other::Open",
        },
        { name: "nested result location", source: call("finish id 2"), code: mismatch, marked: "id" },
        { name: "doubly nested result location", source: call("finish id id 2"), code: mismatch, marked: "id", after: "\\void: finish " },
        { name: "nested piped result location", source: call("id Ticket::Open 2 |> id"), code: mismatch, marked: "Ticket::Open" },
        { name: "variant belongs to a different enum", source: call("finish Permit::Open 2", permit), code: mismatch, marked: "Permit::Open" },
        {
            name: "nested result inside annotated binding",
            source: call("\n    let x %i32 finish Permit::Open 2\n    x", permit), code: mismatch, marked: "Permit::Open",
        },
    ];
}

function higherOrder(): Input[] {
    const name = "function_value_parameters";
    return [
        { ...fixture(name, 1), counts: [3, 0, 0] },
        { ...fixture(name, 2), counts: [3, 0, 0] },
        { ...fixture(name, 3), counts: [4, 0, 0] },
        { ...fixture(name, 4), counts: [4, 0, 0] },
        { ...fixture(name, 5), counts: [4, 0, 0] },
        { ...fixture(name, 6), counts: [4, 0, 0] },
        { ...fixture(name, 7), counts: [4, 0, 0] },
        { ...fixture(name, 8), counts: [4, 0, 0] },
        { ...fixture(name, 9), counts: [4, 0, 0] },
        { ...fixture(name, 10), counts: [4, 0, 0] },
        fixture(name, 11, "type.argument.arity_mismatch", "relay"),
        fixture(name, 12, "type.function_value.capturing_unsupported", "get"),
        fixture(name, 13, "type.stack.extra_values", "5"),
        { ...fixture(name, 14, "type.return.mismatch", "id"), after: "@" },
        fixture(name, 15, "type.overload.no_match", "ident"),
        { ...fixture(name, 16), counts: [3, 0, 0] },
        { ...fixture(name, 17), counts: [4, 0, 0] },
    ];
}

function inlineFunctionChoice(): Input[] {
    const declarations = [
        "fn read %fn i32 bool \\_: true\n",
        "fn read %fn i32 i32 \\x: x\n",
        "fn other %fn i32 i32 \\_: 0\n",
        "fn apply %fn fn i32 i32 fn i32 i32 \\f\\x: f x\n",
    ];
    const cases: Input[] = [];
    for (const reverse of [false, true]) {
        const order = reverse ? declarations.slice().reverse() : declarations;
        const start = accepted + order.join("") + use;
        for (const expr of [
            "apply if true @read @other 42",
            "apply %fn i32 i32 if %bool read 42 then read else other 42",
            "apply if if true true false @read @other 42",
        ]) {
            cases.push({ name: "conditional argument " + reverse + " " + expr, source: start + expr + "\n", counts: [5, 0, 0] });
        }
    }
    cases.push({
        name: "inactive conditional operand in a pure caller",
        source: accepted + identities[0] + "fn noisy %impure fn i32 i32 \\x: x\n" + use + "id if true 42 noisy 9\n",
        code: "effect.pure.calls_impure", marked: "noisy",
    });
    return cases;
}

function returnedFunctions(): Input[] {
    const identity = identities[0];
    const zero = "fn pick %fn void fn i32 i32 \\void: @id\n";
    const left = "fn select %fn i32 fn i32 i32 \\_: @id\n";
    const invoke = "fn apply %fn fn i32 i32 fn i32 i32 \\f\\x: f x\n";
    const prefix = accepted + identity + zero + left + invoke;
    const call = (text: string) => prefix + use + text + "\n";
    const checked: [number, number, number] = [5, 0, 0];
    const callback = accepted + "fn emit %impure fn i32 i32 \\x: x\nfn get %fn bool impure fn i32 i32 \\_: @emit\n";
    return [
        { name: "zero parameters before application", source: call("pick 3"), counts: checked },
        { name: "apply returned function", source: call("select 0 4"), counts: checked },
        { name: "apply nested result", source: call("id select 0 5"), counts: checked },
        { name: "result of pipe target", source: call("0 |> select 6"), counts: checked },
        { name: "application before pipe", source: call("select 0 7 |> id"), counts: checked },
        { name: "application inside initializer", source: call("\n    let n %i32 select 0 8\n    n"), counts: [6, 0, 0] },
        { name: "pass result to higher-order function", source: call("apply select 0 9"), counts: checked },
        { name: "pass returned function on a pipe", source: call("select 0 |> apply 10"), counts: checked },
        { name: "apply with unexpected argument", source: call("pick true"), code: "type.argument.mismatch", marked: "true" },
        { name: "extra argument after application", source: call("pick 1 2"), code: "type.stack.extra_values", marked: "2" },
        { name: "return expects an integer", source: call("select 0"), code: "type.annotation.mismatch", marked: "select" },
        { name: "pipe expects an integer", source: call("select 0 |> id"), code: "type.annotation.mismatch", marked: "select" },
        {
            name: "impure callback returned to pure caller", source: callback + use + "get true 4\n",
            code: "effect.pure.calls_impure", marked: "get",
        },
        {
            name: "impure callback returned to impure caller",
            source: callback + "fn main %impure fn void i32 \\void: get true 4\n", counts: [3, 0, 0],
        },
    ];
}

const inputs: Input[] = [
    ...higherOrder(),
    ...returnedFunctions(),
    ...inlineFunctionChoice(),
    ...qualifiedDiagnostics(),
    ...qualifiedConstructors(),
    ...fieldAndPipeInputs(),
    ...completeValues(),
    ...forwardCaptures(),
    ...captureOrder(),
    ...rankedCalls(),
    ...traitRequirements(),
    ...conflictingItems(),
    ...adjacentTypes(),
    ...constructorValues(false),
    ...constructorValues(true),
    ...constructorFields(),
    { ...fixture("driver_declaration_diagnostics", 7), counts: [1, 2, 0] },
    fixture("driver_declaration_diagnostics", 10, "type.overload.ambiguous", "Check"),
    ...callResultLocations(),
    ...inheritedSignatures(),
    ...rankedFunctionValues(),
    ...contextualFunctionValues(),
    ...capturedFunctions(),
    ...parameterScopes(),
    ...localFunctions(),
    ...localInitializers(),
    ...statementBoundaries(),
    ...shadowedCalls(),
    ...singleLineBodies(),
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
    ...nestedGenerics(),
    ...scopedGenerics(),
    ...conditionalScopes(),
    fixture("overload", 30, "type.overload.no_match", "true"),
    fixture("ret_f64_example", 1, "type.return.mismatch", "1.25"),
    fixture("str_i32_boundaries", 1, "type.annotation.mismatch", "%str"),
    fixture("str_i32_boundaries", 2, "type.annotation.mismatch", "%i32"),
    fixture("str_i32_boundaries", 3, "type.return.mismatch", "\"not a pointer\""),
    ...genericCalls(identities),
    ...genericCalls([...identities].reverse()),
    { ...fixture("function_value_arguments", 7), counts: [5, 0, 0] },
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
            let same and eq label.span.start start eq label.span.end end
            if and same eq code selfhost_diag_code_name diag.code 0 4

fn check_source %impure fn str impure fn str impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \source\code\start\end\checked\expressions\functions:
    let vfs unwrap_ok selfhost_vfs_add unwrap_ok selfhost_vfs_new "main.nepl" source
    let status match selfhost_pipeline_load_root &vfs selfhost_compile_request_default "main.nepl":
        Result::Err diag: compare_diagnostic diag code start end
        Result::Ok loaded:
            let verdict match selfhost_pipeline_check_loaded_root &loaded:
                Result::Ok summary:
                    let body summary.functions
                    let same and eq body.deferred_expressions expressions eq body.deferred_functions functions
                    let count if lt checked 0 gt body.checked_expressions 0 eq body.checked_expressions checked
                    if:
                        ne code ""
                        then: 1
                        else:
                            if and same count 0 2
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
    const checker = harness();
    const scope = compilerSessionScope(api);
    const { session, invoke } = scope;
    try {
        const bytes = invoke(() => session.compile_source_with_vfs_and_profile("/virtual/check.nepl", checker, files, "release"));
        const module = new WebAssembly.Module(Uint8Array.from(bytes));
        assert.deepEqual(WebAssembly.Module.imports(module), []);
        for (const [index, input] of inputs.entries()) {
            const { diagnostics }: { diagnostics: Diagnostic[] } =
                invoke(() => input.first ? api.analyze_parse(input.source) : api.analyze_semantics_with_vfs("/virtual/entry.nepl", input.source, {}));
            const errors = diagnostics.filter(d => d.severity === "error");
            if (input.code) {
                const actual = errors.map(d => ({ code: d.code, start: d.primary.start, end: d.primary.end }));
                assert.deepEqual(input.first ? actual.slice(0, 1) : actual, expectedDiagnostics(input), "Rust " + input.name);
            } else {
                assert.deepEqual(errors, [], "Rust " + input.name);
            }
            const { main } = new WebAssembly.Instance(module).exports;
            assert.equal(typeof main, "function");
            assert.equal((main as (mode: number) => number)(index), 0, "self-host " + input.name);
        }
    } finally {
        scope.free();
    }
});
