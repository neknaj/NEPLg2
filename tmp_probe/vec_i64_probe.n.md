neplg2:test
ret: 0
```neplg2
#entry main
#target wasi
#import "alloc/collections/vec" as *
#import "core/math" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let x %i64 extend_u 1
    let xs %Vec i64:
        unwrap_ok new
        |> push x |> unwrap_ok
    let n len &xs
    free xs
    if eq n 1 0 1
```
