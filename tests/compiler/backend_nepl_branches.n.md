# 条件式の名前解決と共通 IR への変換

[NEPL の単一関数](./backend_nepl.n.md)を入力し、[共通 IR の分岐](./backend_branches.n.md)を生成する。`if` の条件は bool、真偽の各節と合流値は i32 である。条件式の節が複数の行に分かれるときも、字下げの範囲に入る式は一つに限る。

## 選択した節だけを実行する

引数 `x` が 0 なら 42 を返す。0 以外のときだけ整数の除算を実行する。条件と分岐の命令が元のトークンを示し、真偽の両経路が同じ合流点に到達することを確認する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/interpreter" as runtime
#import "neplg2/core/lower/ir" as nepl
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *
#import "core/str" as text

fn main %impure fn void i32 \void:
    let source "// 入力が 0 のとき、除算を避ける。\n#entry f\n#target core\n#import \"core/math/i32\" as *\nfn f %fn i32 i32 \\x:\n    if:\n        cond: eq x 0\n        then: 42\n        else: div_s 84 x\n"
    let f unwrap_ok nepl::compile 17 source
    let compare unwrap ir::get &f 2
    assert text::range_eq source compare.span.start compare.span.end "eq"
    let branch unwrap ir::get &f 3
    assert_eq 17 branch.span.file_id
    assert text::range_eq source branch.span.start branch.span.end "if"
    match branch.op:
        IrOp::If target:
            assert_eq 2 target.condition.index
            assert_eq 5 target.otherwise
            assert_eq 9 target.merge
        _: test_fail "If"
    let otherwise unwrap ir::get &f 5
    match otherwise.op:
        IrOp::Else arm:
            assert_eq 4 arm.when_true.index
            assert_eq 9 arm.merge
        _: test_fail "Else"
    let merge unwrap ir::get &f 9
    match merge.op:
        IrOp::End value: assert_eq 8 value.index
        _: test_fail "End"
    assert_eq -42 unwrap_ok runtime::evaluate &f -2
    let result runtime::evaluate &f 0
    ir::free f
    unwrap_ok result
```

## 条件と各節の検査

比較を import していないときは識別子の位置を返す。未選択の節にも名前解決を行う。条件式の節名を入れ替えた例や、`add` の不足引数を次の節から補わなければ成立しない例も拒否する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/verify" as ir
#import "neplg2/core/lower/ir" as nepl
#import "neplg2/core/lower/ir" as { NeplLowerErrorKind }
#import "core/result" as *
#import "core/test" as *
#import "core/str" as text

fn rejects %impure fn str impure fn str impure fn bool unit \source\expected\unknown:
    match nepl::compile 17 source:
        Result::Ok f:
            ir::free f
            test_fail "unexpected success"
        Result::Err e:
            assert_eq 17 e.span.file_id
            assert text::range_eq source e.span.start e.span.end expected
            match e.kind:
                NeplLowerErrorKind::UnresolvedName: assert unknown
                NeplLowerErrorKind::UnsupportedExpression: assert_eq false unknown
                _: test_fail "unexpected diagnostic"

fn main %impure fn void i32 \void:
    rejects "#entry f\n#target core\nfn f %fn i32 i32 \\x: if eq x 0 42 1\n" "eq" true
    rejects "#entry f\n#target core\nfn f %fn i32 i32 \\x: if true then 42 else missing x\n" "missing" true
    rejects "#entry f\n#target core\nfn f %fn i32 i32 \\x: if true else x then 0\n" "else" false
    rejects "#entry f\n#target core\n#import \"core/math\" as *\nfn f %fn i32 i32 \\x:\n    if true:\n        then: add x\n        1 2\n" "1" false
    0
```
