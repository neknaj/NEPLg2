# IA-32 と AMD64 の機械語を生成する

`compiler/backend/x86` の `emit` は検証済みの共通 IR と実行先の呼び出し規約を受け取り、i32 の引数を一つ取り i32 を返す関数の命令列を `ByteBuf` として返す。生成器は外部関数、アセンブラ、ファイル、IR のシリアライズを使わない。コードの配置、実行権限、例外の処理は実行環境が担当する。

## 呼び出し規約

対象に合わせて `X86Target` の値を選ぶ。どの規約でも戻り値は EAX の 32 ビットにある。呼び出す直前のスタックポインターを 16 バイト境界にそろえる。関数の入口ではスタックの先頭に戻り先があり、`RET` がこの値を取り出す。引数用の領域は呼び出し元が片付ける。

| 対象 | i32 の引数 | 入口での整列 | 保存するレジスタ |
| --- | --- | --- | --- |
| [I386SysV](https://raw.githubusercontent.com/wiki/hjl-tools/x86-psabi/intel386-psABI-draft.pdf#page=13) | ESP + 4 の 4 バイト | ESP + 4 | EBX、EBP、EDI、ESI |
| [AMD64SysV](https://www.ucw.cz/~hubicka/papers/abi/node10.html) | EDI | RSP + 8 | RBX、RBP、R12～R15 |
| [WindowsX64](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention?view=msvc-170) | ECX | RSP + 8 | RBX、RBP、RDI、RSI、R12～R15、XMM6～XMM15 |

### スタック領域と上限

`stack_size` は関数の入口から追加でスタックポインターを下げるバイト数を返す。戻り先の幅は i386 で 4 バイト、AMD64 で 8 バイトである。呼び出し元が用意する領域と、割り込みや例外を処理する領域は別に必要となる。

System V では引数か定数を直接返す 2 命令の関数は作業領域を使わない。それ以外は各値を定義した命令から最後の参照までの距離の最大値を `compiler/backend/common/frame` で求め、4 を掛けて 16 の倍数に切り上げる。大きなフレームでは SP を 4096 バイトずつ下げ、途中の各区間の先頭へ書き込む。実行前に使用可能なスタックに収まることを確認する必要がある。

Windows x64 では [呼び出し元が確保する 32 バイトの領域](https://learn.microsoft.com/en-us/cpp/build/stack-usage?view=msvc-170) を使う。関数の入口で RSP + 8 から RSP + 39 までがこの領域である。RSP と保存レジスタを変えずに動作するリーフ関数なので、スタックを巻き戻すときは復帰を模擬できる。追加のスタックは常に 0 バイトである。

この方式は、最大参照距離が 8 以下の関数を扱える。距離が上限を超えると `stack_size` と `emit` は `X86Error::StackLimit` を返す。診断には必要なスロット数、利用可能なスロット数と、最大距離の参照を最初に使う命令のソース位置が含まれる。長い式でも短い参照だけを繰り返す場合は処理できる。

Windows x64 で RSP を下げる関数には [プロローグとエピローグ、アンワインド情報](https://learn.microsoft.com/en-us/cpp/build/prolog-and-epilog?view=msvc-170) が必要となる。固定フレームが 1 ページ以上の場合は `__chkstk` による確認も必要となる。ここで返す命令列には関数テーブルやアンワインド情報を含めない。

## 除算と剰余の例外

[Intel の IDIV 命令](https://cdrdv2-public.intel.com/789581/325383-sdm-vol-2abcd.pdf#page=608) に従い、`CDQ` で EAX を EDX:EAX に符号拡張してから `IDIV ECX` を実行する。商は EAX、剰余は EDX に入る。除数が −1 の剰余は常に 0 なので、その場合だけ除算を省く。

0 除算と符号付きの商のあふれはどちらも #DE で停止する。実行環境は停止位置が生成関数内の `IDIV ECX` であることを確かめる。ECX が 0 なら 0 除算、ECX が −1 で EAX が −2147483648 なら商のあふれである。停止した関数から正常復帰させず、呼び出しを中断する。

## 長い参照を含む同じ関数を二つの規約で検査する

9 個の値を順に定義して先頭の値を返す。Windows x64 の診断で必要なスロット数を確認し、同じ関数で AMD64 System V の作業領域を調べる。

neplg2:test
ret: 48
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Target, X86Error }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let mut code %Vec IrInstruction unwrap_ok v::with_capacity 10
    let mut i 0
    while lt i 9:
        do:
            let at IrSpan 3 i (add i 1)
            set code unwrap_ok v::push code (IrInstruction (IrOp::Const i) at)
            set i add i 1
    set code unwrap_ok v::push code (IrInstruction (IrOp::Return (IrValueId 0)) (IrSpan 3 12 15))
    let function unwrap_ok ir::verify code
    let denied x::emit &function X86Target::WindowsX64
    let size unwrap_ok x::stack_size &function X86Target::AMD64SysV
    ir::free function
    match denied:
        Result::Ok bytes:
            io_bytebuf_free bytes
            -1
        Result::Err error:
            match error:
                X86Error::StackLimit reason:
                    let slots and (eq reason.required 9) (eq reason.capacity 8)
                    if and slots (eq reason.span.start 12) size -2
                _: -3
```

## 未検証の命令列を拒否する

命令列の型と参照先を検査する前に `emit` へ渡すと、`&IrFunction` が必要であることを示す診断を受ける。

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Target }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let result x::emit &code X86Target::I386SysV
    v::free code
    match result:
        Result::Err _: 0
        Result::Ok bytes:
            io_bytebuf_free bytes
            1
```

## 出力の所有権

出力を所有したまま長さだけを返すと未解放の診断を受ける。利用後は `io_bytebuf_free` で解放するか、所有権を呼び出し元へ移す必要がある。

neplg2:test[compile_fail]
diag_code: resource.owner.maybe_leak
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Target }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let span IrSpan 0 0 1
    let code %Vec IrInstruction unwrap_ok v::new
    let code unwrap_ok v::push code (IrInstruction (IrOp::Input 0) span)
    let code unwrap_ok v::push code (IrInstruction (IrOp::Return (IrValueId 0)) span)
    let function unwrap_ok ir::verify code
    let result x::emit &function X86Target::AMD64SysV
    ir::free function
    match result:
        Result::Err _: 0
        Result::Ok bytes: io_bytebuf_len &bytes
```

## 検査方法

`trunk build` 後に `node --test nodesrc/test_multilang_x86.cts` を実行する。標準では命令の符号化、即値と変位の境界、上限超過時の診断、出力の確保と書き込みに失敗した場合の解放と再試行を検査する。エミュレータの検査は省略理由を表示する。

Python と Unicorn を使う検査は PowerShell で次のように有効にする。必要に応じて `NEPL_PYTHON` に Python の実行ファイルを指定する。

```powershell
python -m pip install unicorn==2.1.4
$env:NEPL_X86_EMULATE = "1"
node --test nodesrc/test_multilang_x86.cts
```

`x86_emulator.py` は各規約に従って復帰先と引数を用意し、同じ機械語を二つの位置で実行する。AMD64 の 2 回目はコードとスタックを 4 GiB より上に置く。戻り値、停止位置と例外理由、スタック使用量、アクセス範囲、未初期化の領域の読み出し、復帰先、保存レジスタを調べる。ホスト上のネイティブ実行、OS のガードページ処理、例外伝搬とスタックの巻き戻しは検査範囲に含まれない。
