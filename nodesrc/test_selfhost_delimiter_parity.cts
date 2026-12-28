// 同じ入力を Rust 版とセルフホスト版の構文解析器に渡し、両者を独立した期待値と照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromDist } = require("./compiler_loader.js");
const { loadStdlibVfsFromFs } = require("./stdlib_vfs_cache.js");

const inputs: [string, string, boolean][] = [
    ["prefix expression", "add mul 1 2 sub 3 4", true],
    ["adjacent type arguments", "pick<bool, i32> 42 true", true],
    ["type argument on a function reference", "let f @keep<i32>", true],
    ["type argument on a pipe target", "5 |> %i32 keep<i32>", true],
    ["type ascribed argument", "keep %i32 1", true],
    ["unclosed type argument", "keep<i32 1", false],
    ["empty type arguments", "keep<> 1", false],
    ["trailing comma in type arguments", "keep<i32,> 1", false],
    ["intrinsic without operands", "#intrinsic \"unreachable\"", true],
    ["intrinsic with type arguments", "#intrinsic \"store\" <i32> 16 7", true],
    ["intrinsic with a reference", "#intrinsic \"borrow\" <.T> &region", true],
    ["intrinsic with one unit value", "#intrinsic \"example\" unit", true],
    ["punctuation in a literal", "print \"日本(,>\"", true],
    ["parenthesis in a character literal", "print ')'", true],
    ["comment containing parentheses", "1 // (comment)", true],
    ["double quote in a character, then comment", "'\"' // (comment)", true],
    ["escaped quote in a character, then comment", "'\\\"' // (comment)", true],
    ["missing type argument delimiter", "#intrinsic \"store\" <i32", false],
    ["intrinsic name without quotes", "#intrinsic store 1 2", false],
];

type ParserCase = {
    name: string;
    source: string;
    accept: boolean;
    expected?: { code: string; start: number; end: number };
};

function rejectAt(name: string, marked: string, code = "parser.identifier.reserved_keyword"): ParserCase {
    const matched = /«([^«»]+)»/u.exec(marked);
    assert.ok(matched && marked.indexOf("«") === marked.lastIndexOf("«"));
    const start = Buffer.byteLength(marked.slice(0, matched.index));
    const end = start + Buffer.byteLength(matched[1]);
    return { name, source: marked.replace(matched[0], matched[1]), accept: false, expected: { code, start, end } };
}

function parserProgram(sources: ParserCase[]) {
    const checks = sources.map(({ source, expected }, i) =>
        `    set rejected add rejected mul ${2 ** i} parse_error ${JSON.stringify(source)} ${JSON.stringify(expected?.code ?? "")} ${expected?.start ?? 0} ${expected?.end ?? 0}`
    );
    return String.raw`#entry main
#target core
#indent 4
#import "core/math" as *
#import "core/traits/eq" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/syntax/parser/module_parser" as *
#import "neplg2/core/syntax/ast/module_ast" as *

fn expected_error %fn SelfhostDiagnostic fn str fn i32 fn i32 i32 \diag\code\start\end:
    match diag.primary_label:
        Option::Some label:
            let same and eq label.span.start start eq label.span.end end
            if and same eq selfhost_diag_code_name diag.code code 1 0
        Option::None: 0

fn parse_error %impure fn str impure fn str impure fn i32 impure fn i32 i32 \source\code\start\end:
    match selfhost_parse_module_source source:
        Result::Ok ast:
            selfhost_module_ast_free ast
            0
        Result::Err diag:
            if eq end 0 1 expected_error diag code start end

fn main %impure fn void i32 \void:
    let mut rejected %i32 0
${checks.join("\n")}
    rejected
`;
}

async function checkCases(cases: ParserCase[]) {
    const dist = process.argv[2] ?? process.env.NEPL_DIST ?? path.join(__dirname, "../dist");
    const { api } = await loadCompilerFromDist(path.resolve(dist));
    // 下位 31 ビットを使い、Wasm の符号付き i32 の範囲に収める。
    assert.ok(cases.length <= 31);
    const session = new api.CompilerSession();
    try {
        const source = parserProgram(cases);
        const files = loadStdlibVfsFromFs(path.resolve(__dirname, "../stdlib"));
        const bytes = session.compile_source_with_vfs_and_profile("/virtual/parsers.nepl", source, files, "release");
        const module = new WebAssembly.Module(Uint8Array.from(bytes));
        const { main } = new WebAssembly.Instance(module).exports;
        assert.equal(typeof main, "function");
        const rejected: number = (main as () => number)();
        for (const [i, c] of cases.entries()) {
            const diagnostics = api.analyze_parse(c.source).diagnostics;
            const errors = diagnostics.filter((d: { severity: string }) => d.severity === "error");
            assert.equal(errors.length === 0, c.accept, `Rust: ${c.name} ${JSON.stringify(errors)}`);
            if (c.expected) {
                assert.equal(errors[0].code, c.expected.code, c.name);
                assert.equal(errors[0].primary.start, c.expected.start, c.name);
                assert.equal(errors[0].primary.end, c.expected.end, c.name);
            }
            assert.equal((rejected & (1 << i)) === 0, c.accept, `self-host: ${c.name}`);
        }
    } finally {
        session.free();
    }
}

test("Rust and self-hosted parsers distinguish intrinsic arguments and declarations", async () => {
    const cases: ParserCase[] = inputs.map(([name, expression, accept]) => ({
        name, source: `fn main %fn void i32 \\void:\n    ${expression}\n`, accept
    }));
    cases.push({
        name: "function type and type parameter bound",
        source: "fn apply <.T: Clone> %fn fn .T .T fn .T .T \\f\\x:\n    f x\n",
        accept: true
    }, {
        name: "anonymous type parameter",
        source: "struct Cell<.T>:\n    value %.T\nfn example %fn void i32 \\void:\n    let box %Cell . Cell 1\n    0\n",
        accept: true
    }, {
        name: "public NoShadow fn",
        source: "pub fn noshadow keep<.T> %fn .T .T \\x:\n    x\n",
        accept: true
    }, {
        name: "public Linear enum",
        source: "pub linear enum Packet<.T>:\n    Sent %.T\n",
        accept: true
    }, {
        name: "private Linear enum",
        source: "linear enum Ticket:\n    Issued\n",
        accept: true
    }, {
        name: "private Ordinary fn",
        source: "fn linear %fn i32 i32 \\linear:\n    linear\n",
        accept: true
    });

    await checkCases(cases);
});

test("expression type annotations use % while type arguments stay next to the name", async () => {
    const head = "fn main %fn void i32 \\void:\n    ";
    const code = "parser.syntax.legacy_token";
    await checkCases([
        rejectAt("separated type argument", head + "keep «<»i32> 1\n", code),
        rejectAt("legacy let", head + "let x «<»i32> 1\n", code),
        rejectAt("pipe", head + "1 |> keep «<»i32>\n", code),
        { name: "annotated operand", source: head + "keep %i32 1\n", accept: true },
    ]);
});

test("the first parenthesis has its own diagnostic and a one-byte UTF-8 range", async () => {
    const header = "fn main %fn void i32 \\void:\n    ";
    const code = "parser.parentheses_not_allowed";
    await checkCases([
        { name: "two statements", source: header + "1; 2\n", accept: true },
        { name: "block", source: header + "block 1; 2\n", accept: true },
        rejectAt("single expression", header + "«(»add 1 2)\n", code),
        rejectAt("nested expression", header + "add «(»mul 1 2) (sub 3 4)\n", code),
        rejectAt("unclosed", header + "add «(»mul 2 3\n", code),
        rejectAt("closing only", header + "add 1 2«)»\n", code),
        rejectAt("empty unit", header + "«(»)\n", code),
        rejectAt("statement", header + "«(»1; 2)\n", code),
        rejectAt("block", header + "«(»block 1; 2)\n", code),
        rejectAt("legacy tuple", header + "«(»1, 2)\n", code),
        rejectAt("function parameter type", "fn use %fn «(»fn i32 i32) i32 \\f: f 1\n", code),
        rejectAt("function return type", "fn f %fn bool «(»fn i32 i32) \\b: @id\n", code),
        rejectAt("legacy signature", "fn old <«(»i32)->i32> (x): x\n", code),
        rejectAt("legacy external signature", "#extern \"env\" \"f\" fn f <«(»i32)->i32>\n", code),
        { name: "external name", source: "#extern \"env\" \"name()\" fn f %fn i32 i32\n", accept: true },
        rejectAt("legacy parameters", "fn old %fn i32 i32 «(»x): x\n", code),
        rejectAt("type argument", header + "let item %Cell «(».) Cell 1\n", code),
        rejectAt("intrinsic with no arguments", header + "#intrinsic \"unreachable\" «(»)\n", code),
        rejectAt("legacy intrinsic", header + "#intrinsic \"store\" <i32> «(»16, (add 1 2))\n", code),
        rejectAt("punctuation after UTF-8", header + "let s \"あ(い)\"\n    add 1 «(»2)\n", code),
    ]);
});

test("parentheses in directive arguments have the same source ranges as ordinary tokens", async () => {
    const code = "parser.parentheses_not_allowed";
    const body = "\nfn f %fn void i32 \\void: 0\n";
    const header = "fn f %fn void i32 \\void:\n    ";
    const wasm = "\n        (i32.const 0)\n";
    const llvm = "\n        %n = call i32 @source()\n        ret i32 %n\n";
    await checkCases([
        { name: "test declaration", source: "#test" + body, accept: true },
        { name: "target disjunction", source: "#if[target=core&wasm|core&llvm]" + body, accept: true },
        { name: "quoted import", source: "#import \"文字(列)\" as *\n", accept: true },
        { name: "comment after entry", source: "#entry f // (comment)" + body, accept: true },
        { name: "Wasm body and header comment", source: header + "#wasm: // (comment)" + wasm, accept: true },
        { name: "LLVM body and header comment", source: header + "#llvmir: // (comment)" + llvm, accept: true },
        rejectAt("Wasm header", header + "#wasm: «(»bad)" + wasm, code),
        rejectAt("LLVM header after quoted UTF-8", header + "#llvmir: \"文字(列)\" «)»" + llvm, code),
        rejectAt("after a Wasm body", header + "#wasm:" + wasm + "fn g %fn void i32 \\void: «(»0)\n", code),
        rejectAt("target expression", "#if[target=core&«(»wasm|llvm)]" + body, code),
        rejectAt("profile expression", "#if[profile=«(»debug|release)]" + body, code),
        rejectAt("closing target parenthesis", "#if[target=core&wasm«)»]" + body, code),
        rejectAt("entry", "#entry f«(»)" + body, code),
        rejectAt("import alias", "#import \"文字(列)\" as name«(»)\n", code),
        rejectAt("use", "#use item«(»)\n", code),
        rejectAt("target", "#target core«(»)\n", code),
        rejectAt("indent", "#indent «(»4)\n", code),
        rejectAt("test", "#test«(»)" + body, code),
        rejectAt("include", "#include \"file\"«(»)\n", code),
        rejectAt("capability", "#capability read«(»)\n", code),
        rejectAt("prelude", "#prelude«(»)\n", code),
        rejectAt("no prelude", "#no_prelude«(»)\n", code),
    ]);
});

test("let modifiers reject mutable no-shadow declarations in either order", async () => {
    const header = "fn main %fn void i32 \\void:\n    ";
    const code = "parser.token.unexpected";
    await checkCases([
        { name: "mutable", source: header + "let mut x 2\n    x\n", accept: true },
        { name: "protected", source: header + "let noshadow x 2\n    x\n", accept: true },
        rejectAt("mutable then protected", header + "«let» mut noshadow x 2\n    x\n", code),
        rejectAt("protected then mutable", header + "«let» noshadow mut x 2\n    x\n", code),
        rejectAt("nested mutable binding", header + "block:\n        «let» mut noshadow x 2\n        x\n", code),
    ]);
});

test("only binding positions allow a standalone underscore", async () => {
    await checkCases([
        { name: "anonymous let", source: "fn main %fn void i32 \\void:\n    let _ 2\n    0\n", accept: true },
        { name: "anonymous mutable binding", source: "fn main %fn void i32 \\void:\n    let mut _ 2\n    0\n", accept: true },
        { name: "anonymous parameter", source: "fn ignore %fn i32 i32 \\_: 1\n", accept: true },
        { name: "named leading underscore", source: "fn use_x %fn i32 i32 \\_x: _x\n", accept: true },
        { name: "wildcard arm and payload", source: "fn main %fn void i32 \\void:\n    match item:\n        Item::Value _:\n            1\n        _: 0\n", accept: true },
        { name: "nested wildcard arms", source: "fn main %fn void i32 \\void:\n    match outer:\n        Item::Value x:\n            match x:\n                Inner::One _: 1\n                _: 2\n        _:\n            3\n", accept: true },
        { name: "ignored let in an arm", source: "fn main %fn void i32 \\void:\n    match item:\n        Item::Value x:\n            let _ x\n            1\n        _: 0\n", accept: true },
        rejectAt("read after anonymous binding", "fn main %fn void i32 \\void:\n    let _ 2\n    «_»\n"),
        rejectAt("anonymous assignment", "fn main %fn void i32 \\void:\n    let mut _ 1\n    set «_» 2\n    3\n"),
        rejectAt("underscore as a type", "fn main %fn void i32 \\void:\n    let a %Item «_» Item 2\n    0\n"),
        rejectAt("underscore as a label", "fn main %fn void i32 \\void:\n    let v %.«_» 2\n    v\n"),
        rejectAt("underscore in a parameter list", "fn ignore<.«_»> %fn i32 i32 \\x: x\n"),
        rejectAt("underscore as a function name", "fn «_» %fn i32 i32 \\x: x\n"),
        rejectAt("wildcard after a type argument", "fn main %fn void i32 \\void:\n    keep<i32> «_»\n"),
        rejectAt("wildcard in a pipe", "fn main %fn void i32 \\void:\n    let _ 1\n    «_» |> keep<i32>\n"),
        rejectAt("wildcard as a function value", "fn main %fn void i32 \\void:\n    let _ @«_»\n    0\n"),
        rejectAt("wildcard read in a nested call", "fn main %fn void i32 \\void:\n    add add 1 «_» 2\n"),
        rejectAt("wildcard read in arm body", "fn main %fn void i32 \\void:\n    match item:\n        Item::Value _: «_»\n        Item::Empty: 0\n"),
        rejectAt("wildcard read in nested match", "fn main %fn void i32 \\void:\n    match item:\n        Item::Value x:\n            match x:\n                _: «_»\n"),
        rejectAt("underscore after a path separator", "fn main %fn void i32 \\void:\n    Item::«_»\n"),
        rejectAt("unnamed field", "fn main %fn void i32 \\void:\n    value.«_»\n"),
        rejectAt("wildcard as an arm constructor", "fn main %fn void i32 \\void:\n    match item:\n        Item::«_»: 1\n"),
        rejectAt("UTF-8 before wildcard", "fn main %fn void i32 \\void:\n    let name \"あ\"\n    «_»\n"),
        rejectAt("invalid annotation after wildcard", "fn main %fn void i32 \\void:\n    let _ %Item «_» Item 1\n    0\n"),
        rejectAt("ignored variable in an intrinsic", "fn main %fn void i32 \\void:\n    #intrinsic \"store\" <i32> 0 «_»\n"),
    ]);
});
