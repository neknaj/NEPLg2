#!/usr/bin/env node
// 実際の生成物に対して書き込みの範囲を記録し、失敗時の後続評価を検出する。
const assert: typeof import("node:assert/strict") = require("node:assert/strict");
const { test }: typeof import("node:test") = require("node:test");
const { compile, run }: import("./wasm_fixture.cts").WasmFixture =
    require("./wasm_fixture.cts");

const accept = ({ bytes }: { bytes: Buffer }) => ({ count: bytes.length });

test("Option の加算、乗算、ゼロ除数の検査で失敗すると除算を行わない", () => {
    const module = compile(String.raw`#entry main
#target core
#no_prelude
#import "core/option" as *
#import "core/math/i32/compare" as { eq }
#import "core/math/i32/arith" as { div_s }
#import "core/math/checked" as { add, mul }

fn twice %fn i32 Option i32 \x:
    mul x 2

fn nonzero %fn i32 Option i32 \x:
    if eq x 0 none some x

fn quotient %fn i32 i32 \denominator:
    div_s 84 denominator

fn main %fn i32 fn i32 i32 \input\fallback:
    add input 1
    |> and_then @twice
    |> and_then @nonzero
    |> map @quotient
    |> unwrap_or fallback
`);
    assert.deepEqual(WebAssembly.Module.imports(module), []);
    const main = new WebAssembly.Instance(module).exports.main as (x: number, fallback: number) => number;
    for (const [x, expected] of [[0, 42], [1, 21], [-2, -42], [1073741822, 0], [-1073741825, 0]]) {
        assert.equal(main(x, 99), expected, String(x));
    }
    for (const x of [-1, 2147483647, 1073741823, -1073741826]) {
        for (const fallback of [99, -99]) assert.equal(main(x, fallback), fallback, String(x));
    }
});

test("Option の impure 関数は Some のときにだけ 1 回書き込む", () => {
    const module = compile(String.raw`#entry main
#target std
#no_prelude
#import "core/option" as *
#import "core/result" as { Result }
#import "std/io/write" as { write_all }
fn log %impure fn i32 Option i32 \x:
    match write_all 1 "ok":
        Result::Ok _: some x
        Result::Err _: none
fn main %impure fn void i32 \void:
    let empty %Option i32 none
    match empty |> and_then @log:
        Option::Some _: -1
        Option::None: some 42 |> and_then @log |> unwrap_or -2
`);
    const success = run(module, accept);
    assert.equal(success.result, 42);
    assert.equal(success.output, "ok");
    assert.equal(success.requests.length, 1);
    const failure = run(module, () => ({ errno: 5 }));
    assert.equal(failure.result, -2);
    assert.equal(failure.requests.length, 1);
});

const files = { "/virtual/pipeline.nepl": String.raw`//: # 整数の解析、算術演算と標準出力
#indent 4
#import "core/math/i32/compare" as { eq }
#import "core/math/i32/arith" as { add }
#import "core/math/checked" as { mul }
#import "core/option" as { Option }
#import "core/result" as *
#import "core/str/integer/parse" as *
#import "std/io/write" as { WriteError, write_all, write_decimal }

//: 解析と書き込みの失敗は、入力位置やホストのエラー番号を含む元の値を保持する。
pub enum Failure:
    Parse %IntegerParseError
    Overflow
    Zero
    Write %WriteError

fn parse_failure %fn IntegerParseError Failure \cause:
    Failure::Parse cause

fn twice %fn i32 Result i32 Failure \x:
    match mul x 2:
        Option::Some value: ok value
        Option::None: err Failure::Overflow

fn nonzero %fn i32 Result i32 Failure \x:
    if eq x 0:
        then: err Failure::Zero
        else: ok x

fn label %impure fn i32 Result i32 Failure \x:
    match write_all 1 "answer=":
        Result::Ok _: ok x
        Result::Err cause: err Failure::Write cause

fn emit %impure fn i32 Result i32 Failure \x:
    match write_decimal 1 x true:
        Result::Ok _: ok x
        Result::Err cause: err Failure::Write cause

//: 除数が有効で、見出しを出力できた場合だけ計算に進む。
pub fn evaluate %impure fn str impure fn fn i32 i32 Result i32 Failure \text\calculate:
    let number %Result i32 IntegerParseError parse text
    number
    |> map_err @parse_failure
    |> and_then @twice
    |> and_then @nonzero
    |> and_then @label
    |> map @calculate
    |> and_then @emit

//: 呼び出し元で失敗理由を終了コードに変換する。
pub fn status %fn Result i32 Failure i32 \result:
    match result:
        Result::Ok _: 0
        Result::Err failure:
            match failure:
                Failure::Parse cause:
                    match cause:
                        IntegerParseError::PositiveOverflow: 11
                        IntegerParseError::NegativeOverflow: 12
                        _: 10
                Failure::Overflow: 20
                Failure::Zero: 21
                Failure::Write cause:
                    match cause:
                        WriteError::Host code: add 100 code
                        _: 30
` };

test("成功時は見出しと計算結果を順に 1 回ずつ出力し、後段の書き込み失敗も保持する", () => {
    const module = compile(String.raw`#entry main
#target std
#no_prelude
#import "core/math/i32/arith" as *
#import "./pipeline" as *

fn quotient %fn i32 i32 \denominator:
    div_s 84 denominator

fn main %impure fn void i32 \void:
    evaluate "1" @quotient |> status
`, files);
    const success = run(module, accept);
    assert.equal(success.result, 0);
    assert.equal(success.output, "answer=42\n");
    assert.deepEqual(success.requests.map(r => [r.fd, r.bytes.toString()]), [[1, "answer="], [1, "42\n"]]);
    const failure = run(module, (request, i) => i === 0 ? accept(request) : { errno: 8 });
    assert.equal(failure.result, 108);
    assert.equal(failure.output, "answer=");
    assert.equal(failure.requests.length, 2);
});

// 呼び出されれば必ず 0 で除算する。同じ関数を失敗経路と正常経路の両方へ渡す。
const probe = String.raw`#entry main
#target std
#no_prelude
#import "core/math/i32/arith" as *
#import "core/test" as { assert_eq, test_fail }
#import "core/result" as { unwrap_err }
#import "core/str/integer/parse" as { IntegerParseError, IntegerDigit }
#import "./pipeline" as *
fn trap %fn i32 i32 \x:
    div_s 84 sub x x
fn main %impure fn void i32 \void:
`;

test("解析、桁あふれ、乗算、ゼロ除数の最初の失敗を保持し、出力も除算も行わない", () => {
    const module = compile(probe + `    match unwrap_err evaluate "12雪" @trap:
        Failure::Parse cause:
            match cause:
                IntegerParseError::InvalidDigit digit:
                    assert_eq 10 digit.radix
                    assert_eq 2 digit.start
                    assert_eq 5 digit.end
                _: test_fail "不正な桁の情報が失われた"
        _: test_fail "解析の失敗理由が失われた"
    assert_eq 11 status evaluate "2147483648" @trap
    assert_eq 12 status evaluate "-2147483649" @trap
    assert_eq 20 status evaluate "2147483647" @trap
    assert_eq 20 status evaluate "-2147483648" @trap
    assert_eq 21 status evaluate "0" @trap
    0
`, files);
    const result = run(module, () => assert.fail("unexpected write"));
    assert.equal(result.result, 0);
    assert.deepEqual(result.requests, []);
});

test("見出しの出力が途中で失敗しても計算を開始せず、受理済みの部分だけが残る", () => {
    const module = compile(probe + '    status evaluate "1" @trap\n', files);
    const rejected = run(module, () => ({ errno: 5 }));
    assert.equal(rejected.result, 105);
    assert.equal(rejected.output, "");
    assert.equal(rejected.requests.length, 1);
    const partial = run(module, (_, i) => i === 0 ? { count: 2 } : { errno: 9 });
    assert.equal(partial.result, 109);
    assert.equal(partial.output, "an");
    assert.deepEqual(partial.requests.map(r => r.bytes.toString()), ["answer=", "swer="]);
    assert.throws(() => run(module, accept), WebAssembly.RuntimeError);
});

test("Option と Result の無名関数の effect と失敗時の書き込み回数", () => {
    const module = compile(String.raw`#entry main
#target std
#no_prelude
#import "core/option" as *
#import "core/result" as *
#import "core/math/i32/arith" as { mul }
#import "std/io/write" as { write_all }

fn twice %fn Option i32 Option i32 \input:
    input |> and_then \x:
        some mul x 2

fn log_option %impure fn Option i32 Option i32 \input:
    twice input |> and_then \x:
        match write_all 1 "O":
            Result::Ok _: some x
            Result::Err _: none

fn log_result %impure fn Result i32 i32 Result i32 i32 \input:
    and_then input \x:
        match write_all 1 "R":
            Result::Ok _: ok x
            Result::Err _: err 7

fn main %impure fn void i32 \void:
    match log_option none:
        Option::Some _: -1
        Option::None:
            match log_result err 19:
                Result::Ok _: -2
                Result::Err saved:
                    match log_option some 21:
                        Option::None: saved
                        Option::Some value:
                            match log_result ok value:
                                Result::Ok answer: answer
                                Result::Err reason: reason
`);
    const success = run(module, accept);
    assert.equal(success.result, 42);
    assert.equal(success.output, "OR");
    assert.equal(success.requests.length, 2);
    const first = run(module, () => ({ errno: 5 }));
    assert.equal(first.result, 19);
    assert.equal(first.output, "");
    assert.equal(first.requests.length, 1);
    const second = run(module, (request, index) => index === 0 ? accept(request) : { errno: 5 });
    assert.equal(second.result, 7);
    assert.equal(second.output, "O");
    assert.equal(second.requests.length, 2);
});

test("純粋な文脈からの impure な and_then の呼び出しの拒否", () => {
    assert.throws(() => compile(String.raw`#entry main
#target core
#no_prelude
#import "core/option" as *
fn observe %impure fn i32 Option i32 \x: some x
fn main %fn void i32 \void:
    let input %Option i32 none
    let output %Option i32 input |> and_then \x:
        observe x
    unwrap_or output 42
`), /error\[effect\.pure\.calls_impure\]/);
});
