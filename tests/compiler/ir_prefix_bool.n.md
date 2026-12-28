# 共通 IR の単一関数における真偽値

## 単一関数とモジュールの相互運用

真偽値を含む関数を単一定義の NIR 第 6 版に保存する。同じバイト列を関数とモジュールの双方で読み取る。
元のソースでの `false` の範囲、命令の個数、引数の位置、未選択の枝で除算を実行しないことを確認する。

neplg2:test
case: ir_prefix_bool_module
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/prefix" as p
#import "compiler/ir/prefix/module" as m
#import "compiler/ir/verify" as ir
#import "compiler/ir/module" as program
#import "compiler/ir/interpreter" as run
#import "compiler/ir/module/interpreter" as execute
#import "alloc/io/bytebuf" as bytes
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *

fn valid %fn IrInstruction bool \item:
    let location item.span
    match item.op:
        IrOp::Bool value:
            and not value and eq location.file_id 7 and eq location.start 10 eq location.end 15
        _: false

fn main %impure fn void i32 \void:
    let source "return if false yield div_s i32 1 i32 0 yield arg 0"
    let original unwrap_ok p::parse IrSignature 1 7 source
    let data unwrap_ok p::encode &original
    ir::free original
    let version bytes::byte_at_or &data 3 -1
    let single unwrap_ok p::decode &data
    let module unwrap_ok m::decode &data
    bytes::free data
    let counts and eq ir::len &single 9 eq program::instruction_count &module 9
    let first valid unwrap ir::get &single 0
    let second valid unwrap program::instruction &module 0
    let x unwrap_ok run::evaluate &single 42
    let y unwrap_ok execute::evaluate &module 42
    ir::free single
    program::free module
    if and eq version 6 and counts and first and second eq x y x -1
```

## 関数合成時の展開

検証済みの関数を呼び出し元の命令列へ展開し、真偽値を条件として使用する。

neplg2:test
case: ir_prefix_bool_inline
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/prefix" as p
#import "compiler/ir/verify" as ir
#import "compiler/ir/compose" as join
#import "compiler/ir/compose" as { IrContract }
#import "compiler/ir/interpreter" as run
#import "core/result" as *

fn main %impure fn void i32 \void:
    let source "return select true arg 0 i32 7"
    let f unwrap_ok p::parse IrSignature 1 7 source
    let span IrSpan 9 5 11
    let signature IrContract 1 0 0 0 0 0
    let input join::input join::start signature span 0 span
    let combined join::apply input &f signature span
    ir::free f
    let g unwrap_ok join::finish combined
    let result run::evaluate &g 42
    ir::free g
    unwrap_ok result
```

## 旧版への書き込み制限

第 1〜3 版専用の書き込み API は、その版の読取器が復元できない真偽値命令を拒否する。

neplg2:test
case: ir_prefix_bool_legacy
ret: 19
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/prefix" as p
#import "compiler/ir/binary" as legacy
#import "compiler/ir/binary" as { CacheError }
#import "compiler/ir/verify" as ir
#import "alloc/io/bytebuf" as bytes
#import "core/math/i32" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let f unwrap_ok p::parse IrSignature 1 7 "return select true arg 0 i32 7"
    let result legacy::encode &f
    ir::free f
    match result:
        Result::Ok data:
            bytes::free data
            -1
        Result::Err error:
            match error:
                CacheError::InvalidTag item: if eq item.index 0 item.value -2
                _: -3
```

## 仮引数の個数と署名長

仮引数 0 個と 4 個で第 6 版の署名長と本体の境界を照合する。
仮引数の個数が異なる場合も、返却時には入力のバイト列を保持しない。

neplg2:test
case: ir_prefix_bool_arity
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/prefix" as p
#import "compiler/ir/verify" as ir
#import "compiler/ir/interpreter" as run
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "alloc/io/bytebuf" as bytes
#import "core/math/i32" as *
#import "core/result" as *

fn sample %impure fn i32 impure fn str i32 \arity\source:
    let f unwrap_ok p::parse IrSignature arity 3 source
    let data unwrap_ok p::encode &f
    ir::free f
    let g unwrap_ok p::decode &data
    bytes::free data
    let count ir::arity &g
    let arguments %Vec i32 unwrap_ok v::filled arity 40
    let answer run::evaluate &g &arguments
    v::free arguments
    ir::free g
    if eq count arity unwrap_ok answer -100

fn main %impure fn void i32 \void:
    let a sample 0 "return select true i32 2 i32 0"
    let b sample 4 "return if false yield i32 0 yield arg 3"
    add a b
```

## Windows x64 の値の割り当て

最初の真偽値を後方で参照する。値の距離は 8 命令を超えるが、同時に保持する値の数は 3 である。
Windows x64 では呼び出し元の確保した領域に割り当てる。

neplg2:test
case: ir_prefix_bool_windows_x64
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/prefix" as p
#import "compiler/ir/verify" as ir
#import "compiler/ir/interpreter" as run
#import "compiler/backend/x86" as x
#import "compiler/backend/x86" as { X86Target }
#import "alloc/io/bytebuf" as bytes
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let source "let 0 true let 1 i32 1 let 2 i32 2 let 3 i32 3 let 4 i32 4 let 5 i32 5 let 6 i32 6 let 7 i32 7 return select ref 0 arg 0 i32 0"
    let f unwrap_ok p::parse IrSignature 1 4 source
    let stack unwrap_ok x::stack_size &f X86Target::WindowsX64
    let data unwrap_ok x::emit &f X86Target::WindowsX64
    let answer run::evaluate &f 42
    ir::free f
    let size bytes::len &data
    bytes::free data
    if and eq stack 0 gt size 0 unwrap_ok answer -1
```
