neplg2:test
ret: 0
```neplg2
#entry main
#target wasi
#import "core/math" as *

fn main %fn void i32 \void:
    let z %f64 convert_u 0
    if lt z convert_u 1 0 1
```
