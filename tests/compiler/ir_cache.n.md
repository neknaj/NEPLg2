# 共通 IR の保存と復元

`compiler/ir/binary` は検証を終えた 1 個の関数を保存する。ソース、コンパイルの設定、依存関係と保存した関数との対応は、キャッシュキーを照合する側が管理する。メモリ上では同じ `&IrFunction` を評価器や生成器へ渡す。ファイルの入出力はこのモジュールの外で行う。

## 第 1 版の形式

全ての整数はリトルエンディアンの 4 バイトである。負の定数は 2 の補数で表す。ヘッダと命令の間にも、各命令の間にも詰め物を入れない。

| 先頭位置 | バイト数 | 内容 |
| --- | --- | --- |
| 0 | 3 | 識別子 `4e 49 52` |
| 3 | 1 | 版番号 1 |
| 4 | 4 | 返却命令を含む命令数 |
| 8 | 4 | 命令列のバイト数 m |
| 12 | m | 命令列 |
| 12 + m | 4 | 先頭から 12 + m バイトに対する FNV-1a の 32 ビット値 |

各命令にはタグ 1 バイト、ファイル番号、UTF-8 の開始位置と終了位置がある。位置はバイト単位であり、終了位置を含まない。その後に定数または参照先の添字を置く。添字は命令列の先頭を 0 とする。

| タグ | 命令 | 追加する整数 | 命令のバイト数 |
| --- | --- | --- | --- |
| 0 | Input | なし | 13 |
| 1 | Const | 定数 | 17 |
| 2～8 | Add、Sub、Mul、DivS、RemS、Eq、LtS の順 | 左辺、右辺 | 21 |
| 9 | Select | 条件、真の場合、偽の場合 | 25 |
| 10 | Return | 戻り値 | 17 |

## 入力と出力を独立に解放する

同じバイト列から 2 回復元し、保存時の関数とバイト列を解放した後も両方の関数を使えることを調べる。範囲の開始位置と終了位置には UTF-8 の多バイト文字を含む例を用いる。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/binary" as cache
#import "compiler/ir/interpreter" as interpreter
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let span IrSpan 8 3 6
    let code unwrap_ok v::push code (IrInstruction (IrOp::Const 21) span)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Return (IrValueId 0)) span)
    let source unwrap_ok ir::verify code
    let bytes unwrap_ok cache::encode &source
    ir::free source
    let first unwrap_ok cache::decode &bytes
    let second unwrap_ok cache::decode &bytes
    io_bytebuf_free bytes
    let instruction unwrap ir::get &first 0
    let left unwrap_ok interpreter::evaluate &first 0
    ir::free first
    let right unwrap_ok interpreter::evaluate &second 1
    ir::free second
    let restored instruction.span
    if and (eq restored.file_id 8) (and (eq restored.start 3) (eq restored.end 6)):
        then: add left right
        else: 0
```

## 復元した関数の所有権

復元した関数には入力のバッファとは別に命令列の領域がある。次の例は成功時に命令数だけを読んで終了するため、未解放の診断を受ける。利用後は `ir::free function` を呼ぶか、関数を呼び出し元に返す必要がある。

neplg2:test[compile_fail]
diag_code: resource.owner.maybe_leak
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/binary" as cache
#import "compiler/ir/verify" as ir
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn count %impure fn &ByteBuf i32 \bytes:
    match cache::decode bytes:
        Result::Err _: -1
        Result::Ok function: ir::len &function

fn main %impure fn void i32 \void:
    let bytes io_bytebuf_empty
    let value count &bytes
    io_bytebuf_free bytes
    value
```

## 未検証の命令列を保存しない

`encode` は `&IrFunction` を受け取る。`Vec IrInstruction` を組み立てただけの段階では型や参照の妥当性を保証できない。先に `compiler/ir/verify` の `verify` を呼んで結果を処理する。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/binary" as cache
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let result cache::encode &code
    v::free code
    match result:
        Result::Err _: -1
        Result::Ok bytes:
            io_bytebuf_free bytes
            0
```

## 破損と検証エラーの区別

`node --test nodesrc/test_multilang_cache.cts` は独立に作ったバイト列を使い、全てのタグ、符号付きの端点、各バイト位置での切断、過大な件数、不正な長さ、検査値の相違を調べる。検査値を計算し直した不正な入力でも、前方参照や型の相違は `Verification` となる。元の診断に含まれる命令の添字、ソース位置、参照先の添字を照合する。バッファの確保と書き込みに失敗する場合にも、所有していた領域を解放して同じ関数を再び使えることを確認する。
