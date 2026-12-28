// Rust 版、セルフホスト版の参照実行と Wasm 生成に同じソースと期待値を渡す。
const header = '#entry run\n#target core\n#import "core/math/i32" as *\n// ソースの位置はバイト単位である。\n';
const unary = String.raw`fn step %fn i32 i32 \x: add x 1
fn previous %fn i32 i32 \x: sub x 1
fn apply %fn fn i32 i32 fn i32 i32 \f\x: f x
`;
const select = String.raw`fn choose %fn bool fn i32 i32 \flag:
    if flag:
        then: @step
        else: @previous
`;

// 仮引数に渡す関数の引数を同時に受け取る場合と、呼び出しが関数を返す場合を区別する。
const examples = {
    factory: {
        body: unary + select + String.raw`fn factory %fn fn bool fn i32 i32 i32 \g: apply g true 41
fn run %fn i32 i32 \x: add factory @choose x
`,
        values: [[0, 42], [1, 43]],
    },
    forwardFactory: {
        body: String.raw`fn run %fn i32 i32 \x: add factory %fn bool fn i32 i32 @choose x
fn factory %fn fn bool fn i32 i32 i32 \g: apply %fn i32 i32 g false 41
` + select + unary,
        values: [[0, 40], [1, 41]],
    },
    immediateFactory: {
        body: unary + select + String.raw`fn run %fn i32 i32 \x: invoke @choose x
fn invoke %fn fn bool fn i32 i32 fn i32 i32 \g\x: g lt x 0 x
`,
        values: [[-43, -42], [43, 42]],
    },
    forwardedFactory: {
        body: unary + select + String.raw`fn invoke %fn fn bool fn i32 i32 fn i32 i32 \g\x: g true x
fn run %fn i32 i32 \x: forward x @choose
fn forward %fn i32 fn fn bool fn i32 i32 i32 \x\g: invoke @g x
`,
        values: [[41, 42], [-5, -4]],
    },
    nestedFactory: {
        body: unary + select + String.raw`fn run %fn i32 i32 \x: invoke @pick x
fn pick %fn bool fn bool fn i32 i32 \_: @choose
fn invoke %fn fn bool fn bool fn i32 i32 fn i32 i32 \g\x: g true false x
`,
        values: [[43, 42], [-5, -6]],
    },
    // 戻り値だけが異なる候補を、式の型注釈と仮引数の期待型から同じ定義へ解決する。
    typedOverloads: {
        body: String.raw`fn read %fn i32 bool \x: lt x 0
fn read %fn i32 i32 \x: add x 1
fn run %fn i32 i32 \x: if %bool read %i32 x apply %fn i32 i32 @read x sub %i32 read %i32 x 2
` + unary,
        values: [[-43, -42], [43, 42]],
    },
    inferredOverloads: {
        body: unary + String.raw`fn run %fn i32 i32 \x: if read x apply @read x sub read x 2
fn read %fn i32 i32 \x: add x 1
fn read %fn i32 bool \x: lt x 0
`,
        values: [[-43, -42], [43, 42]],
    },
    // 関数の本体が単独の名前でも、戻り値の型から定義と呼び出しの有無を決定する。
    typedFunctionChoice: {
        body: unary + String.raw`fn read %fn i32 bool \x: lt x 0
fn read %fn i32 i32 \x: add x 1
fn run %fn i32 i32 \x: apply %fn i32 i32 if %bool read x @read @previous x
`,
        values: [[-43, -42], [43, 42]],
    },
    inferredFunctionChoice: {
        body: String.raw`fn run %fn i32 i32 \x: apply if read x then read else previous x
fn read %fn i32 i32 \x: add x 1
fn read %fn i32 bool \x: lt x 0
` + unary,
        values: [[-43, -42], [43, 42]],
    },
    nestedFunctionChoice: {
        body: unary + select + String.raw`fn run %fn i32 i32 \x: apply if if lt x 0 true false choose true choose false x
`,
        values: [[-43, -42], [43, 42]],
    },
    returnedOverloads: {
        body: unary + String.raw`fn run %fn i32 i32 \x: apply %fn i32 i32 make lt x 0 x
fn make %fn bool fn i32 bool \_: @negative
fn make %fn bool fn i32 i32 \b: if b @step @previous
fn negative %fn i32 bool \x: lt x 0
`,
        values: [[-43, -42], [43, 42]],
    },
    bareReference: {
        body: String.raw`fn read %fn i32 bool \x: lt x 0
fn read %fn i32 i32 \x: add x 1
fn pick %fn void fn i32 i32 \void: read
fn run %fn i32 i32 \x: pick x
`,
        values: [[41, 42], [-5, -4]],
    },
    annotatedReference: {
        body: String.raw`fn run %fn i32 i32 \x: pick x
fn pick %fn void fn i32 i32 \void: %fn i32 i32 read
fn read %fn i32 i32 \x: add x 1
fn read %fn i32 bool \x: lt x 0
`,
        values: [[41, 42], [-5, -4]],
    },
    bareNullary: {
        body: String.raw`fn seed %fn void i32 \void: 41
fn seed %fn void bool \void: true
fn pick %fn i32 fn void i32 \_: seed
fn invoke %fn fn void i32 i32 \f: f
fn run %fn i32 i32 \x: add invoke pick x x
`,
        values: [[1, 42], [-5, 36]],
    },
    typedNullary: {
        body: String.raw`fn run %fn i32 i32 \x: add invoke pick x x
fn invoke %fn fn void i32 i32 \f: f
fn pick %fn i32 fn void i32 \_: %fn void i32 @seed
fn seed %fn void bool \void: true
fn seed %fn void i32 \void: 41
`,
        values: [[1, 42], [-5, 36]],
    },
    forwardParameter: {
        body: unary + String.raw`fn keep %fn fn i32 i32 fn i32 i32 \f: f
fn run %fn i32 i32 \x: apply keep @step x
`,
        values: [[41, 42], [-5, -4]],
    },
    typedReference: {
        body: unary + String.raw`fn run %fn i32 i32 \x: %i32 %. apply %fn . i32 %fn i32 . @step %i32 x
`,
        values: [[41, 42], [-5, -4]],
    },
    typedArgument: {
        body: unary + select + String.raw`fn run %fn i32 i32 \x: apply %fn i32 i32 choose %bool lt x 0 %i32 x
`,
        values: [[-43, -42], [43, 42]],
    },
    typedPipe: {
        body: unary + select + String.raw`fn run %fn i32 i32 \x: %i32 lt x 0 |> %fn i32 i32 choose |> %i32 apply x
`,
        values: [[-43, -42], [43, 42]],
    },
    typedBranches: {
        body: unary + String.raw`fn run %fn i32 i32 \x: apply select lt x 0 x
fn select %fn bool fn i32 i32 \flag:
    %fn i32 i32 if:
        %bool flag
        %fn i32 i32 @step
        %fn i32 i32 @previous
`,
        values: [[-43, -42], [43, 42]],
    },
    binaryCallback: {
        body: String.raw`fn run %fn i32 i32 \x: invoke @delta x
fn invoke %fn fn bool fn i32 i32 fn i32 i32 \g\x: g lt x 0 x
fn delta %fn bool fn i32 i32 \flag\x: if flag add x 1 sub x 1
`,
        values: [[-43, -42], [43, 42]],
    },
    noArgFactory: {
        body: unary + String.raw`fn run %fn i32 i32 \x: factory @pick x
fn factory %fn fn void fn i32 i32 fn i32 i32 \g\x: apply g x
fn pick %fn void fn i32 i32 \void: %fn i32 i32 @step
`,
        values: [[41, 42], [-5, -4]],
    },
} as const;

const cases = { header, unary, select, examples };
export type HigherOrderCases = typeof cases;
module.exports = cases;
