# block_diagnostics

## nested_generic_function_infers_its_type_argument

neplg2:test
ret: 1
```neplg2
#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    fn id <.T> %fn .T .T \x:
        x
    id 1
```

## nested_raw_block_reports_diag_code

neplg2:test[compile_fail]
diag_code: type.raw_block.invalid_placement
```neplg2
#entry main
#indent 4
#target wasm

fn main %fn void i32 \void:
    block:
        #wasm:
            i32.const 1
    0
```
