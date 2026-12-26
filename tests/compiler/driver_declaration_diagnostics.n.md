# driver_declaration_diagnostics

## enum_type_param_bounds_report_diag_code

neplg2:test[compile_fail]
diag_code: type.enum.type_param_bounds_unsupported
```neplg2
#entry main
#indent 4
#target core

trait Marker:
    fn mark %fn Self i32 \_self:
        0

enum Box<.T: Marker>:
    Item %.T

fn main %fn void unit \void:
    unit
```

## struct_type_param_bounds_report_diag_code

neplg2:test[compile_fail]
diag_code: type.struct.type_param_bounds_unsupported
```neplg2
#entry main
#indent 4
#target core

trait Marker:
    fn mark %fn Self i32 \_self:
        0

struct Box<.T: Marker>:
    value %.T

fn main %fn void unit \void:
    unit
```

## duplicate_enum_name_reports_diag_code

neplg2:test[compile_fail]
diag_code: resolve.item.name_conflict
```neplg2
#entry main
#indent 4
#target core

enum Foo:
    A

enum Foo:
    B

fn main %fn void unit \void:
    unit
```

## duplicate_struct_name_reports_diag_code

neplg2:test[compile_fail]
diag_code: resolve.item.name_conflict
```neplg2
#entry main
#indent 4
#target core

struct Foo:
    value %i32

struct Foo:
    other %i32

fn main %fn void unit \void:
    unit
```

## 列挙型のバリアントと後続の列挙型に同名を使える

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#no_prelude

enum Status:
    Check %i32
    Empty

enum Check:
    Ready

fn main %fn void i32 \void:
    let status %Status Check 7
    match Check::Ready:
        Check::Ready:
            match status:
                Status::Check value: value
                Status::Empty: 0
```

## 先行する列挙型と同名のバリアントを修飾名で構築できる

neplg2:test
ret: 7
```neplg2
#entry main
#target core
#no_prelude

enum Check:
    Ready

enum Status:
    Check %i32
    Empty

fn main %fn void i32 \void:
    match Status::Check 7:
        Status::Check value: value
        Status::Empty: 0
```

## 同名の構造体とバリアントを結果型で区別する

neplg2:test
ret: 4
```neplg2
#entry main
#target core
#no_prelude

enum Status:
    Check %i32

struct Check:
    value %i32

fn main %fn void i32 \void:
    let checked %Check Check 4
    let status %Status Check checked.value
    match status:
        Status::Check value: value
```

## 引数を持たない同名のバリアントを結果型で区別する

neplg2:test
ret: 4
```neplg2
#entry main
#target core
#no_prelude

enum First:
    Empty

enum Second:
    Empty

fn main %fn void i32 \void:
    let status %Second Empty
    match status:
        Second::Empty: 4
```

## バリアントの別名でも元の列挙型を構築する

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#no_prelude

enum Status:
    Check %i32

fn make Check;

fn main %fn void i32 \void:
    match make 5:
        Status::Check value: value
```

## 同名のバリアントに対して選択を確定する型情報を要求する

neplg2:test[compile_fail]
diag_code: type.overload.ambiguous
```neplg2
#entry main
#target core
#no_prelude

enum First:
    Check %i32

enum Second:
    Check %i32

fn main %fn void i32 \void:
    let value Check 7
    0
```

## 型と明示的に宣言した関数との重名は拒否する

neplg2:test[compile_fail]
diag_code: resolve.item.name_conflict
```neplg2
#entry main
#target core
#no_prelude

enum Check:
    Ready

fn Check %fn i32 i32 \value:
    value

fn main %fn void i32 \void:
    Check 1
```
