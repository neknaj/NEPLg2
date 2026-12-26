# WASI コマンドの終了とトラップ

## wasix_nonzero_exit_is_a_program_status

`main` の非ゼロの戻り値はコマンドの終了コードになる。標準出力にはプログラムが書いた文字列だけが残る。

neplg2:test[stdio, normalize_newlines]
exit_code: 7
stdout: "完了\n"
```neplg2
#entry main
#target wasix
#no_prelude
#import "std/stdio" as *
fn main %impure fn void i32 \void:
    "完了" |> println
    7
```

## wasix_trap_is_distinct_from_process_exit

`unreachable` は `main` の戻り値を生成せずに実行を中断する。

neplg2:test[should_panic]
```neplg2
#entry main
#target wasix
#no_prelude
fn main %fn void i32 \void:
    #intrinsic "unreachable" <> ()
```

## wasi_zero_exit

neplg2:test
exit_code: 0
```neplg2
#entry main
#target std
#no_prelude
fn main %fn void i32 \void:
    0
```

## wasi_explicit_exit_precedes_the_return_value

`proc_exit 9` は入口の評価を終了する。後続の `2` は評価しない。

neplg2:test
exit_code: 9
```neplg2
#entry main
#target std
#no_prelude
#extern "wasi_snapshot_preview1" "proc_exit" fn finish %impure fn i32 unit
fn main %impure fn void i32 \void:
    finish 9;
    2
```

## wasix_unit_is_a_successful_command

`unit` を返すコマンドの終了コードは 0 である。

neplg2:test
exit_code: 0
```neplg2
#entry main
#target wasix
#no_prelude
fn main %fn void unit \void:
    ()
```
