# 同じ可変参照を経由する再借用

可変参照 `r` から二つの参照 `a`、`b` を取り出す。一方が可変参照なら、他方を作る前にその使用を終了する必要がある。

## 二つの共有参照を同時に渡す

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
fn keep %fn &i32 fn &i32 i32 \a\b: *a

fn main %fn void i32 \void:
    let mut x 1
    let r &mut x
    let a &*r
    let b &*r
    keep a b
```

## 可変参照の使用前に共有参照を作る

neplg2:test[compile_fail]
diag_code: resource.borrow.borrow_during_unique
```neplg2
#entry main
#target core
#indent 4
fn keep %fn &mut i32 fn &i32 i32 \a\b: *a

fn main %fn void i32 \void:
    let mut x 1
    let r &mut x
    let a &mut *r
    let b &*r
    keep a b
```

## 共有参照の使用前に可変参照を作る

neplg2:test[compile_fail]
diag_code: resource.borrow.unique_during_shared
```neplg2
#entry main
#target core
#indent 4
fn keep %fn &i32 fn &mut i32 i32 \a\b: *a

fn main %fn void i32 \void:
    let mut x 1
    let r &mut x
    let a &*r
    let b &mut *r
    keep a b
```

## 二つの可変参照を同時に渡す

neplg2:test[compile_fail]
diag_code: resource.borrow.borrow_during_unique
```neplg2
#entry main
#target core
#indent 4
fn keep %fn &mut i32 fn &mut i32 i32 \a\b: *a

fn main %fn void i32 \void:
    let mut x 1
    let r &mut x
    let a &mut *r
    let b &mut *r
    keep a b
```

## 一つ目の可変参照の使用後に再び可変参照を作る

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
fn main %fn void i32 \void:
    let mut x 1
    let r &mut x
    let a &mut *r
    let n *a
    let b &mut *r
    n
```

## 共有参照が生きている間に元の可変参照を関数へ渡す

neplg2:test[compile_fail]
diag_code: resource.borrow.move_from_shared
```neplg2
#entry main
#target core
#indent 4
fn keep %fn &i32 fn &mut i32 i32 \a\b: *a

fn main %fn void i32 \void:
    let mut x 1
    let r &mut x
    let a &*r
    keep a r
```

## 可変参照を再借用した後に親の参照を読み取る

neplg2:test[compile_fail]
diag_code: resource.borrow.use_during_unique
```neplg2
#entry main
#target core
#indent 4
fn main %fn void i32 \void:
    let mut x 1
    let r &mut x
    let a &mut *r
    let v *r
    *a
```

## 共有参照を再借用した後に親の参照から値を読み取る

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
fn main %fn void i32 \void:
    let mut x 1
    let r &mut x
    let a &*r
    let v *r
    *a
```
