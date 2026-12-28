// 同じ関数を外側の分岐の両側で展開する。Input の除去で枝の長さが変わる場合も検査する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources, mixedSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");

const source = "ifzero x x ifzero add x 1 div 1 0 add x x";
const inputs = [-2147483648, -41, -2, -1, 0, 1, 2, 23, 1073741824, 2147483647];
const harness = String.raw`#entry main
#target core
#no_prelude
#import "../examples/compiler/mixed/frontend" as mixed
#import "compiler/ir/compose" as join
#import "compiler/ir/compose" as { BranchTest, Composition, IrContract }
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/interpreter" as run
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "compiler/backend/wasm" as wasm
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math/i32" as *
#extern "test" "marker" fn marker %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "test" "byte" fn capture %impure fn i32 unit
#extern "test" "input" fn parameter %impure fn i32 i32
#extern "test" "output" fn report %impure fn i32 unit
#extern "test" "trap" fn trap %impure fn i32 impure fn i32 unit

fn nested %impure fn &IrFunction Composition \f:
    let signature IrContract 1 0 0 0 0 0
    let span IrSpan 7 3 11
    join::start signature span
    |> join::input 0 span
    |> join::literal 0 0 span
    |> join::branch BranchTest::LessSigned IrContract 2 0 0 0 0 0 span
    |> join::input 0 span
    |> join::apply f signature span
    |> join::otherwise span
    |> join::input 0 span
    |> join::apply f signature span
    |> join::apply f signature span
    |> join::end_branch span

fn main %impure fn i32 i32 \count:
    let f unwrap_ok mixed::compile 8 ${JSON.stringify(source)}
    let body nested &f
    ir::free f
    let g unwrap_ok join::finish body
    let mut i 0
    while lt i ir::len &g:
        do:
            let instruction unwrap ir::get &g i
            let origin instruction.span
            match instruction.op:
                IrOp::If b: marker i 1 b.condition.index b.otherwise b.merge origin.file_id origin.start
                IrOp::Else b: marker i 2 b.when_true.index -1 b.merge origin.file_id origin.start
                IrOp::End value: marker i 3 value.index -1 -1 origin.file_id origin.start
                _: unit
            set i add i 1
    let mut row 0
    while lt row count:
        do:
            match run::evaluate &g parameter row:
                Result::Ok answer: report answer
                Result::Err failure:
                    match failure.kind:
                        IrRuntimeErrorKind::DivisionByZero: trap failure.span.file_id failure.span.start
                        _: trap -1 -1
            set row add row 1
    let bytes unwrap_ok wasm::emit &g
    ir::free g
    let mut j 0
    while lt j len &bytes:
        do:
            capture unwrap byte_at &bytes j
            set j add j 1
    free bytes
    0
`;

type Marker = [index: number, kind: number, value: number, alternate: number, merge: number, file: number, start: number];

// x を直接返す真の枝は、実引数を代入すると空になる。偽の枝は別の分岐を含む。
function application(base: number, argument: number): Marker[] {
    const nested = source.lastIndexOf("ifzero");
    return [
        [base + 2, 1, base + 1, base + 3, base + 15, 8, 0],
        [base + 3, 2, argument, -1, base + 15, 8, 0],
        [base + 8, 1, base + 7, base + 12, base + 14, 8, nested],
        [base + 12, 2, base + 11, -1, base + 14, 8, nested],
        [base + 14, 3, base + 13, -1, -1, 8, nested],
        [base + 15, 3, base + 14, -1, -1, 8, 0],
    ];
}

test("各適用で分岐先、合流点と結果の参照先を個別に変換し、生成元の位置を保持する", () => {
    assert.doesNotMatch(harness, /[()（）﹙﹚]/u);
    const compiler = compile(harness, { ...compilerSources(), ...mixedSources() });
    const markers: Marker[] = [];
    const bytes: number[] = [];
    const results: Array<number | "zero"> = [];
    const { main } = new WebAssembly.Instance(compiler, {
        test: {
            input(row: number) { return inputs[row]; },
            output(value: number) { results.push(value); },
            trap(file: number, start: number) {
                assert.deepEqual([file, start], [8, source.indexOf("div")]);
                results.push("zero");
            },
            marker(...item: Marker) { markers.push(item); },
            byte(b: number) { bytes.push(b); },
        },
    }).exports;
    assert.ok(typeof main === "function");
    assert.equal(main(inputs.length), 0);
    assert.deepEqual(markers, [
        [3, 1, 2, 21, 55, 7, 3],
        ...application(5, 4),
        [21, 2, 20, -1, 55, 7, 3],
        ...application(23, 22),
        ...application(39, 38),
        [55, 3, 54, -1, -1, 7, 3],
    ]);
    const wasm = new WebAssembly.Module(Uint8Array.from(bytes));
    assert.deepEqual(WebAssembly.Module.imports(wasm), []);
    const run = new WebAssembly.Instance(wasm).exports.main;
    assert.ok(typeof run === "function");
    assert.equal(results.length, inputs.length);
    for (const [i, x] of inputs.entries()) {
        if (x === -1) {
            assert.equal(results[i], "zero");
            assert.throws(() => run(x), WebAssembly.RuntimeError);
        } else {
            const expected = Math.imul(x, x < 0 ? 2 : 4);
            assert.equal(results[i], expected);
            assert.equal(run(x), expected);
        }
    }
});
