# 逆ポーランド記法から共通の中間表現への変換

## 命令の評価順と入力位置

`x 0 < 0 x - x select` は、負数なら `0 - x`、それ以外なら `x` を選択する。
比較の結果と二つの候補をそれぞれの定義位置から参照する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "core/result" as *
#import "core/option" as *
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "../../examples/compiler/rpn/frontend" as rpn
fn main %impure fn void i32 \void:
    let function unwrap_ok rpn::compile 19 "x 0 < 0 x - x select"
    assert_eq 9 ir::len &function
    let choice unwrap ir::get &function 7
    let span choice.span
    assert_eq 19 span.file_id
    assert_eq 14 span.start
    assert_eq 20 span.end
    match choice.op:
        IrOp::Select select:
            assert_eq 2 select.condition.index
            assert_eq 5 select.when_true.index
            assert_eq 6 select.when_false.index
        _: test_fail "select"
    let last unwrap ir::get &function 8
    match last.op:
        IrOp::Return id: assert_eq 7 id.index
        _: test_fail "return"
    ir::free function
    0
```

## 字句エラーと整数の境界

未知の語は全体を、不正な桁は UTF-8 の文字境界までを指す。符号を含む整数が範囲外なら整数全体を指す。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "core/result" as *
#import "core/str/integer/parse" as *
#import "../../examples/compiler/rpn/frontend" as *
fn failure %impure fn str impure fn i32 impure fn i32 RpnErrorKind \source\start\end:
    let error unwrap_err compile 7 source
    let span error.span
    assert_eq 7 span.file_id
    assert_eq start span.start
    assert_eq end span.end
    error.kind
fn main %impure fn void i32 \void:
    match failure "x 雪山 +" 2 8:
        RpnErrorKind::UnknownToken: unit
        _: test_fail "unknown token"
    match failure "x -12雪3 +" 5 8:
        RpnErrorKind::InvalidInteger cause:
            match cause:
                IntegerParseError::InvalidDigit digit:
                    assert_eq 10 digit.radix
                    assert_eq 5 digit.start
                    assert_eq 8 digit.end
                _: test_fail "invalid digit"
        _: test_fail "integer"
    match failure "+2147483648" 0 11:
        RpnErrorKind::InvalidInteger cause:
            match cause:
                IntegerParseError::PositiveOverflow: unit
                _: test_fail "positive overflow"
        _: test_fail "integer"
    match failure "-2147483649" 0 11:
        RpnErrorKind::InvalidInteger cause:
            match cause:
                IntegerParseError::NegativeOverflow: unit
                _: test_fail "negative overflow"
        _: test_fail "integer"
    0
```

## スタックの要素数

式全体が空の場合、値が複数残る場合、二項演算と select のオペランドが不足する場合を区別する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "core/result" as *
#import "../../examples/compiler/rpn/frontend" as *
fn missing %impure fn str impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit \source\start\end\required\available:
    let error unwrap_err compile 3 source
    let span error.span
    assert_eq start span.start
    assert_eq end span.end
    match error.kind:
        RpnErrorKind::MissingOperands arity:
            assert_eq required arity.required
            assert_eq available arity.available
        _: test_fail "operand count"
fn main %impure fn void i32 \void:
    missing "+" 0 1 2 0
    missing "x -" 2 3 2 1
    missing "x ==" 2 4 2 1
    missing "x 1 select" 4 10 3 2
    let empty unwrap_err compile 3 " \t\r\n"
    let empty_span empty.span
    assert_eq 4 empty_span.start
    assert_eq 4 empty_span.end
    match empty.kind:
        RpnErrorKind::EmptyExpression: unit
        _: test_fail "empty input"
    let extra unwrap_err compile 3 "x 2 3 + "
    let extra_span extra.span
    assert_eq 6 extra_span.start
    assert_eq 7 extra_span.end
    match extra.kind:
        RpnErrorKind::ExtraValues count: assert_eq 2 count
        _: test_fail "extra values"
    0
```

## 演算子の位置と不適合な値の定義位置

共通の検証器が返す命令の添字と原因を入力の位置とともに保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *
#import "core/result" as *
#import "compiler/ir/model" as *
#import "../../examples/compiler/rpn/frontend" as *
fn invalid %impure fn str impure fn i32 impure fn i32 impure fn i32 IrErrorKind \source\start\end\index:
    let error unwrap_err compile 5 source
    let span error.span
    assert_eq 5 span.file_id
    assert_eq start span.start
    assert_eq end span.end
    match error.kind:
        RpnErrorKind::InvalidIr cause:
            assert_eq index cause.index
            cause.kind
        _:
            test_fail "IR check"
            IrErrorKind::MissingReturn
fn main %impure fn void i32 \void:
    match invalid "x 1 2 select" 6 12 3:
        IrErrorKind::ExpectedBool id: assert_eq 0 id.index
        _: test_fail "condition type"
    match invalid "x 0 < 1 +" 8 9 4:
        IrErrorKind::ExpectedI32 id: assert_eq 2 id.index
        _: test_fail "arithmetic operand"
    match invalid "x 0 ==" 4 6 3:
        IrErrorKind::ExpectedI32 id: assert_eq 2 id.index
        _: test_fail "return type"
    0
```

## 符号付き演算と選択

減算、除算、剰余はスタックの上から二つ目の値を左辺とする。`select` の条件と候補はすべて先に評価する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/test" as *
#import "../../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/interpreter" as *
#import "compiler/ir/verify" as ir
fn run %impure fn str impure fn i32 i32 \source\x:
    let function unwrap_ok rpn::compile 8 source
    let result evaluate &function x
    ir::free function
    unwrap_ok result
fn main %impure fn void i32 \void:
    assert_eq -13 run "\t x -3 *\r\n +2 +  " 5
    assert_eq -2 run "x 4 / 3 %" -23
    assert_eq -2147483648 run "+2147483647 1 +" 0
    assert_eq 0 run "-2147483648 -1 %" 0
    assert_eq 17 run "x 0 == 17 23 select" 0
    assert_eq 23 run "x 0 == 17 23 select" 1
    let absolute unwrap_ok rpn::compile 8 "x 0 < 0 x - x select"
    assert_eq 37 unwrap_ok evaluate &absolute -37
    assert_eq 0 unwrap_ok evaluate &absolute 0
    assert_eq 19 unwrap_ok evaluate &absolute 19
    ir::free absolute
    0
```

## 実行時に検出する算術エラー

`select` が選択しない値にも演算を適用する。除算の失敗は演算子の位置に対応する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/test" as *
#import "../../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/interpreter" as *
#import "compiler/ir/verify" as ir
fn error_at %impure fn str impure fn i32 impure fn i32 impure fn i32 IrRuntimeErrorKind \source\x\start\end:
    let function unwrap_ok rpn::compile 9 source
    let result evaluate &function x
    ir::free function
    let error unwrap_err result
    let span error.span
    assert_eq 9 span.file_id
    assert_eq start span.start
    assert_eq end span.end
    error.kind
fn main %impure fn void i32 \void:
    match error_at "x 0 == 1 1 0 / select" 0 13 14:
        IrRuntimeErrorKind::DivisionByZero: unit
        _: test_fail "division"
    match error_at "x 0 %" 5 4 5:
        IrRuntimeErrorKind::DivisionByZero: unit
        _: test_fail "remainder"
    match error_at "x -1 /" -2147483648 5 6:
        IrRuntimeErrorKind::Overflow: unit
        _: test_fail "division overflow"
    0
```
