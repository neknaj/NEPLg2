# ByteBuilder の範囲操作

## 借用した入力の追記と重複区間の移動

不正な範囲を指定した場合は出力先を回収できる。中央の範囲を除去するときに転送元と転送先が重なっても、後続のバイト列と容量を維持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuf" as buf
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/test" as *

fn recover %fn ByteBuilderError ByteBuilder \e:
    let invalid match error_kind &e:
        StdErrorKind::InvalidOperation: true
        _: false
    assert invalid
    byte_builder_error_builder e

fn main %fn void i32 \void:
    let source unwrap_ok push byte_builder_empty "01あ34567"
    let capacity cap &source
    let out unwrap_ok push byte_builder_empty ">"
    let out1 recover unwrap_err push_slice out &source 5 4
    let out2 unwrap_ok push_slice out1 &source 10 10
    let out3 unwrap_ok push_slice out2 &source 2 5
    let output unwrap_ok finish out3
    assert buf::eq &output ">あ"
    buf::free output
    let a recover unwrap_err remove_range source -1 3
    let b recover unwrap_err remove_range a 6 5
    let c recover unwrap_err remove_range b 0 11
    let d unwrap_ok remove_range c 2 2
    let original unwrap_ok push_slice byte_builder_empty &d 0 len &d
    let copy unwrap_ok finish original
    assert buf::eq &copy "01あ34567"
    buf::free copy
    let e unwrap_ok remove_range d 2 5
    let f unwrap_ok remove_range e 5 7
    assert eq cap &f capacity
    let result unwrap_ok finish f
    assert buf::eq &result "01345"
    buf::free result
    0
```

## 戻り値の型に従って UTF-8 の検査とバイナリの複製を選択する

文字の途中で区切った範囲はテキストとしての読出しに失敗する。同じ範囲をバイナリとして読み出した結果は、入力の解放後も有効である。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "alloc/io/bytebuilder" as *
#import "alloc/io/bytebuilder/range" as range
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/str" as text
#import "core/test" as *

fn outside %fn StdErrorKind bool \kind:
    match kind:
        StdErrorKind::IndexOutOfBounds: true
        _: false

fn main %fn void i32 \void:
    let source unwrap_ok push byte_builder_empty "AあB"
    assert outside unwrap_err %Result str StdErrorKind range::slice &source -1 1
    assert outside unwrap_err %Result ByteBuf StdErrorKind range::slice &source 4 2
    assert outside unwrap_err %Result str StdErrorKind range::slice &source 4 6
    let partial unwrap_err %Result str StdErrorKind range::slice &source 2 3
    let invalid match partial:
        StdErrorKind::InvalidUtf8: true
        _: false
    assert invalid
    let empty unwrap_ok %Result str StdErrorKind range::slice &source 5 5
    assert text::eq empty ""
    let whole unwrap_ok %Result str StdErrorKind range::slice &source 1 4
    let bytes unwrap_ok %Result ByteBuf StdErrorKind range::slice &source 2 3
    free source
    assert text::eq whole "あ"
    assert eq buf::len &bytes 1
    assert eq buf::byte_at_or &bytes 0 -1 129
    buf::free bytes
    0
```
