# 共通 IR の引数

`IrSignature n` は i32 を n 個取って i32 を一つ返す関数を表す。n は 0 以上 4 以下とする。`IrOp::Input index` の添字は 0 から数え、宣言の順に対応する。参照回数や最初に使う順序には依存しない。`compiler/ir/verify` の `arity &function` で未使用の引数を含む宣言上の個数を得る。

## 引数の順序と再参照

逆ポーランド記法では `x0` から `x3` を使う。`x` は `x0` と同じ入力である。`compile file_id source` と `verify code` は 1 引数の関数を作り、ほかの個数では `IrSignature` を先頭に渡す。参照実行器は整数 1 個または整数の列を受け取る。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as { IrSignature }
#import "compiler/ir/verify" as ir
#import "compiler/ir/interpreter" as runtime
#import "../../examples/compiler/rpn/frontend" as rpn
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *

fn main %impure fn void i32 \void:
    let function unwrap_ok rpn::compile (IrSignature 4) 20 "x3 x1 - x2 x0 - +"
    let args %Vec i32 unwrap_ok v::new
    let args unwrap_ok v::push args 1
    let args unwrap_ok v::push args 2
    let args unwrap_ok v::push args 3
    let args unwrap_ok v::push args 42
    let result runtime::evaluate &function &args
    ir::free function
    v::free args
    unwrap_ok result
```

## 宣言と入力の検査

引数の個数が範囲外なら `InvalidArity`、添字が範囲外なら `InvalidInput` である。後者には参照した命令と元のバイト範囲が対応する。検証器は失敗時も命令列の所有権を引き取り、領域を解放する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "../../examples/compiler/rpn/frontend" as rpn
#import "../../examples/compiler/rpn/frontend" as { RpnErrorKind }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *
#import "core/test" as *

fn invalid %impure fn i32 impure fn i32 IrError \parameters\index:
    let code %Vec IrInstruction unwrap_ok v::new
    let ref IrInstruction (IrOp::Input index) (IrSpan 7 8 10)
    let code unwrap_ok v::push code ref
    let code unwrap_ok v::push code (IrInstruction (IrOp::Return (IrValueId 0)) (IrSpan 7 10 10))
    unwrap_err ir::verify (IrSignature parameters) code

fn bad_signature %impure fn i32 unit \n:
    let error invalid n 0
    match error.kind:
        IrErrorKind::InvalidArity value: assert_eq n value
        _: test_fail "signature"

fn bad_input %impure fn i32 impure fn i32 unit \n\index:
    let error invalid n index
    assert_eq 0 error.index
    assert_eq 7 error.span.file_id
    assert_eq 8 error.span.start
    assert_eq 10 error.span.end
    match error.kind:
        IrErrorKind::InvalidInput value: assert_eq index value
        _: test_fail "input"

fn main %impure fn void i32 \void:
    bad_signature -1
    bad_signature 5
    bad_input 0 0
    bad_input 4 -1
    bad_input 4 4
    let error unwrap_err rpn::compile (IrSignature 2) 18 "x0 x2 +"
    assert_eq 18 error.span.file_id
    assert_eq 3 error.span.start
    assert_eq 5 error.span.end
    match error.kind:
        RpnErrorKind::InvalidIr failure:
            match failure.kind:
                IrErrorKind::InvalidInput index: assert_eq 2 index
                _: test_fail "index"
        _: test_fail "rpn"
    0
```

## 実引数の過不足

定数を返す関数でも宣言した個数を照合する。`ArgumentCount` は期待した個数と実際の個数を保持する。検証済みの関数と引数列の所有権は呼び出し側にあり、失敗後に同じ関数を再利用できる。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as { IrSignature }
#import "compiler/ir/verify" as ir
#import "compiler/ir/interpreter" as runtime
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "../../examples/compiler/rpn/frontend" as rpn
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let args %Vec i32 unwrap_ok v::new
    let empty unwrap_ok rpn::compile (IrSignature 0) 9 "42"
    let error unwrap_err runtime::evaluate &empty 8
    match error.kind:
        IrRuntimeErrorKind::ArgumentCount count:
            assert_eq 0 count.expected
            assert_eq 1 count.actual
        _: test_fail "extra"
    let result runtime::evaluate &empty &args
    ir::free empty
    let full unwrap_ok rpn::compile (IrSignature 4) 11 "42"
    let error unwrap_err runtime::evaluate &full &args
    ir::free full
    v::free args
    match error.kind:
        IrRuntimeErrorKind::ArgumentCount count:
            assert_eq 4 count.expected
            assert_eq 0 count.actual
        _: test_fail "missing"
    unwrap_ok result
```

## Thumb の入力保存とスタックの上限

3 個以上の入力を保持する場合は、8 バイト分を引数に割り当てた後の容量を検査する。最後の 1 語も SP 相対の 12 ビット変位以内に収める。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as ir
#import "compiler/ir/verify" as { IrFunction }
#import "compiler/backend/arm/thumb" as thumb
#import "compiler/backend/arm/thumb" as { ThumbError }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/test" as *
#import "core/math/i32" as *

fn sample %impure fn i32 impure fn i32 IrFunction \parameters\distance:
    let code %Vec IrInstruction unwrap_ok v::new
    let span IrSpan 7 8 10
    let mut items unwrap_ok v::push code (IrInstruction (IrOp::Input (sub parameters 1)) span)
    while lt (v::len &items) distance:
        do: set items unwrap_ok v::push items (IrInstruction (IrOp::Const 0) span)
    let code unwrap_ok v::push items (IrInstruction (IrOp::Return (IrValueId 0)) (IrSpan 7 12 13))
    unwrap_ok ir::verify (IrSignature parameters) code

fn limit %impure fn i32 impure fn i32 unit \parameters\capacity:
    let f sample parameters capacity
    assert_eq 4096 (unwrap_ok thumb::stack_size &f)
    let code unwrap_ok thumb::emit &f
    io_bytebuf_free code
    ir::free f
    let large sample parameters (add capacity 1)
    let failure unwrap_err thumb::emit &large
    ir::free large
    match failure:
        ThumbError::StackLimit info:
            assert_eq (add capacity 1) info.required
            assert_eq capacity info.capacity
            assert_eq 12 info.span.start
        _: test_fail "limit"

fn main %impure fn void i32 \void:
    limit 2 1024
    limit 3 1022
    limit 4 1022
    0
```

## 形式と呼び出し規約

- 保存する引数が 1 個のときは NIR 第 1 版を使う。第 2 版はヘッダのオフセット 12 に引数の個数を 4 バイトのリトルエンディアンで追加する。先頭の引数を表すタグは 0、続く引数のタグは 11、12、13 である。命令列のバイト数にヘッダを含めない。検査値は個数を含むヘッダと命令列の全体から求める。
- [Wasm](https://www.w3.org/TR/wasm-core-2/) の `main` は宣言した個数の i32 を受け取り、i32 を返す。引数の直後から各命令の値をローカル変数に格納する。引数を含めて添字が 128 以上になれば複数バイトの LEB128 を使う。
- ネイティブのオブジェクトは引数の個数をシンボル表に記録しない。C 側の宣言は例えば `int32_t nepl_transform(int32_t a, int32_t b, int32_t c, int32_t d);` とし、0 引数の宣言は `int32_t nepl_transform(void);` とする。

| ABI | 順に使用する場所 | 戻り値 |
| --- | --- | --- |
| [i386 System V](https://gitlab.com/x86-psABIs/i386-ABI) | 関数の入口の ESP + 4 から 4 バイトずつ | EAX |
| [AMD64 System V](https://www.ucw.cz/~hubicka/papers/abi/node10.html) | EDI、ESI、EDX、ECX | EAX |
| [Windows x64](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention) | ECX、EDX、R8D、R9D | EAX |
| [AAPCS32](https://github.com/ARM-software/abi-aa/blob/main/aapcs32/aapcs32.rst) | r0～r3 | r0 |
| [AAPCS64](https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst) | W0～W3 | W0 |
| [RISC-V ILP32 と LP64](https://docs.riscv.org/reference/abi/v1.0/riscv-cc-procedure-calling-convention.html) | a0～a3 | a0 |

RV64 は各引数と戻り値を符号拡張する。Thumb で作業用スタックが必要な場合、3、4 引数の関数は入力の保存に 8 バイトを使い、参照距離の上限は 1022 となる。`stack_size` の値にはこの領域を含める。Windows x64 は呼び出し元が確保した 32 バイトのホーム領域を使い、RSP を変更しない。

## 検査方法

`trunk build` 後に `node --test nodesrc/test_multilang_arguments.cts nodesrc/test_multilang_cache.cts` を実行する。オブジェクトの命令列も実行する場合は Python に `unicorn==2.1.4` を導入し、環境変数 `NEPL_ARGUMENTS_EMULATE=1` を設定する。必要に応じて `NEPL_PYTHON` に Python のパスを指定する。未指定の環境ではエミュレータによる検査に省略理由を表示する。
