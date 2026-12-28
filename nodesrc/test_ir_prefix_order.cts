#!/usr/bin/env node
// 検証済みの命令列から前置順の語を作り、NEPL の復元器と独立した読取り手順で照合する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile }: import("./wasm_fixture.cts").WasmFixture = require("./wasm_fixture.cts");
const { compilerSources }: import("./compiler_sources.cts").CompilerSources = require("./compiler_sources.cts");

// テスト用の入出力に限って番号を使う。各命令には互いに異なるファイルとバイト範囲を割り当てる。
const arg = 0, i32 = 1, div = 5, eq = 7, lt = 8, select = 9, ret = 10, bind = 11, use = 12;
type Instruction = [op: number, a: number, b?: number, c?: number];
type Word = [op: number, value: number, file: number, start: number, end: number];
const source = String.raw`#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/prefix/order" as order
#import "compiler/ir/prefix/assemble" as assemble
#import "compiler/ir/prefix/types" as { PrefixOp }
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/interpreter" as runtime
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/result" as *
#import "core/option" as *

#extern "host" "outcome" fn outcome %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "host" "input" fn input %impure fn i32 impure fn i32 i32
#extern "host" "replay" fn replay %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit
#extern "host" "output" fn output %impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit

fn decode %fn i32 IrBinaryOp \n:
    match n:
        2: IrBinaryOp::Add
        3: IrBinaryOp::Sub
        4: IrBinaryOp::Mul
        5: IrBinaryOp::DivS
        6: IrBinaryOp::RemS
        7: IrBinaryOp::Eq
        _: IrBinaryOp::LtS

fn tag %fn IrBinaryOp i32 \op:
    match op:
        IrBinaryOp::Add: 2
        IrBinaryOp::Sub: 3
        IrBinaryOp::Mul: 4
        IrBinaryOp::DivS: 5
        IrBinaryOp::RemS: 6
        IrBinaryOp::Eq: 7
        IrBinaryOp::LtS: 8

fn evaluate %impure fn &IrFunction unit \f:
    let args %Vec i32 unwrap_ok v::filled 4 0
    v::replace &args 0 -2147483648
    v::replace &args 1 -1
    v::replace &args 3 17
    let result runtime::evaluate f &args
    v::free args
    match result:
        Result::Ok value: outcome 0 value 0 0 0
        Result::Err error:
            let reason match error.kind:
                IrRuntimeErrorKind::DivisionByZero: 1
                IrRuntimeErrorKind::Overflow: 2
                _: -1
            outcome reason error.index error.span.file_id error.span.start error.span.end

fn inspect %impure fn &IrFunction unit \f:
    let mut i 0
    while lt i ir::len f:
        do:
            let row unwrap ir::get f i
            let span row.span
            match row.op:
                IrOp::Input n: replay 0 n 0 0 span.file_id span.start span.end
                IrOp::Const n: replay 1 n 0 0 span.file_id span.start span.end
                IrOp::Binary op: replay tag op.kind op.left.index op.right.index 0 span.file_id span.start span.end
                IrOp::Select op: replay 9 op.condition.index op.when_true.index op.when_false.index span.file_id span.start span.end
                IrOp::Return id: replay 10 id.index 0 0 span.file_id span.start span.end
                _:
                    #intrinsic "unreachable"
            set i add i 1

fn main %impure fn i32 i32 \count:
    let mut code %Vec IrInstruction unwrap_ok v::with_capacity count
    let mut i 0
    while lt i count:
        do:
            let kind input i 0
            let a input i 1
            let b input i 2
            let c input i 3
            let op match kind:
                0: IrOp::Input a
                1: IrOp::Const a
                9: IrOp::Select IrChoice IrValueId a IrValueId b IrValueId c
                10: IrOp::Return IrValueId a
                _: IrOp::Binary IrBinary decode kind IrValueId a IrValueId b
            let pos IrSpan add 7 i mul 3 i add mul 3 i 2
            set code unwrap_ok v::push code IrInstruction op pos
            set i add i 1
    let f unwrap_ok ir::verify IrSignature 4 code
    let result order::words &f
    evaluate &f
    ir::free f
    match result:
        Result::Err _: -1
        Result::Ok stream:
            set i 0
            while lt i v::len &stream:
                do:
                    let word unwrap v::get &stream i
                    let span word.span
                    match word.op:
                        PrefixOp::Bind id: output 11 id span.file_id span.start span.end
                        PrefixOp::Use id: output 12 id span.file_id span.start span.end
                        PrefixOp::Arg n: output 0 n span.file_id span.start span.end
                        PrefixOp::I32 n: output 1 n span.file_id span.start span.end
                        PrefixOp::Bool flag: output if flag 30 29 0 span.file_id span.start span.end
                        PrefixOp::Binary op: output tag op 0 span.file_id span.start span.end
                        PrefixOp::Select: output 9 0 span.file_id span.start span.end
                        PrefixOp::Return: output 10 0 span.file_id span.start span.end
                        PrefixOp::If: output 25 0 span.file_id span.start span.end
                        PrefixOp::Yield: output 26 0 span.file_id span.start span.end
                    set i add i 1
            let decoded assemble::lower IrSignature 4 &stream IrSpan 0 0 0
            v::free stream
            match decoded:
                Result::Err _: -2
                Result::Ok restored:
                    inspect &restored
                    evaluate &restored
                    ir::free restored
                    0`;
assert.doesNotMatch(source, /[()（）﹙﹚]/u, "生成した NEPL のソースに丸括弧が含まれている。");

function span(index: number) {
    return [7 + index, 3 * index, 3 * index + 2];
}

// 小規模な式を定義から順に読む。引数を読み終えてから命令番号を割り当てる。
// 定義のない ref、再定義、末尾の余分な語はすべて検出する。
function restore(words: Word[]) {
    const code: Instruction[] = [];
    const bound = new Set<number>();
    let cursor = 0;
    function expression(parent?: Word): number {
        const word = words[cursor++];
        const [op, value] = word;
        if (op === use) {
            assert.ok(parent && bound.has(value));
            assert.deepEqual(word.slice(2), parent.slice(2));
            return value;
        }
        assert.ok(op >= arg && op <= select);
        let instruction: Instruction;
        if (op === arg || op === i32) instruction = [op, value];
        else if (op === select) instruction = [op, expression(word), expression(word), expression(word)];
        else instruction = [op, expression(word), expression(word)];
        assert.deepEqual(word.slice(2), span(code.length));
        return code.push(instruction) - 1;
    }
    while (words[cursor][0] === bind) {
        const definition = words[cursor++];
        const id = expression();
        assert.equal(definition[1], id);
        assert.deepEqual(definition.slice(2), span(id));
        assert.ok(!bound.has(id));
        bound.add(id);
    }
    const last = words[cursor++];
    assert.equal(last[0], ret);
    const value = expression(last);
    assert.deepEqual(last.slice(2), span(code.length));
    code.push([ret, value]);
    assert.equal(cursor, words.length);
    return code;
}

let moduleUnderTest: WebAssembly.Module | undefined;
function check(code: Instruction[]) {
    moduleUnderTest ??= compile(source, compilerSources());
    const words: Word[] = [];
    const replayed: number[][] = [];
    const outcomes: number[][] = [];
    const { main } = new WebAssembly.Instance(moduleUnderTest, {
        host: {
            input(index: number, field: number) { return code[index][field] ?? 0; },
            output(...word: Word) {
                assert.ok(words.length < 5 * code.length);
                words.push(word);
            },
            replay(...row: number[]) {
                assert.ok(replayed.length < code.length);
                replayed.push(row);
            },
            outcome(...result: number[]) {
                assert.ok(outcomes.length < 2);
                outcomes.push(result);
            },
        },
    }).exports;
    assert.ok(typeof main === "function");
    const status = main(code.length);
    assert.equal(status, 0, status === -1 ? "前置順への変換に失敗した" : "命令列の復元に失敗した");
    assert.deepEqual(restore(words), code);
    assert.deepEqual(replayed, code.map(([op, a, b, c], i) => [op, a, b ?? 0, c ?? 0, ...span(i)]));
    assert.equal(outcomes.length, 2);
    assert.ok([0, 1, 2].includes(outcomes[0][0]));
    assert.deepEqual(outcomes[1], outcomes[0]);
    return { count: words.length, outcome: outcomes[0] };
}

// 固定シードで再現可能な検証済み IR を構成する。直前の値と古い値を混ぜ、
// 未使用の式、同じ引数の繰り返し、真偽値を保持する定義も含める。
function cases() {
    let seed = 20261227;
    function random(n: number) {
        seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
        return (seed >>> 3) % n;
    }
    function pick(ids: number[]) {
        return random(3) === 0 ? ids[ids.length - 1] : ids[random(ids.length)];
    }
    function build(count: number): Instruction[] {
        const code: Instruction[] = [];
        const integers: number[] = [];
        const booleans: number[] = [];
        for (let i = 0; i < count; ++i) {
            let op = random(integers.length ? 10 : 2);
            if (op === select && !booleans.length) op = eq;
            if (op === arg) code.push([arg, random(4)]);
            else if (op === i32) code.push([i32, [-2147483648, -1, 0, 1, 2147483647, random(1000)][random(6)]]);
            else if (op === select) code.push([select, pick(booleans), pick(integers), pick(integers)]);
            else code.push([op, pick(integers), pick(integers)]);
            (op === eq || op === lt ? booleans : integers).push(i);
        }
        code.push([ret, pick(integers)]);
        return code;
    }
    return [build(64), ...Array.from({ length: 320 }, (_, i) => build(i % 83 + 1))];
}

test("前置順へ変換した 321 関数の命令、共有、ソース位置、評価結果を復元する", t => {
    const inputs = cases();
    let instructions = 0;
    let words = 0;
    for (const [index, code] of inputs.entries()) {
        try {
            instructions += code.length;
            words += check(code).count;
        } catch (error) {
            t.diagnostic(`関数番号 ${index} の入力 ${JSON.stringify(code)}`);
            throw error;
        }
    }
    t.diagnostic(`${inputs.length} 関数、${instructions} 命令、${words} 語`);
});

test("結果が未使用の除算も元の順序で実行し、最初に停止した命令の位置を保つ", () => {
    const inputs: Instruction[] = [[i32, 7], [i32, 0], [i32, -2147483648], [i32, -1]];
    const zero: Instruction = [div, 0, 1];
    const overflow: Instruction = [div, 2, 3];
    assert.deepEqual(check([...inputs, zero, overflow, [ret, 0]]).outcome, [1, 4, ...span(4)]);
    assert.deepEqual(check([...inputs, overflow, zero, [ret, 0]]).outcome, [2, 4, ...span(4)]);
    assert.deepEqual(check([...inputs, [div, 0, 3], zero, [ret, 0]]).outcome, [1, 5, ...span(5)]);
});
