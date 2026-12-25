// 同じ入力を Rust 版とセルフホスト版の構文解析器に渡し、両者を独立した期待値と照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { test }: typeof import("node:test") = require("node:test");
const { loadCompilerFromDist } = require("./compiler_loader.js");

const inputs: [string, string, boolean][] = [
    ["a single group", "(add 1 2)", true],
    ["nested groups", "add (mul 1 2) (sub 3 4)", true],
    ["intrinsic without types", "#intrinsic \"unreachable\" ()", true],
    ["intrinsic with empty type arguments", "#intrinsic \"unreachable\" <> ()", true],
    ["intrinsic taking one unit value", "#intrinsic \"example\" (())", true],
    ["grouped intrinsic argument", "#intrinsic \"store\" <i32> (16, (add 1 2))", true],
    ["punctuation in a literal", "print \"日本(,>\"", true],
    ["missing closing parenthesis", "add (mul 2 3", false],
    ["extra closing parenthesis", "add 1 2)", false],
    ["legacy tuple", "(1, 2)", false],
    ["empty first argument", "#intrinsic \"store\" <i32> (,1)", false],
    ["empty middle argument", "#intrinsic \"store\" <i32> (1,,3)", false],
    ["empty last argument", "#intrinsic \"store\" <i32> (1,)", false],
    ["missing type argument delimiter", "#intrinsic \"store\" <i32 (1,2)", false],
    ["missing value argument list", "#intrinsic \"store\" <i32> 1", false],
    ["intrinsic name without quotes", "#intrinsic store (1, 2)", false],
    ["legacy tuple inside an argument", "#intrinsic \"store\" <i32> (1,(2,3))", false],
];

function parserProgram(sources: string[]) {
    const checks = sources.map((source, i) =>
        `    set rejected add rejected mul ${2 ** i} parse_error ${JSON.stringify(source)}`
    );
    return String.raw`#entry main
#target core
#indent 4
#import "core/math" as *
#import "core/result" as *
#import "neplg2/core/syntax/parser/module_parser" as *
#import "neplg2/core/syntax/ast/module_ast" as *

fn parse_error %impure fn str i32 \source:
    match selfhost_parse_module_source source:
        Result::Ok ast:
            selfhost_module_ast_free ast
            0
        Result::Err _diag:
            1

fn main %impure fn void i32 \void:
    let mut rejected %i32 0
${checks.join("\n")}
    rejected
`;
}

test("Rust and self-hosted parsers distinguish groups, arguments and tuples", async () => {
    const dist = process.argv[2] ?? process.env.NEPL_DIST ?? path.join(__dirname, "../dist");
    const { api } = await loadCompilerFromDist(path.resolve(dist));
    const cases = inputs.map(([name, expression, accept]) => ({
        name, source: `fn main %fn void i32 \\void:\n    ${expression}\n`, accept
    }));
    cases.push({
        name: "function type and type parameter bound",
        source: "fn apply <.T: Clone> %fn (fn .T .T) fn .T .T \\f\\x:\n    f x\n",
        accept: true
    }, {
        name: "anonymous type parameter inside parentheses",
        source: "struct Cell<.T>:\n    value %.T\nfn example %fn void i32 \\void:\n    let box %Cell (.) Cell 1\n    0\n",
        accept: true
    });

    // 下位 31 ビットを使い、Wasm の符号付き i32 の範囲に収める。
    assert.ok(cases.length <= 31);
    const session = new api.CompilerSession();
    try {
        const source = parserProgram(cases.map(c => c.source));
        const bytes = session.compile_source_with_vfs_and_profile("/virtual/parsers.nepl", source, {}, "release");
        const module = new WebAssembly.Module(Uint8Array.from(bytes));
        const { main } = new WebAssembly.Instance(module).exports;
        assert.equal(typeof main, "function");
        const rejected: number = (main as () => number)();
        for (const [i, c] of cases.entries()) {
            const diagnostics = api.analyze_parse(c.source).diagnostics;
            const errors = diagnostics.filter((d: { severity: string }) => d.severity === "error");
            assert.equal(errors.length === 0, c.accept, `Rust: ${c.name} ${JSON.stringify(errors)}`);
            assert.equal((rejected & (1 << i)) === 0, c.accept, `self-host: ${c.name}`);
        }
    } finally {
        session.free();
    }
});
