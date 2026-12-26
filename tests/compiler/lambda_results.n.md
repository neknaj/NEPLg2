# 無名関数の引数型、結果型と effect

## lambda_calls_impure_function

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
fn observe %impure fn i32 i32 \x: x
fn use %impure fn i32 impure fn (impure fn i32 i32) i32 \x\f:
    f x
fn main %impure fn void i32 \void:
    use 42 \x:
        observe x
```

## lambda_after_pipe_uses_expected_result

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
fn observe %impure fn i32 bool \_: false
fn observe %impure fn i32 i32 \x: x
fn use %impure fn i32 impure fn (impure fn i32 i32) i32 \x\f:
    f x
fn main %impure fn void i32 \void:
    42 |> use \x:
        observe x
```

## pure_lambda_rejects_impure_call

neplg2:test[compile_fail]
diag_code: effect.pure.calls_impure
```neplg2
#entry main
#target core
#no_prelude
fn observe %impure fn i32 i32 \x: x
fn use %impure fn i32 impure fn (fn i32 i32) i32 \x\f:
    f x
fn main %impure fn void i32 \void:
    use 42 \x:
        observe x
```

## lambda_rejects_mismatched_return

neplg2:test[compile_fail]
diag_code: type.return.mismatch
```neplg2
#entry main
#target core
#no_prelude
fn observe %impure fn i32 i32 \x: x
fn use %impure fn i32 impure fn (impure fn i32 i32) i32 \x\f:
    f x
fn main %impure fn void i32 \void:
    use 42 \x:
        true
```
