# WASI Preview 1 から Linux x86-64 への openat フラグの変換

## ディレクトリとファイル作成のフラグを分ける

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target wasm
#import "platforms/linux/open_flags" as *
#import "core/result" as *
#import "core/cast" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let dir unwrap_ok open_flags 0 2 %i64 cast 16384 0
    let write unwrap_ok open_flags 0 9 %i64 cast 64 0
    if and eq dir 196608 eq write 131649 0 1
```

## 読み取り専用での切り詰めと、ディレクトリ作成の誤指定を拒否する

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target wasm
#import "platforms/linux/open_flags" as *
#import "core/result" as *
#import "core/cast" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let read_only unwrap_err open_flags 0 9 %i64 cast 2 0
    let create_dir unwrap_err open_flags 0 3 %i64 cast 16384 0
    let write_dir unwrap_err open_flags 0 2 %i64 cast 64 0
    if and eq read_only 28 and eq create_dir 28 eq write_dir 28 0 1
```

## 読み書き、排他作成、追記、シンボリックリンクの指定を変換する

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target wasm
#import "platforms/linux/open_flags" as *
#import "core/result" as *
#import "core/cast" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let rw unwrap_ok open_flags 1 0 %i64 cast 66 0
    let exclusive unwrap_ok open_flags 1 5 %i64 cast 64 0
    let append unwrap_ok open_flags 1 0 %i64 cast 64 1
    if and eq rw 2 and eq exclusive 193 eq append 1025 0 1
```

## 未対応のビットを無視せず ENOTSUP を返す

neplg2:test
ret: 0
```neplg2
#entry main
#indent 4
#target wasm
#import "platforms/linux/open_flags" as *
#import "core/result" as *
#import "core/cast" as *
#import "core/math" as *

fn main %fn void i32 \void:
    let lookup unwrap_err open_flags 2 0 %i64 cast 2 0
    let open unwrap_err open_flags 0 16 %i64 cast 2 0
    let fd unwrap_err open_flags 0 0 %i64 cast 64 4
    if and eq lookup 58 and eq open 58 eq fd 58 0 1
```
