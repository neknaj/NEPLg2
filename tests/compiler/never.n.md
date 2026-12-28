# 制御を返さない式の型

## 値を選ぶ分岐と組み合わせる

`never` の呼び出しには、他の分岐と同じ値を生成する必要がない。型指定を加えた場合も制御を返さない。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude

fn fail %fn str never \_:
    #intrinsic "unreachable"

fn main %fn void i32 \void:
    match true:
        true: 42
        false: %i32 fail "値がない"
```

## 関数値として受け取る

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *

fn require %fn fn str never fn bool i32 \fail\valid:
    if valid 42 fail "条件を満たさない"

fn main %fn void i32 \void:
    require @test_fail true
```

## 非復帰の入口はトラップで停止する

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void never \void:
    #intrinsic "unreachable"
```

## 値を破棄する記号を付けても復帰しない

neplg2:test[should_panic]
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *

fn main %fn void i32 \void:
    test_fail "停止";
```

## 値を返す本体を拒否する

neplg2:test[compile_fail]
diag_code: type.return.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void never \void:
    unit
```

## 戻る経路が一つでも残る分岐を拒否する

neplg2:test[compile_fail]
diag_code: type.return.mismatch
```neplg2
#entry main
#target core
#no_prelude
#import "core/test" as *

fn main %fn void never \void:
    if true 1 test_fail "停止"
```

## 型指定だけで値を非復帰の式に変換する操作を拒否する

neplg2:test[compile_fail]
diag_code: type.annotation.mismatch
```neplg2
#entry main
#target core
#no_prelude

fn main %fn void i32 \void:
    %never 7
```
