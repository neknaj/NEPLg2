# ByteBuilder の送信済み範囲の除去

## 転送元と転送先が重なっても残りのバイト列を保持し、空いた領域に追記できる

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target wasm
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *
#import "core/field" as *

fn main %fn void i32 \void:
    let buffer unwrap_ok byte_builder_with_capacity 8
    let pending unwrap_ok byte_builder_push_str buffer "ABCDEF"
    let rest unwrap_ok remove_prefix pending 2
    let kept *get_ref &rest "cap"
    let full unwrap_ok byte_builder_push_str rest "GHIJ"
    let bytes unwrap_ok byte_builder_finish full
    let mut valid and eq kept 8 eq io_bytebuf_len &bytes 8
    let mut i 0
    while lt i 8:
        do:
            match io_bytebuf_byte_at &bytes i:
                Option::Some b:
                    set valid and valid eq b add 67 i
                Option::None:
                    set valid false
            set i add i 1
    io_bytebuf_free bytes
    if valid 0 1
```

## 負の長さと使用量を超える長さを拒否し、長さ 0 では内容を維持する

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target wasm
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *
#import "core/field" as *

fn main %fn void i32 \void:
    let buffer unwrap_ok byte_builder_with_capacity 8
    let pending unwrap_ok byte_builder_push_str buffer "ABCDEF"
    let neg unwrap_err remove_prefix pending -1
    let large unwrap_err remove_prefix byte_builder_error_builder neg 7
    let same unwrap_ok remove_prefix byte_builder_error_builder large 0
    let bytes unwrap_ok byte_builder_finish same
    let n io_bytebuf_len &bytes
    let first io_bytebuf_byte_at &bytes 0
    io_bytebuf_free bytes
    match first:
        Option::Some b:
            if and eq b 65 eq n 6 0 1
        Option::None:
            2
```

## 全量を除去しても確保済みの領域を再利用できる

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target wasm
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *
#import "core/field" as *

fn main %fn void i32 \void:
    let buffer unwrap_ok byte_builder_with_capacity 8
    let pending unwrap_ok byte_builder_push_str buffer "ABCDEF"
    let empty unwrap_ok remove_prefix pending 6
    let again unwrap_ok remove_prefix empty 0
    let n *get_ref &again "len"
    let cap *get_ref &again "cap"
    byte_builder_free again
    if and eq n 0 eq cap 8 0 1
```

## 実際の領域より長い ByteBuf のアドレス取得を拒否する

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target wasm
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math" as *
#import "core/field" as *

#import "core/mem" as *

fn main %fn void i32 \void:
    let region unwrap_ok alloc_region<u8> 2
    let oversized io_bytebuf_finish_region region 3
    let invalid io_bytebuf_ptr_ref &oversized
    io_bytebuf_free oversized
    match invalid:
        Option::None:
            0
        Option::Some _:
            1
```
