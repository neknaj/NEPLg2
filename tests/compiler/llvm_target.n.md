# llvm target doctest

`nodesrc/tests.js --runner llvm` から `nepl-cli --target llvm` を呼び出して検証する。

## llvm_raw_block_compile

neplg2:test[llvm_cli]
```neplg2
#target llvm
#entry main
#indent 4
#llvmir:
    define i32 @main() {
    entry:
        ret i32 7
    }
```

## llvm_parsed_subset_const_i32

neplg2:test[llvm_cli]
```neplg2
#target llvm
#entry c
#indent 4
fn c %fn void i32 \void:
    123
```

## #entry が指定した関数が終了コードを決定する

補助関数 `main` は 7 を返す。`boot` はその値を破棄して 9 を返すため、実行形式の終了コードは 9 になる。

neplg2:test[llvm_cli]
ret: 9
```neplg2
#target llvm
#no_prelude
#entry boot
fn main %fn void i32 \void:
    7
fn boot %fn void i32 \void:
    main;
    9
```

## llvm_rejects_wasm_body

neplg2:test[llvm_cli, compile_fail]
diag_code: effect.raw_body.target_mismatch
```neplg2
#target llvm
#entry main
#indent 4

fn main %fn void i32 \void:
    #wasm:
        i32.const 1
```

## llvm_math_add_from_stdlib

neplg2:test[llvm_cli]
```neplg2
#target llvm
#entry main
#indent 4
#import "core/math" as *

#llvmir:
    define i32 @main() {
    entry:
        %x = call i32 @add(i32 20, i32 22)
        ret i32 %x
    }
```

## llvm_mem_alloc_store_load

neplg2:test[llvm_cli]
```neplg2
#target llvm
#entry main
#indent 4
#import "core/mem" as *
#import "core/mem/raw" as *
#import "core/math" as *

#llvmir:
    define i32 @main() {
    entry:
        %p = add i32 16, 0
        call void @store_i32(i32 %p, i32 77)
        %v = call i32 @load_i32(i32 %p)
        ret i32 %v
    }
```

## llvm_precheck_rejects_wasm_only_intrinsic

neplg2:test[llvm_cli, compile_fail]
diag_code: type.intrinsic.unknown
```neplg2
#target llvm
#entry main
#indent 4

fn main %fn void i32 \void:
    #intrinsic "i32_add" <> (1, 2)
```
