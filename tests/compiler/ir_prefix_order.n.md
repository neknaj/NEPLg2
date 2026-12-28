# 前置順への変換

`compiler/ir/prefix/order` の `words` は検証済みの関数を借用し、前置順の語を返す。各語は元のソース位置を保持する。出力は呼び出し元が所有し、入力の関数を解放した後も利用できる。

## 単一の式

逆ポーランド記法の乗算と加算を前置順へ変換する。各値の参照は一度だけで、各引数の評価順は定義順に一致する。この場合、独立した定義は不要である。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "../../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/ir/prefix/order" as order
#import "compiler/ir/prefix/text" as text
#import "alloc/collections/vec" as v
#import "alloc/io/bytebuf" as bytes
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let f unwrap_ok rpn::compile 7 "x 3 * 1 +"
    let stream unwrap_ok order::words &f
    ir::free f
    assert_eq 6 v::len &stream
    let out unwrap_ok text::write &stream
    v::free stream
    assert bytes::eq &out "return add mul arg 0 i32 3 i32 1"
    bytes::io_bytebuf_free out
    0
```

## 同じ値を二度参照する場合

乗算を一度だけ実行し、その結果を加算の両辺で共有する。`let 2` の位置は乗算の位置であり、二つの `ref 2` の位置は加算の位置である。ファイル番号とバイト範囲を全語について照合する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/prefix/order" as order
#import "compiler/ir/prefix/text" as text
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as bytes
#import "core/math/i32" as *
#import "core/result" as *
#import "core/option" as *
#import "core/test" as *

fn mark %fn i32 IrSpan \id:
    IrSpan add 10 id mul 3 id add mul 3 id 2

fn origin %fn i32 i32 \word:
    match word:
        0: 2
        1: 2
        2: 0
        3: 1
        4: 4
        _: 3

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::with_capacity 5
    let code unwrap_ok v::push code IrInstruction IrOp::Input 0 mark 0
    let code unwrap_ok v::push code IrInstruction IrOp::Const 3 mark 1
    let product IrBinary IrBinaryOp::Mul IrValueId 0 IrValueId 1
    let code unwrap_ok v::push code IrInstruction IrOp::Binary product mark 2
    let sum IrBinary IrBinaryOp::Add IrValueId 2 IrValueId 2
    let code unwrap_ok v::push code IrInstruction IrOp::Binary sum mark 3
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 3 mark 4
    let f unwrap_ok ir::verify code
    let stream unwrap_ok order::words &f
    ir::free f
    assert_eq 8 v::len &stream
    let mut i 0
    while lt i v::len &stream:
        do:
            let word unwrap v::get &stream i
            let expected mark origin i
            assert_eq expected.file_id word.span.file_id
            assert_eq expected.start word.span.start
            assert_eq expected.end word.span.end
            set i add i 1
    let out unwrap_ok text::write &stream
    v::free stream
    assert bytes::eq &out "let 2 mul arg 0 i32 3 return add ref 2 ref 2"
    bytes::io_bytebuf_free out
    0
```

## 未使用の値と定義順の異なる選択

結果を使わない 0 除算も選択の前に一度評価する。真の場合の値を偽の場合の値より後に定義したため、条件と偽の場合の値を `let` で先に保存する。条件は比較で得た真偽値である。復元した関数が元の除算位置で停止することを確認する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/prefix/order" as order
#import "compiler/ir/prefix/text" as text
#import "compiler/ir/prefix/assemble" as assemble
#import "compiler/ir/interpreter" as runtime
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as bytes
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let at IrSpan 4 3 7
    let code %Vec IrInstruction unwrap_ok v::with_capacity 10
    let code unwrap_ok v::push code IrInstruction IrOp::Const 7 at
    let code unwrap_ok v::push code IrInstruction IrOp::Const 0 at
    let division IrBinary IrBinaryOp::DivS IrValueId 0 IrValueId 1
    let code unwrap_ok v::push code IrInstruction IrOp::Binary division IrSpan 9 14 19
    let code unwrap_ok v::push code IrInstruction IrOp::Input 3 at
    let code unwrap_ok v::push code IrInstruction IrOp::Const 9 at
    let compare IrBinary IrBinaryOp::LtS IrValueId 3 IrValueId 4
    let code unwrap_ok v::push code IrInstruction IrOp::Binary compare at
    let code unwrap_ok v::push code IrInstruction IrOp::Const 11 at
    let code unwrap_ok v::push code IrInstruction IrOp::Const 12 at
    let choice IrChoice IrValueId 5 IrValueId 7 IrValueId 6
    let code unwrap_ok v::push code IrInstruction IrOp::Select choice at
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 8 at
    let f unwrap_ok ir::verify IrSignature 4 code
    let stream unwrap_ok order::words &f
    ir::free f
    let restored unwrap_ok assemble::lower IrSignature 4 &stream at
    let out unwrap_ok text::write &stream
    v::free stream
    let expected "let 2 div_s i32 7 i32 0 let 5 lt_s arg 3 i32 9 let 6 i32 11 return select ref 5 i32 12 ref 6"
    assert bytes::eq &out expected
    bytes::io_bytebuf_free out
    let args %Vec i32 unwrap_ok v::filled 4 0
    let failure unwrap_err runtime::evaluate &restored &args
    v::free args
    ir::free restored
    match failure.kind:
        IrRuntimeErrorKind::DivisionByZero: unit
        _: test_fail "expected division by zero"
    assert_eq 2 failure.index
    assert_eq 9 failure.span.file_id
    assert_eq 14 failure.span.start
    assert_eq 19 failure.span.end
    0
```

## 深い式

左辺に直前の結果を用いる減算を 16,384 回繰り返す。出力は返却、全ての減算、初期値、各減算の右辺の順になる。途中に `let` や `ref` が入らず、最初と最後の右辺を含む全ての即値が元の順に並ぶことを確認する。復元後に初期値 0 で実行し、負の三角数と一致することを確かめる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/prefix/order" as order
#import "compiler/ir/prefix/types" as { PrefixOp }
#import "compiler/ir/prefix/assemble" as assemble
#import "compiler/ir/interpreter" as runtime
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/result" as *
#import "core/option" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let depth 16384
    let count add mul depth 2 2
    let mut code %Vec IrInstruction unwrap_ok v::with_capacity count
    let at IrSpan 2 0 1
    set code unwrap_ok v::push code IrInstruction IrOp::Input 0 at
    let mut i 1
    while le i depth:
        do:
            let right v::len &code
            let pair IrBinary IrBinaryOp::Sub IrValueId sub right 1 IrValueId right
            set code unwrap_ok v::push code IrInstruction IrOp::Const i at
            set code unwrap_ok v::push code IrInstruction IrOp::Binary pair at
            set i add i 1
    set code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId mul depth 2 at
    let f unwrap_ok ir::verify code
    let stream unwrap_ok order::words &f
    ir::free f
    assert_eq count v::len &stream
    set i 0
    while lt i count:
        do:
            let word unwrap v::get &stream i
            match word.op:
                PrefixOp::Return: assert_eq 0 i
                PrefixOp::Binary op:
                    match op:
                        IrBinaryOp::Sub:
                            assert gt i 0
                            assert le i depth
                        _: test_fail "unexpected binary operation"
                PrefixOp::Arg id:
                    assert_eq add depth 1 i
                    assert_eq 0 id
                PrefixOp::I32 value:
                    assert gt i add depth 1
                    assert_eq sub i add depth 1 value
                _: test_fail "unexpected prefix word"
            set i add i 1
    let restored unwrap_ok assemble::lower IrSignature 1 &stream at
    v::free stream
    let actual unwrap_ok runtime::evaluate &restored 0
    ir::free restored
    let total div_s mul depth add depth 1 2
    assert_eq sub 0 total actual
    0
```

## 命令の照合

`trunk build` の後で `node --test nodesrc/test_ir_prefix_order.cts` を実行する。固定シードから作成した 321 関数について、前置語を TypeScript で独立に読み戻し、NEPL の復元器が生成した全命令の演算、引数、参照先、ソース位置も元の列と比較する。複数の除算が停止し得る入力では、元の命令順で最初に発生するエラーの種類と位置を照合する。
