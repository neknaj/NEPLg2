#!/usr/bin/env node
// 同一のソースから得たトークン列と最初のエラーを、両処理系で個別に照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const path: typeof import("node:path") = require("node:path");
const { candidateDistDirs } = require("./util_paths.js");
const { loadCompilerFromCandidates } = require("./compiler_loader.js");

type Entry = { kind: string, start: number, end: number };
type Token = Entry & { value: string | null };
type RustToken = { kind: string, span: { start: number, end: number }, value?: unknown };

function tok(kind: string, start: number, end: number, value: string | null = null): Token {
    return { kind, start, end, value };
}

function normalizeToken(token: RustToken): Token {
    return tok(token.kind, token.span.start, token.span.end, "value" in token ? String(token.value) : null);
}

const fixtures = [
    {
        id: 'directives_keywords_literals',
        source: `#target core
#import "std/test" as *
#use "std/prelude"
#if[target=core]
#if[profile=debug]
#capability io
#prelude "std/prelude"
#no_prelude
#intrinsic "unreachable" <> ()
fn main %fn void i32 \\void:
    let mut x 0x2a;
    set x 1.5;
    if cond true then 'a' else "s"
    Result::Ok x
`,
        expected: [
            tok('DirTarget', 0, 12, 'core'),
            tok('Newline', 12, 12),
            tok('DirImport', 13, 36, '"std/test" as *'),
            tok('Newline', 36, 36),
            tok('DirUse', 37, 55, '"std/prelude"'),
            tok('Newline', 55, 55),
            tok('DirIfTarget', 56, 72, 'core'),
            tok('Newline', 72, 72),
            tok('DirIfProfile', 73, 91, 'debug'),
            tok('Newline', 91, 91),
            tok('DirCapability', 92, 106, 'io'),
            tok('Newline', 106, 106),
            tok('DirPrelude', 107, 129, '"std/prelude"'),
            tok('Newline', 129, 129),
            tok('DirNoPrelude', 130, 141),
            tok('Newline', 141, 141),
            tok('DirIntrinsic', 142, 152),
            tok('StringLiteral', 153, 166, 'unreachable'),
            tok('LAngle', 167, 168),
            tok('RAngle', 168, 169),
            tok('LParen', 170, 171),
            tok('RParen', 171, 172),
            tok('Newline', 172, 172),
            tok('KwFn', 173, 175),
            tok('Ident', 176, 180, 'main'),
            tok('Percent', 181, 182),
            tok('KwFn', 182, 184),
            tok('VoidMarker', 185, 189),
            tok('Ident', 190, 193, 'i32'),
            tok('Backslash', 194, 195),
            tok('VoidMarker', 195, 199),
            tok('Colon', 199, 200),
            tok('Newline', 200, 200),
            tok('Indent', 201, 201),
            tok('KwLet', 205, 208),
            tok('KwMut', 209, 212),
            tok('Ident', 213, 214, 'x'),
            tok('IntLiteral', 215, 219, '0x2a'),
            tok('Semicolon', 219, 220),
            tok('Newline', 220, 220),
            tok('KwSet', 225, 228),
            tok('Ident', 229, 230, 'x'),
            tok('FloatLiteral', 231, 234, '1.5'),
            tok('Semicolon', 234, 235),
            tok('Newline', 235, 235),
            tok('KwIf', 240, 242),
            tok('KwCond', 243, 247),
            tok('BoolLiteral', 248, 252, 'true'),
            tok('KwThen', 253, 257),
            tok('CharLiteral', 258, 261, '97'),
            tok('KwElse', 262, 266),
            tok('StringLiteral', 267, 270, 's'),
            tok('Newline', 270, 270),
            tok('Ident', 275, 281, 'Result'),
            tok('PathSep', 281, 283),
            tok('Ident', 283, 285, 'Ok'),
            tok('Ident', 286, 287, 'x'),
            tok('Newline', 287, 287),
            tok('Dedent', 288, 288),
            tok('Eof', 288, 288),
        ],
    },
    {
        id: 'mlstr_url_and_trailing_spaces',
        source: '##: https://a  \r\n',
        expected: [
            tok('MlstrLine', 0, 15, 'https://a  '),
            tok('Newline', 15, 15),
            tok('Eof', 17, 17),
        ],
    },
    {
        id: 'doc_mlstr_and_raw_blocks',
        source: `//: doc
##: text
#wasm:
    local.get 0
#llvmir:
    ret i32 0
`,
        expected: [
            tok('DocComment', 0, 7, 'doc'),
            tok('Newline', 7, 7),
            tok('MlstrLine', 8, 16, 'text'),
            tok('Newline', 16, 16),
            tok('DirWasm', 17, 23),
            tok('Newline', 23, 23),
            tok('Indent', 24, 24),
            tok('WasmText', 28, 39, 'local.get 0'),
            tok('Newline', 39, 39),
            tok('Dedent', 40, 40),
            tok('DirLlvmIr', 40, 48),
            tok('Newline', 48, 48),
            tok('Indent', 49, 49),
            tok('LlvmIrText', 53, 62, 'ret i32 0'),
            tok('Newline', 62, 62),
            tok('Dedent', 63, 63),
            tok('Eof', 63, 63),
        ],
    },
    {
        id: "physical_lines_and_eof",
        source: "\r\n  // 注釈\r\n//: あ\r\n##: https://a//b  \r\nlet x 1  // 文",
        expected: [
            tok("DocComment", 15, 22, "あ"),
            tok("Newline", 22, 22),
            tok("MlstrLine", 24, 42, "https://a//b  "),
            tok("Newline", 42, 42),
            tok("KwLet", 44, 47),
            tok("Ident", 48, 49, "x"),
            tok("IntLiteral", 50, 51, "1"),
            tok("Newline", 59, 59),
            tok("Eof", 59, 59),
        ],
    },
    {
        id: "final_line_without_lf",
        source: "##:\n##:  あ  ",
        expected: [
            tok("MlstrLine", 0, 3, ""),
            tok("Newline", 3, 3),
            tok("MlstrLine", 4, 14, " あ  "),
            tok("Newline", 14, 14),
            tok("Eof", 14, 14),
        ],
    },
    {
        id: "comments_and_blank_lines",
        source: "  \r\n// a\n  ",
        expected: [tok("Eof", 11, 11)],
    },
];

const errors: { id: string, source: string, error: Entry }[] = [];

function probe(sources: string[]) {
    // テスト用のホスト関数へ、トークン名または診断コードと半開区間を順に渡す。
    return String.raw`#target core
#entry main
#indent 4
#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "neplg2/core/infra/diag" as *
#import "neplg2/core/syntax/lexer" as *
#import "neplg2/core/syntax/token" as *

#extern "test" "body" fn body %impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "emit" fn emit %impure fn i32 impure fn str impure fn i32 impure fn i32 unit

fn inspect %impure fn i32 impure fn str unit \id\source:
    match lex_all_with_file_id source id:
        Result::Err diag:
            emit id selfhost_lexer_diag_code_name diag.code diag.span.start diag.span.end
        Result::Ok tokens:
            let mut i 0
            while lt i len &tokens:
                do:
                    match get &tokens i:
                        Option::Some token:
                            emit id token_kind_name token.kind token.span.start token.span.end
                            match selfhost_mlstr_body_span source token:
                                Option::Some span:
                                    body id span.start span.end
                                Option::None:
                                    ()
                        Option::None:
                            #intrinsic "unreachable" <> ()
                    set i add i 1
            free tokens

fn main %impure fn void i32 \void:
${sources.map((s, i) => `    inspect ${i} ${JSON.stringify(s)}`).join("\n")}
    0
`;
}

function selfHosted(bytes: Uint8Array, sources: string[]) {
    const entries: Entry[][] = sources.map(() => []);
    const bodies: string[][] = sources.map(() => []);
    const input = sources.map(source => Buffer.from(source));
    const decoder = new TextDecoder("utf-8", { fatal: true });
    const module = new WebAssembly.Module(Uint8Array.from(bytes));
    const exports: WebAssembly.Exports = new WebAssembly.Instance(module, {
        test: {
            body(id: number, start: number, end: number) {
                assert.ok(0 <= start && start <= end && end <= input[id].length);
                bodies[id].push(decoder.decode(input[id].subarray(start, end)));
            },
            emit(id: number, address: number, start: number, end: number) {
                // Wasm 版の str はバイト長を示す little-endian の u32 と UTF-8 の列を格納する。
                const memory = exports.memory as WebAssembly.Memory;
                const len = new DataView(memory.buffer).getUint32(address, true);
                const kind = decoder.decode(new Uint8Array(memory.buffer, address + 4, len));
                entries[id].push({ kind, start, end });
            }
        }
    }).exports;
    assert.equal((exports.main as () => number)(), 0);
    return { entries, bodies };
}

async function main() {
    const { api } = await loadCompilerFromCandidates(candidateDistDirs(process.argv[2] ?? ""));
    const cases = [...fixtures, ...errors];
    const session = new api.CompilerSession();
    try {
        const sources = cases.map(c => c.source);
        const source = probe(sources);
        const bytes = session.compile_source_with_vfs_and_profile("/virtual/lexer.nepl", source, {}, "release");
        const { entries, bodies } = selfHosted(bytes, sources);
        for (const [index, c] of cases.entries()) {
            const result = api.analyze_lex(c.source);
            assert.equal(result.stage, "lex", c.id);
            if ("error" in c) {
                const [first] = result.diagnostics.filter((d: { severity: string }) => d.severity === "error");
                assert.ok(first, c.id);
                assert.deepEqual({ kind: first.code, start: first.primary.start, end: first.primary.end }, c.error, "Rust: " + c.id);
                assert.deepEqual(entries[index], [c.error], "self-host: " + c.id);
            } else {
                assert.equal(result.ok, true, c.id);
                assert.deepEqual(result.diagnostics, [], c.id);
                assert.deepEqual(result.tokens.map(normalizeToken), c.expected, "Rust: " + c.id);
                // セルフホスト版は元のソースと範囲を保持し、値の復号を意味解析で行う。
                const expected = c.expected.map(({ kind, start, end }) => ({ kind, start, end }));
                assert.deepEqual(entries[index], expected, "self-host: " + c.id);
                const lines = c.expected.filter(t => t.kind === "MlstrLine").map(t => t.value);
                assert.deepEqual(bodies[index], lines, "self-host mlstr: " + c.id);
            }
        }
    } finally {
        session.free();
    }
    console.log(JSON.stringify({
        ok: true,
        fixtures: fixtures.length,
        total_tokens: fixtures.reduce((n, f) => n + f.expected.length, 0),
        diagnostics: errors.length
    }, null, 2));
}

main().catch(error => {
    console.error(error);
    process.exitCode = 1;
});
