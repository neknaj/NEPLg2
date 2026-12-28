# 共通 IR の前置記法とテキスト

各語の範囲には演算と即値の間の空白を含め、前後の空白を含めない。
共有値の定義と二つの参照は同じ番号を保持する。書き込み時に区切りと整数の表記を正規化し、元の列は保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/prefix/text" as ir
#import "compiler/ir/prefix/types" as *
#import "compiler/ir/model" as { IrSpan, IrBinaryOp }
#import "alloc/collections/vec" as v
#import "alloc/io/bytebuf" as bytes
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn position %fn IrSpan fn i32 fn i32 unit \span\start\end:
    assert_eq 7 span.file_id
    assert_eq start span.start
    assert_eq end span.end

fn main %impure fn void i32 \void:
    let words unwrap_ok ir::read 7 "\tlet  2\nmul arg\t0 i32 +003\r\nreturn add ref 2 ref 2  "
    assert_eq 8 v::len &words
    let binding unwrap v::get &words 0
    position binding.span 1 7
    match binding.op:
        PrefixOp::Bind index: assert_eq 2 index
        _: test_fail "定義"
    let product unwrap v::get &words 1
    position product.span 8 11
    match product.op:
        PrefixOp::Binary op:
            match op:
                IrBinaryOp::Mul: unit
                _: test_fail "乗算"
        _: test_fail "二項演算"
    let input unwrap v::get &words 2
    position input.span 12 17
    match input.op:
        PrefixOp::Arg index: assert_eq 0 index
        _: test_fail "引数"
    let literal unwrap v::get &words 3
    position literal.span 18 26
    match literal.op:
        PrefixOp::I32 value: assert_eq 3 value
        _: test_fail "定数"
    let output unwrap_ok ir::write &words
    let left unwrap v::get &words 6
    let right unwrap v::get &words 7
    v::free words
    position left.span 39 44
    position right.span 45 50
    match left.op:
        PrefixOp::Use index: assert_eq 2 index
        _: test_fail "左辺の参照"
    match right.op:
        PrefixOp::Use index: assert_eq 2 index
        _: test_fail "右辺の参照"
    assert bytes::eq &output "let 2 mul arg 0 i32 3 return add ref 2 ref 2"
    bytes::io_bytebuf_free output
    0
```

## すべての演算と整数の境界

空の語列からは空のバイト列を生成する。整数には先頭の正号とゼロを許し、負のゼロは 0 として出力する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/prefix/text" as ir
#import "alloc/collections/vec" as v
#import "alloc/io/bytebuf" as bytes
#import "core/result" as *
#import "core/test" as *

fn canonical %impure fn str impure fn str unit \source\expected:
    let words unwrap_ok ir::read 0 source
    let output unwrap_ok ir::write &words
    v::free words
    assert bytes::eq &output expected
    bytes::io_bytebuf_free output

fn main %impure fn void i32 \void:
    canonical "" ""
    canonical " \t\r\n" ""
    canonical "return select lt_s i32 -2147483648 arg 0 div_s arg 0 i32 2 rem_s add i32 +2147483647 i32 -0 i32 3" "return select lt_s i32 -2147483648 arg 0 div_s arg 0 i32 2 rem_s add i32 2147483647 i32 0 i32 3"
    canonical "return select eq i32 +000 i32 -0 sub i32 3 i32 1 mul i32 2 arg +0" "return select eq i32 0 i32 0 sub i32 3 i32 1 mul i32 2 arg 0"
    canonical "let +2147483647 arg +002147483647 return ref +2147483647" "let 2147483647 arg 2147483647 return ref 2147483647"
    0
```

## 不正な語の位置

字句の範囲は UTF-8 のバイト位置である。即値の欠落は末尾の空白を含めた入力の終端を指し、不正な整数は符号を含む即値全体を指す。
添字には負号を認めない。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/prefix/text" as ir
#import "compiler/ir/prefix/types" as *
#import "compiler/ir/model" as { IrSpan }
#import "core/result" as *
#import "core/test" as *

fn position %fn IrSpan fn i32 fn i32 fn i32 unit \span\file\start\end:
    assert_eq file span.file_id
    assert_eq start span.start
    assert_eq end span.end

fn invalid %impure fn str impure fn i32 impure fn i32 unit \source\start\end:
    match unwrap_err ir::read 7 source:
        PrefixIrError::InvalidInteger span: position span 7 start end
        _: test_fail "不正な十進整数"

fn main %impure fn void i32 \void:
    invalid "return i32 2147483648" 11 21
    invalid "return i32 -2147483649" 11 22
    invalid "arg -0" 4 6
    invalid "let -1" 4 6
    invalid "ref -2" 4 6
    invalid "i32 +" 4 5
    invalid "i32 -" 4 5
    invalid "i32 --1" 4 7
    invalid "i32 1_1" 4 7
    invalid "i32 １" 4 7
    invalid "i32 0x2a" 4 8
    invalid "i32 4雪" 4 8
    match unwrap_err ir::read 7 "return 色名 arg 1":
        PrefixIrError::UnknownToken span: position span 7 7 13
        _: test_fail "未知語"
    match unwrap_err ir::read 7 "return addx":
        PrefixIrError::UnknownToken span: position span 7 7 11
        _: test_fail "演算名の部分一致"
    match unwrap_err ir::read 7 "return i32 \t":
        PrefixIrError::Truncated span: position span 7 12 12
        _: test_fail "即値の欠落"
    match unwrap_err ir::read -3 "return":
        PrefixIrError::InvalidSpan span: position span -3 0 0
        _: test_fail "不正なファイル番号"
    0
```

## 不正な添字を持つ語列の出力

手動で構築した列の検査に失敗しても、呼び出し側は元の列を参照して解放できる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#no_prelude
#import "compiler/ir/prefix/text" as ir
#import "compiler/ir/prefix/types" as *
#import "compiler/ir/model" as { IrSpan }
#import "alloc/collections/vec" as v
#import "core/result" as *
#import "core/test" as *

fn reject %impure fn PrefixOp unit \op:
    let words unwrap_ok v::filled 1 PrefixWord op IrSpan 8 3 9
    match unwrap_err ir::write &words:
        PrefixIrError::InvalidInteger span:
            assert_eq 8 span.file_id
            assert_eq 3 span.start
            assert_eq 9 span.end
        _: test_fail "負の添字"
    assert_eq 1 v::len &words
    v::free words

fn main %impure fn void i32 \void:
    reject PrefixOp::Arg -1
    reject PrefixOp::Bind -1
    reject PrefixOp::Use -1
    0
```
