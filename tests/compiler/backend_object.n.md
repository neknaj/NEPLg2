# AMD64 のオブジェクトを C とリンクする

`compiler/backend/object` の `emit` は、検証済みの `&IrFunction`、対象、公開するシンボル名を受け取り、`Result ByteBuf ObjectError` を返す。関数は `int32_t f(int32_t x)` と同じ規約で呼び出せる。出力には一つの関数が入り、外部参照と再配置はない。関数名には英数字と下線を使い、先頭には数字を使えない。

- `ObjectTarget::AMD64Elf` は [ELF の再配置可能オブジェクト](https://gabi.xinuos.com/elf/02-eheader.html)である。[System V AMD64 ABI](https://www.ucw.cz/~hubicka/papers/abi/node10.html) に従い、引数を EDI から受け取り、結果を EAX に返す。`.text` 内の関数を[シンボル表](https://gabi.xinuos.com/elf/05-symtab.html)に登録し、空の `.note.GNU-stack` により実行可能なスタックが不要であることをリンカーに伝える。
- `ObjectTarget::AMD64Coff` は [Microsoft COFF](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format) のオブジェクトである。[Windows x64 の呼び出し規約](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention)に従い、引数を ECX から受け取り、結果を EAX に返す。現在は RSP を変更しないリーフ関数に限り、[呼び出し元が確保した 32 バイト](https://learn.microsoft.com/en-us/cpp/build/stack-usage)に作業領域が収まらないときは `ObjectError::Code` で `X86Error::StackLimit` を返す。

## 長いシンボル名を含む COFF

`nepl_transform` は 8 バイトを超えるため、シンボル表には文字列表へのオフセットを記録する。この例の出力は、命令列までの 64 バイト、恒等関数の 3 バイト、シンボル表の 18 バイト、文字列表の 19 バイトを合わせて 104 バイトである。

neplg2:test
ret: 104
```neplg2
#entry main
#target core
#no_prelude
#import "../../examples/compiler/rpn/frontend" as rpn
#import "compiler/ir/verify" as ir
#import "compiler/backend/object" as object
#import "compiler/backend/object" as { ObjectTarget }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let function unwrap_ok rpn::compile 0 "x"
    let result object::emit &function ObjectTarget::AMD64Coff "nepl_transform"
    ir::free function
    match result:
        Result::Err _: -1
        Result::Ok bytes:
            let length io_bytebuf_len &bytes
            io_bytebuf_free bytes
            length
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
#import "compiler/backend/object" as object
#import "compiler/backend/object" as { ObjectTarget }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let code %Vec IrInstruction unwrap_ok v::new
    let result object::emit &code ObjectTarget::AMD64Elf "identity"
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
#import "compiler/backend/object" as object
#import "compiler/backend/object" as { ObjectTarget }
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
    let result object::emit &function ObjectTarget::AMD64Coff "identity"
    ir::free function
    match result:
        Result::Err _: 0
        Result::Ok bytes: io_bytebuf_len &bytes
```

## 生成と実行の検査方法

リポジトリのルートで `trunk build` を実行した後、`node --test nodesrc/test_multilang_object.cts` を実行する。ヘッダ、各セクション、シンボル名、命令列、確保失敗時の解放、WASI の標準出力と診断を調べる。外部のリンカーを使う検査は既定で理由を示して省略する。

| 環境 | `NEPL_OBJECT_LINK` | 使用するツール |
| --- | --- | --- |
| Linux x86-64 | `1` | `cc`、`readelf` |
| Windows x64 | `1` | Clang、LLD |
| Windows x64 | `msvc` | Clang、Visual Studio の `link.exe` |
| Windows x64 | `wsl` | WSL 上の `cc`、`readelf` |
| Windows x64 | `all` | Windows の両リンカーと WSL 上のツール |

## 手動でリンクする

`examples/compiler/aot/emit.nepl` は逆ポーランド記法の `x 3 * 1 +` を検証し、得られた関数から直接オブジェクトを生成する。AMD64 の出力には `elf` または `coff` を指定する。ほかの対象は[複数の ABI に向けて ELF を生成する](./backend_elf.n.md)に記載する。標準出力はバイナリであり、診断は標準エラー出力に送る。以下の例では `nepl-cli` を PATH に加えておく。

Linux x86-64 では以下の手順で実行する。

```sh
nepl-cli --run --target std --stdlib-root stdlib --input examples/compiler/aot/emit.nepl -- elf > transform.o
cc -std=c11 -O2 -Wall -Wextra -Werror examples/compiler/aot/call.c transform.o -o linked
./linked
```

Windows x64 では、バイト列を文字列に変換せず保存するため、Python からバイナリモードでファイルを開く。

```powershell
python -c "import subprocess; f = open('transform.obj', 'wb'); subprocess.run(['nepl-cli', '--run', '--target', 'std', '--stdlib-root', 'stdlib', '--input', 'examples/compiler/aot/emit.nepl', '--', 'coff'], check=True, stdout=f); f.close()"
clang -std=c11 -O2 -Wall -Wextra -Werror -fuse-ld=lld examples/compiler/aot/call.c transform.obj -o linked.exe
.\linked.exe
```

`call.c` は `i32` の最小値と最大値、−32768 から 32767 までの連続値について、符号なし 32 ビット演算で求めた結果と照合する。すべて一致すると `nepl_transform(7) = 22` を表示し、終了コード 0 を返す。
