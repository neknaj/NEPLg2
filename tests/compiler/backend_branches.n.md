# 共通 IR の条件分岐

[共通 IR](../../stdlib/compiler/ir/model.nepl) の `If` は条件を調べ、一方の式だけを実行する。比較結果は `bool`、両側の結果は `i32` である。`Select` は既に計算した二値から一つを選ぶ。その場合、選ばれない値の計算でもゼロ除算があれば停止する。

## 選ばれなかった側のゼロ除算を避ける

入力 x が 0 なら 42、それ以外なら 84 を x で割った商を返す関数を組み立てる。各命令の添字は 0 から始まる。

| 添字 | 命令 | 動作 |
| --- | --- | --- |
| 0〜2 | `Input`、`Const`、`Binary Eq` | x と 0 を比較する |
| 3 | `IrOp::If IrBranch IrValueId 2 5 8` | 真なら 4、偽なら 6 へ進む |
| 4〜5 | `Const`、`Else` | 42 を添字 8 の結果にして、9 へ進む |
| 6〜8 | `Const`、`Binary DivS`、`End` | 商を添字 8 の結果にする |
| 9 | `Return` | 合流した値を返す |

分岐を含む関数の保存形式は NIR 第 3 版である。16 バイトのヘッダと 4 バイトの検査値の間に 186 バイトの命令列を置く。各命令に元のソース位置を記録する。次の例では検証後に関数を保存し、元の関数と入力のバイト列を解放してから、復元した関数を二つの入力で実行する。[フレーム](./frame.n.md) の最大参照距離は 7 である。添字 7 の除算が添字 0 の入力を参照するためである。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "compiler/ir/model" as *
#import "compiler/ir/binary" as cache
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/ir/interpreter" as runtime
#import "compiler/backend/wasm" as wasm
#import "compiler/backend/common/frame" as frame
#import "core/result" as *
#import "core/math/i32" as *
#import "core/test" as *

fn push %impure fn Vec IrInstruction impure fn IrOp Vec IrInstruction \code\op:
    let i v::len &code
    unwrap_ok v::push code IrInstruction op IrSpan 7 i add i 1

fn sample %impure fn void IrFunction \void:
    let code %Vec IrInstruction unwrap_ok v::with_capacity 10
    let code:
        code
        |> push IrOp::Input 0
        |> push IrOp::Const 0
        |> push IrOp::Binary IrBinary IrBinaryOp::Eq IrValueId 0 IrValueId 1
        |> push IrOp::If IrBranch IrValueId 2 5 8
        |> push IrOp::Const 42
        |> push IrOp::Else IrElse IrValueId 4 8
        |> push IrOp::Const 84
        |> push IrOp::Binary IrBinary IrBinaryOp::DivS IrValueId 6 IrValueId 0
        |> push IrOp::End IrValueId 7
        |> push IrOp::Return IrValueId 8
    unwrap_ok ir::verify code

fn main %impure fn void i32 \void:
    let original sample
    let data unwrap_ok cache::encode &original
    ir::free original
    assert_eq 206 len &data
    let f unwrap_ok cache::decode &data
    free data
    let layout unwrap_ok frame::plan &f 16
    assert_eq 7 layout.distance
    assert_eq 32 layout.bytes
    assert layout.has_branches
    assert_eq -42 unwrap_ok runtime::evaluate &f -2
    let bytes unwrap_ok wasm::emit &f
    free bytes
    let answer unwrap_ok runtime::evaluate &f 0
    ir::free f
    answer
```

## 分岐内の値を直接参照できない位置

真の側で作った値を偽の側から参照すると、実行時にその値が定義されていない。合流点を通った後も、真の側だけで定義した値を直接使うことはできない。検証器は `OutOfScope` に定義の添字と参照できる最後の添字を含める。値が合流した `End` の添字なら両経路から参照できる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *

fn push %impure fn Vec IrInstruction impure fn IrOp Vec IrInstruction \code\op:
    let i v::len &code
    unwrap_ok v::push code IrInstruction op IrSpan 11 i add i 1

fn reject %impure fn i32 impure fn i32 impure fn i32 unit \when_false\result\at:
    let code %Vec IrInstruction unwrap_ok v::with_capacity 7
    let code:
        code
        |> push IrOp::Input 0
        |> push IrOp::Binary IrBinary IrBinaryOp::Eq IrValueId 0 IrValueId 0
        |> push IrOp::If IrBranch IrValueId 1 4 5
        |> push IrOp::Const 42
        |> push IrOp::Else IrElse IrValueId 3 5
        |> push IrOp::End IrValueId when_false
        |> push IrOp::Return IrValueId result
    match ir::verify code:
        Result::Ok f:
            ir::free f
            test_fail "scope"
        Result::Err error:
            assert_eq at error.index
            assert_eq at error.span.start
            assert_eq 11 error.span.file_id
            match error.kind:
                IrErrorKind::OutOfScope scope:
                    assert_eq 3 scope.value.index
                    assert_eq 4 scope.last
                _: test_fail "scope"

fn main %impure fn void i32 \void:
    reject 3 5 5
    reject 0 3 6
    0
```

[検証器](../../stdlib/compiler/ir/verify.nepl) は命令数を n として O(n) 時間で検査する。分岐を含むときだけ、値が参照可能な最後の位置を n 個の i32 に保存する。`End` に記録する位置はその外側の終端である。この情報で入れ子を一段戻せるため、深さに応じた再帰や追加のスタックを使わない。

## 自動検査

`node --test nodesrc/test_multilang_cache.cts nodesrc/test_multilang_wasm.cts` を実行する。保存形式の検査では正しい検査値を付けた不正な分岐、区間の交差、到達しない側の型や参照、確保失敗時の解放を調べる。Wasm の検査では `WebAssembly.validate` を通した後、入力値に応じた正常終了と停止を参照実行器と照合する。
