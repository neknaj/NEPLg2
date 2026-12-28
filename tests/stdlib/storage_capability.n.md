# 保存先に依存しない固定長レコードの読み書き

レコードは識別子と値を各 4 バイトのリトルエンディアン整数で保持する。`RecordField 8 4` は各レコードの先頭から 4 バイトの位置にある値を指定する。`records::read` には保存先の借用と位置指定の読み取り、`records::write` には保存先の所有権と位置指定の更新を渡す。どちらも同期や公開を要求しない。

## 同一の処理で 2 種類の保存先を更新する

2 件目の値だけを更新し、1 件目の値と両方の識別子が維持されることを確認する。2 件目の値が未格納の時点での読み取りは失敗する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/record" as records
#import "alloc/io/record" as { RecordField }
#import "alloc/io/endian/little" as { read, write, append }
#import "alloc/io/bytebuf" as buf
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let id RecordField 8 0
    let column RecordField 8 4
    let file unwrap_ok buf::from_str "\x01\x00\x00\x00\x34\x12\x00\x00\x02\x00\x00\x00\x07\x00\x00\x00"
    let a %Vec u8 unwrap_ok v::new
    let b unwrap_ok append a 1
    let c unwrap_ok append b 4660
    let d unwrap_ok append c 2
    assert is_none records::read &d read &column 1
    let table unwrap_ok append d 7
    assert_eq 4660 unwrap records::read &file read &column 0
    assert_eq 4660 unwrap records::read &table read &column 0
    assert_eq 7 unwrap records::read &file read &column 1
    assert_eq 7 unwrap records::read &table read &column 1
    assert is_none records::read &table read &column -1
    assert is_none records::read &file read &column 2
    assert is_none records::read &file read &column 536870912
    let next_file unwrap_ok records::write file write &column 1 -2
    let next_table unwrap_ok records::write table write &column 1 -2
    assert_eq 16 buf::len &next_file
    assert_eq 16 v::len &next_table
    assert_eq 1 unwrap records::read &next_file read &id 0
    assert_eq 1 unwrap records::read &next_table read &id 0
    assert_eq 4660 unwrap records::read &next_file read &column 0
    assert_eq 4660 unwrap records::read &next_table read &column 0
    assert_eq 2 unwrap records::read &next_file read &id 1
    assert_eq 2 unwrap records::read &next_table read &id 1
    assert_eq -2 unwrap records::read &next_file read &column 1
    assert_eq -2 unwrap records::read &next_table read &column 1
    buf::free next_file
    v::free next_table
    0
```

## 書き込み範囲が不足した場合は 1 バイトも変更しない

末尾に 3 バイトだけ残る位置を指定する。拒否された整数と所有者を回収し、範囲内の位置へ再試行する。空の保存先と絶対位置の上限も検査する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/record" as records
#import "alloc/io/record" as { RecordField }
#import "alloc/io/endian/little" as { read, write, append }
#import "alloc/io/position" as *
#import "alloc/io/bytebuf" as buf
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let missing RecordField 5 1
    let valid RecordField 4 0
    let file unwrap_ok buf::from_str "ABCD"
    let empty %Vec u8 unwrap_ok v::new
    let no_space unwrap_err write empty 0 123
    let table unwrap_ok append into_owner no_space 123
    let file_error unwrap_err records::write file write &missing 0 42
    let table_error unwrap_err records::write table write &missing 0 -42
    match error_kind &file_error:
        StdErrorKind::IndexOutOfBounds: unit
        _: test_fail "ByteBuf のエラーが異なる"
    match error_kind &table_error:
        StdErrorKind::IndexOutOfBounds: unit
        _: test_fail "Vec のエラーが異なる"
    let a rejected_value &file_error
    let b rejected_value &table_error
    let previous_file into_owner file_error
    let previous_table into_owner table_error
    assert buf::eq &previous_file "ABCD"
    assert_eq 123 unwrap read &previous_table 0
    let high unwrap_err write previous_file 2147483647 99
    let low unwrap_err write previous_table -1 99
    let kept_file into_owner high
    let kept_table into_owner low
    assert buf::eq &kept_file "ABCD"
    assert_eq 123 unwrap read &kept_table 0
    let next_file unwrap_ok records::write kept_file write &valid 0 a
    let next_table unwrap_ok records::write kept_table write &valid 0 b
    assert_eq 42 unwrap read &next_file 0
    assert_eq -42 unwrap read &next_table 0
    buf::free next_file
    v::free next_table
    0
```

## 不正な指定では保存先にアクセスしない

負の番号、乗算や末尾位置のオーバーフロー、幅 0、負の位置、フィールドの越境を検査する。保存先の関数を呼ぶとトラップが発生する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/record" as records
#import "alloc/io/record" as { RecordField }
#import "alloc/io/position" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn read %fn &i32 fn i32 Option i32 \_\_:
    test_fail "読み取りが発生した"

fn write %impure fn i32 impure fn i32 impure fn i32 Result i32 PositionWriteError i32 \_\_\_:
    test_fail "書き込みが発生した"

fn reject %impure fn &RecordField impure fn i32 unit \column\index:
    let source 17
    assert is_none records::read &source read column index
    let problem unwrap_err records::write source write column index 31
    assert_eq 31 rejected_value &problem
    match error_kind &problem:
        StdErrorKind::IndexOutOfBounds: unit
        _: test_fail "位置のエラーが異なる"
    assert_eq 17 into_owner problem

fn main %impure fn void i32 \void:
    let valid RecordField 8 4
    let zero RecordField 0 0
    let negative RecordField 8 -1
    let crossing RecordField 8 5
    let last RecordField 2147483645 0
    reject &valid -1
    reject &valid 268435456
    reject &valid 536870912
    reject &zero 0
    reject &negative 0
    reject &crossing 0
    reject &last 1
    0
```

## 利用者が定義した書き込み関数からの失敗を保存する

保存先が位置 12 で返す `IoError` をそのまま回収する。この保存先は読み取り関数を提供しない。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/record" as records
#import "alloc/io/record" as { RecordField }
#import "alloc/io/position" as *
#import "core/result" as *
#import "core/test" as *

fn write %impure fn i32 impure fn i32 impure fn i32 Result i32 PositionWriteError i32 \prior\offset\value:
    assert_eq 12 offset
    Result::Err failure prior value StdErrorKind::IoError

fn main %impure fn void i32 \void:
    let column RecordField 8 4
    let problem unwrap_err records::write 77 write &column 1 41
    match error_kind &problem:
        StdErrorKind::IoError: unit
        _: test_fail "保存先の失敗原因が異なる"
    assert_eq 41 rejected_value &problem
    assert_eq 77 into_owner problem
    0
```

## 借用した保存先は更新できない

neplg2:test[compile_fail]
diag_code: type.overload.no_match
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/endian/little" as { write }
#import "alloc/io/bytebuf" as buf
#import "core/result" as *

fn main %impure fn void i32 \void:
    let file unwrap_ok buf::from_str "ABCD"
    let next unwrap_ok write &file 0 7
    buf::free next
    buf::free file
    0
```

## 更新後に移動元を再利用できない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/endian/little" as { write, append }
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *

fn main %impure fn void i32 \void:
    let empty %Vec u8 unwrap_ok v::new
    let table unwrap_ok append empty 7
    let next unwrap_ok write table 0 9
    v::free table
    v::free next
    0
```

## エラーから回収した所有者を二度取り出せない

neplg2:test[compile_fail]
diag_code: resource.cell.moved
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/endian/little" as { write }
#import "alloc/io/position" as *
#import "alloc/io/bytebuf" as buf
#import "core/result" as *

fn main %impure fn void i32 \void:
    let problem unwrap_err write buf::empty 0 7
    let file into_owner problem
    let again into_owner problem
    buf::free file
    buf::free again
    0
```
