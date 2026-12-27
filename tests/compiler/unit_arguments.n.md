# unit 型の実引数

## 直接呼び出しと関数値を経由した呼び出しで引数の評価順序を保つ

`unit` を返す式も一度ずつ評価する。前後の出力を比較し、中央の整数は戻り値で確認する。

neplg2:test[stdio, normalize_newlines]
exit_code: 42
stdout: "ABCD"
```neplg2
#entry main
#target std
#no_prelude
#import "std/stdio" as *

fn middle %fn unit fn i32 fn unit i32 \first\x\last:
    first;
    last;
    x

fn main %impure fn void i32 \void:
    let call %fn unit fn i32 fn unit i32 @middle
    let x middle (print "A") 42 (print "B")
    call (print "C") x (print "D")
```

## 総称関数に unit を渡し、戻り値を再利用する

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude

fn identity <.T> %fn .T .T \item: item
fn consume %fn unit i32 \item:
    item;
    42

fn main %fn void i32 \void:
    let call %fn unit unit @identity
    consume (identity (call unit))
```
