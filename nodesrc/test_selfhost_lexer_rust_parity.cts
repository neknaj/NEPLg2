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

// 同じ長さ・接頭辞の識別子と、予約語を含む識別子を交互に並べる。
// 期待値は仕様上の綴りと種類から構築し、どちらの処理系にも依存しない。
function keywords() {
    const words = [
        ["fn", "KwFn"], ["let", "KwLet"], ["mut", "KwMut"], ["noshadow", "KwNoShadow"],
        ["set", "KwSet"], ["if", "KwIf"], ["while", "KwWhile"], ["cond", "KwCond"],
        ["then", "KwThen"], ["else", "KwElse"], ["do", "KwDo"], ["struct", "KwStruct"],
        ["enum", "KwEnum"], ["match", "KwMatch"], ["trait", "KwTrait"], ["impl", "KwImpl"],
        ["for", "KwFor"], ["pub", "KwPub"], ["block", "KwBlock"], ["Tuple", "KwTuple"],
        ["mlstr", "KwMlstr"], ["unit", "UnitLiteral"], ["void", "VoidMarker"],
        ["true", "BoolLiteral"], ["false", "BoolLiteral"],
    ] as const;
    let source = "";
    const expected: Token[] = [];
    function add(word: string, kind = "Ident") {
        const start = source.length;
        source += word;
        expected.push(tok(kind, start, source.length, kind === "Ident" || kind === "BoolLiteral" ? word : null));
        source += " ";
    }
    for (const [word, kind] of words) {
        add(word.slice(0, -1) + "_");
        add(word, kind);
        add(word + "2");
    }
    add("tuple");
    add("TRue");
    add("_");
    expected.push(tok("Newline", source.length, source.length));
    source += "\n";
    expected.push(tok("Eof", source.length, source.length));
    return { id: "keywords_and_identifiers", source, expected };
}

// 基数の接頭辞を伴う表記は、無効な桁があっても単一の引数として保持する。
function prefixedIntegers() {
    const literals = [
        "0b101010", "0B0", "0o52", "0O0", "0x2a", "0X2A",
        "0b", "0O", "0x", "0b102", "0o8", "0xZ", "0x01_", "0b1suffix", "0x80000000",
    ];
    const source = "add " + literals.join(" ") + "\n";
    const expected = [tok("Ident", 0, 3, "add")];
    let start = 4;
    for (const word of literals) {
        expected.push(tok("IntLiteral", start, start + word.length, word));
        start += word.length + 1;
    }
    expected.push(tok("Newline", source.length - 1, source.length - 1));
    expected.push(tok("Eof", source.length, source.length));
    return { id: "prefixed_integers", source, expected };
}

// 許可されたエスケープと Unicode スカラー値の両端を、復号後の値とともに検査する。
function quotedLiterals() {
    const literals = [
        ['"あ\\n\\r\\t\\\\\\"\\0\\xFF𠮷"', "StringLiteral", 'あ\n\r\t\\"\0ÿ𠮷'],
        ["'\\b'", "CharLiteral", "8"],
        ["'\\f'", "CharLiteral", "12"],
        ["'\\''", "CharLiteral", "39"],
        ["'\\x00'", "CharLiteral", "0"],
        ["'\\u{0}'", "CharLiteral", "0"],
        ["'\\u{10FFFF}'", "CharLiteral", "1114111"],
        ["'𠮷'", "CharLiteral", "134071"],
    ] as const;
    let source = "";
    const expected: Token[] = [];
    for (const [word, kind, value] of literals) {
        const start = Buffer.byteLength(source);
        source += word;
        expected.push(tok(kind, start, Buffer.byteLength(source), value));
        source += " ";
    }
    const end = Buffer.byteLength(source);
    expected.push(tok("Newline", end, end), tok("Eof", end, end));
    return { id: "quoted_literals", source, expected };
}

const fixtures = [
    quotedLiterals(),
    keywords(),
    prefixedIntegers(),
    // 字句解析器は構文解析器が禁止する丸括弧も個々のトークンとして識別する。
    {
        id: "delimiter_tokens",
        source: "<> " + String.fromCodePoint(40, 41) + "\n",
        expected: [
            tok("LAngle", 0, 1),
            tok("RAngle", 1, 2),
            tok("LParen", 3, 4),
            tok("RParen", 4, 5),
            tok("Newline", 5, 5),
            tok("Eof", 6, 6),
        ],
    },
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
#intrinsic "unreachable"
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
            tok('Newline', 166, 166),
            tok('KwFn', 167, 169),
            tok('Ident', 170, 174, 'main'),
            tok('Percent', 175, 176),
            tok('KwFn', 176, 178),
            tok('VoidMarker', 179, 183),
            tok('Ident', 184, 187, 'i32'),
            tok('Backslash', 188, 189),
            tok('VoidMarker', 189, 193),
            tok('Colon', 193, 194),
            tok('Newline', 194, 194),
            tok('Indent', 195, 195),
            tok('KwLet', 199, 202),
            tok('KwMut', 203, 206),
            tok('Ident', 207, 208, 'x'),
            tok('IntLiteral', 209, 213, '0x2a'),
            tok('Semicolon', 213, 214),
            tok('Newline', 214, 214),
            tok('KwSet', 219, 222),
            tok('Ident', 223, 224, 'x'),
            tok('FloatLiteral', 225, 228, '1.5'),
            tok('Semicolon', 228, 229),
            tok('Newline', 229, 229),
            tok('KwIf', 234, 236),
            tok('KwCond', 237, 241),
            tok('BoolLiteral', 242, 246, 'true'),
            tok('KwThen', 247, 251),
            tok('CharLiteral', 252, 255, '97'),
            tok('KwElse', 256, 260),
            tok('StringLiteral', 261, 264, 's'),
            tok('Newline', 264, 264),
            tok('Ident', 269, 275, 'Result'),
            tok('PathSep', 275, 277),
            tok('Ident', 277, 279, 'Ok'),
            tok('Ident', 280, 281, 'x'),
            tok('Newline', 281, 281),
            tok('Dedent', 282, 282),
            tok('Eof', 282, 282),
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

// 指定した部分だけを診断範囲とする。UTF-8 バイト数は両処理系から独立に求める。
function diagnostic(id: string, kind: string, before: string, marked: string, after = "") {
    const start = Buffer.byteLength(before);
    const end = start + Buffer.byteLength(marked);
    return { id, source: before + marked + after, error: { kind, start, end } };
}

const invalidString = "lexer.string.invalid_escape";
const invalidChar = "lexer.char.invalid";
const errors = [
    ...["é", "あ", "𠮷"].flatMap(ch => [
        diagnostic("string_escape_" + ch, invalidString, 'x "文', "\\" + ch, '" 42\n'),
        diagnostic("char_escape_" + ch, invalidChar, "x '", "\\" + ch, "' 42\n"),
        diagnostic("char_extra_" + ch, invalidChar, "'甲", ch, "' 42\n"),
        diagnostic("unknown_" + ch, "lexer.token.unknown", "x ", ch, " 42\n"),
    ]),
    diagnostic("string_backspace", invalidString, '"', "\\b", '"'),
    diagnostic("string_form_feed", invalidString, '"', "\\f", '"'),
    diagnostic("string_single_quote", invalidString, '"', "\\'", '"'),
    diagnostic("string_hex", invalidString, '"', "\\x", 'G1"'),
    diagnostic("string_unicode", invalidString, '"', "\\u", '{0}"'),
    diagnostic("string_end", "lexer.string.unterminated", "x ", '"あ'),
    diagnostic("string_line", "lexer.string.unterminated", "x ", '"あ', '\n"b"\n'),
    diagnostic("string_escape_end", "lexer.string.unterminated", "", '"x\\', '\r\n"b"'),
    diagnostic("char_end", invalidChar, "", "'"),
    diagnostic("char_line", invalidChar, "", "'あ", "\r\n'c'"),
    diagnostic("char_empty", invalidChar, "'", "'"),
    diagnostic("char_extra", invalidChar, "'a", "b", "c"),
    diagnostic("char_escape_end", invalidChar, "'", "\\"),
    diagnostic("char_escape_extra", invalidChar, "", "'\\n", "b'"),
    diagnostic("char_hex_missing", invalidChar, "'", "\\x", "'"),
    diagnostic("char_hex_first", invalidChar, "'", "\\xあ", "a'"),
    diagnostic("char_hex_second", invalidChar, "'", "\\xA𠮷", "'"),
    diagnostic("unicode_brace", invalidChar, "'", "\\u", "0'"),
    diagnostic("unicode_empty", invalidChar, "'", "\\u{", "}'"),
    diagnostic("unicode_digit", invalidChar, "'", "\\u{0あ", "}'"),
    diagnostic("unicode_digits", invalidChar, "'", "\\u{1234567", "8}'"),
    diagnostic("unicode_surrogate", invalidChar, "'", "\\u{D800}", "'"),
    diagnostic("unicode_overflow", invalidChar, "'", "\\u{110000}", "'"),
];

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
                                    unit
                        Option::None:
                            #intrinsic "unreachable"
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
