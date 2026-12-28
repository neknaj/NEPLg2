# IA-32 と AMD64 の機械語を生成する

`compiler/backend/x86` の `emit` は検証済みの共通 IR と実行先の呼び出し規約を受け取り、i32 の引数を 0～4 個受け取って i32 を返す関数の命令列を `ByteBuf` として返す。生成器は外部関数、アセンブラ、ファイル、IR のシリアライズを使わない。コードの配置、実行権限、例外の処理は実行環境が担当する。

## 呼び出し規約

対象に合わせて `X86Target` の値を選ぶ。どの規約でも戻り値は EAX の 32 ビットにある。呼び出す直前のスタックポインターを 16 バイト境界にそろえる。関数の入口ではスタックの先頭に戻り先があり、`RET` がこの値を取り出す。引数用の領域は呼び出し元が片付ける。

| 対象 | i32 の引数 | 入口での整列 | 保存するレジスタ |
| --- | --- | --- | --- |
| [I386SysV](https://raw.githubusercontent.com/wiki/hjl-tools/x86-psabi/intel386-psABI-draft.pdf#page=13) | ESP + 4 から 4 バイトずつ | ESP + 4 | EBX、EBP、EDI、ESI |
| [AMD64SysV](https://www.ucw.cz/~hubicka/papers/abi/node10.html) | EDI、ESI、EDX、ECX | RSP + 8 | RBX、RBP、R12～R15 |
| [WindowsX64](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention?view=msvc-170) | ECX、EDX、R8D、R9D | RSP + 8 | RBX、RBP、RDI、RSI、R12～R15、XMM6～XMM15 |

### スタック領域と上限

`stack_size` は関数の入口から追加でスタックポインターを下げるバイト数を返す。戻り先の幅は i386 で 4 バイト、AMD64 で 8 バイトである。呼び出し元が用意する領域と、割り込みや例外を処理する領域は別に必要となる。

System V では引数か定数を直接返す 2 命令の関数は作業領域を使わない。それ以外は各値を定義した命令から最後の参照までの距離の最大値を `compiler/backend/common/frame` で求め、4 を掛けて 16 の倍数に切り上げる。大きなフレームでは SP を 4096 バイトずつ下げ、途中の各区間の先頭へ書き込む。実行前に使用可能なスタックに収まることを確認する必要がある。

Windows x64 では [呼び出し元が確保する 32 バイトの領域](https://learn.microsoft.com/en-us/cpp/build/stack-usage?view=msvc-170) を使う。関数の入口で RSP + 8 から RSP + 39 までがこの領域である。RSP と保存レジスタを変えずに動作するリーフ関数なので、スタックを巻き戻すときは復帰を模擬できる。追加のスタックは常に 0 バイトである。

条件分岐を含まない命令列では、後続の命令が参照する値を同時に 8 個まで保持できる。最大参照距離が 8 以下ならスロットを順に繰り返し使う。この距離が 8 を超える場合は生成時に命令あたり 1 バイトの表を確保し、生存区間を調べる。

生存区間の解析では、命令列を末尾から先頭へ走査する。各命令の結果に割り当てたスロットを解放してから、引数順に参照先のスロットを確保する。同じ値を複数回参照する場合は一つのスロットを共有する。結果を使わない除算と剰余も、0 除算などの実行時エラーを検出するために両辺の値を必要とする。表は成功時と失敗時のいずれも解放する。

9 個目のスロットが必要になると、`stack_size` と `emit` は `X86Error::StackLimit` を返す。`required` は 9、`capacity` は 8 である。`span` は逆順の走査で上限を超えたときの命令のソース位置を示す。

Windows x64 で RSP を下げる関数には [プロローグとエピローグ、アンワインド情報](https://learn.microsoft.com/en-us/cpp/build/prolog-and-epilog?view=msvc-170) が必要となる。固定フレームが 1 ページ以上の場合は `__chkstk` による確認も必要となる。ここで返す命令列には関数テーブルやアンワインド情報を含めない。

## 条件分岐

Windows x64 で分岐を含む関数には共通の巡回配置を用いる。最大参照距離が 8 を超えた場合は、その距離と該当命令の位置を報告する。

`IrOp::If` は条件に従って片方の節だけを実行し、`Else` または `End` でその値を合流先のスロットに格納する。`IrOp::Select` は両方の値を計算してから一方を選択する。

[Intel の Jcc と JMP](https://cdrdv2-public.intel.com/789581/325383-sdm-vol-2abcd.pdf#page=659) の相対変位は分岐命令の直後を基準とする。`TEST EAX, EAX` の結果が 0 なら `JZ rel32` で偽の節に移る。真の節の末尾では `JMP rel32` を使う。いずれも変位は符号付き 32 ビットのバイト数であり、出力長の上限 2,147,483,647 バイトの範囲内に収まる。

分岐を含む関数の生成時だけ、IR の命令数を n として 4n バイトの位置表を確保する。生成後と失敗時に位置表を解放するため、実行時のスタックには含めない。

## 除算と剰余の例外

[Intel の IDIV 命令](https://cdrdv2-public.intel.com/789581/325383-sdm-vol-2abcd.pdf#page=608) に従い、`CDQ` で EAX を EDX:EAX に符号拡張してから `IDIV ECX` を実行する。商は EAX、剰余は EDX に入る。除数が −1 の剰余は常に 0 なので、その場合だけ除算を省く。

0 除算と符号付きの商のあふれはどちらも #DE で停止する。実行環境は停止位置が生成関数内の `IDIV ECX` であることを確かめる。ECX が 0 なら 0 除算、ECX が −1 で EAX が −2147483648 なら商のあふれである。停止した関数から正常復帰させず、呼び出しを中断する。

## 長い参照を含む同じ関数を二つの規約で検査する

9 個の値を順に定義して先頭の値を返す。参照距離は 9 だが、保持する値は一つである。Windows x64 の追加スタックは 0 バイトであり、AMD64 System V は 36 バイトを 16 バイト境界に切り上げた 48 バイトを確保する。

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
#import "compiler/backend/x86" as { X86Target }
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
            let at IrSpan 3 i add i 1
            set code unwrap_ok v::push code IrInstruction IrOp::Const i at
            set i add i 1
    set code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 0 IrSpan 3 12 15
    let function unwrap_ok ir::verify code
    let windows x::stack_size &function X86Target::WindowsX64
    let sysv unwrap_ok x::stack_size &function X86Target::AMD64SysV
    let emitted x::emit &function X86Target::WindowsX64
    ir::free function
    match emitted:
        Result::Err _: -1
        Result::Ok bytes:
            let length len &bytes
            free bytes
            match windows:
                Result::Err _: -2
                Result::Ok size: if and eq size 0 gt length 0 sysv -3
```

## 9 個の値を同時に保持する加算を拒否する

逆ポーランド記法で 9 個の値を積み、末尾の二つから順に加算する。末尾から命令列を走査すると、最初の `+` で初めて 9 個の入力がすべて必要になる。この記号は、ファイル 37 の先頭から 18 バイト目に始まる 1 バイトである。

neplg2:test
ret: 9
```neplg2
#entry main
#target core
#no_prelude
#import "../../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Target, X86Error }
#import "alloc/io/bytebuf" as *
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let function unwrap_ok rpn::compile 37 "x 1 2 3 4 5 6 7 8 + + + + + + + +"
    let denied x::emit &function X86Target::WindowsX64
    ir::free function
    match denied:
        Result::Ok bytes:
            free bytes
            -1
        Result::Err error:
            match error:
                X86Error::StackLimit reason:
                    let context and eq reason.capacity 8 eq reason.span.file_id 37
                    let position and eq reason.span.start 18 eq reason.span.end 19
                    if and context position reason.required -2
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
            free bytes
            1
```

## 出力の所有権

出力を所有したまま長さだけを返すと未解放の診断を受ける。利用後は `free` で解放するか、所有権を呼び出し元へ移す必要がある。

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
    let code unwrap_ok v::push code IrInstruction IrOp::Input 0 span
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 0 span
    let function unwrap_ok ir::verify code
    let result x::emit &function X86Target::AMD64SysV
    ir::free function
    match result:
        Result::Err _: 0
        Result::Ok bytes: len &bytes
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

`node --test nodesrc/test_multilang_branch_limits.cts` では、位置表の添字と変位の上限を検査する。
