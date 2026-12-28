# メモリ操作と同名の整数関数

選択した定義は六つとも整数を返す。引数や戻り値にメモリ領域の操作を適用すると、領域を持たない整数のフィールドを参照してしまう。

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#no_prelude

fn region_new %fn i32 fn i32 i32 \x\y:
    y

fn mem_ptr_wrap %fn i32 fn i32 i32 \x\y:
    y

fn mem_ptr_add %fn i32 fn i32 i32 \x\y:
    y

fn region_ptr %fn i32 i32 \x:
    x

fn region_ptr_at %fn i32 fn i32 i32 \x\y:
    y

fn region_token_raw_ref %fn i32 i32 \x:
    x

fn main %fn void i32 \void:
    let a region_new 3 5
    let b mem_ptr_wrap 4 a
    let c mem_ptr_add 6 b
    region_token_raw_ref region_ptr region_ptr_at 7 c
```
