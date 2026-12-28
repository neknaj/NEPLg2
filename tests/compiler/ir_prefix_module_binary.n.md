# 前置記法のモジュールを保存する

NIR 第 6 版は公開定義番号、全ての署名と宣言、宣言順の本体を保存する。
各本体では演算と即値を実引数の前に置き、先に評価した値を `ref` で参照する。
宣言と命令の位置はファイル番号と UTF-8 のバイト範囲である。

## 前方参照、命令位置、再符号化

同じ署名を使う二つの定義を記録する。先頭の本体の語列はバイト位置 67 から始まる。
`call` のタグ 27 は位置 78 にあり、定義番号と実引数の個数に続いて `ref` が現れる。
保存元と入力バイト列を解放した後も復元したモジュールを評価できる。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/module" as ir
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/model" as { IrSpan }
#import "alloc/io/bytebuf" as bytes
#import "alloc/io/endian/little" as little
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/option" as *
#import "core/result" as *

fn same_span %fn IrSpan fn IrSpan bool \a\b:
    and eq a.file_id b.file_id and eq a.start b.start eq a.end b.end

fn main %impure fn void i32 \void:
    let source "module 0 1 2 sig pure 1 i32 i32 def 0 def 0 body return call 1 1 arg 0 body return add arg 0 i32 1"
    let program unwrap_ok p::parse 7 source
    let before unwrap ir::instruction &program 1
    let decl unwrap ir::definition &program 1
    let encoded unwrap_ok p::encode &program
    ir::free program
    let size and eq bytes::len &encoded 232 eq unwrap little::read &encoded 4 208
    let header and eq unwrap little::read &encoded 0 0x0652494E eq unwrap little::read &encoded 63 31
    let tags and eq bytes::byte_at_or &encoded 78 -1 27 eq bytes::byte_at_or &encoded 87 -1 24
    let call and eq unwrap little::read &encoded 79 1 eq unwrap little::read &encoded 83 1
    let restored unwrap_ok p::decode &encoded
    let after unwrap ir::instruction &restored 1
    let other unwrap ir::definition &restored 1
    let positions and eq after.span.file_id 7 and same_span before.span after.span same_span decl.span other.span
    let again unwrap_ok p::encode &restored
    let stable bytes::eq &encoded &again
    bytes::free again
    bytes::free encoded
    let answer run::evaluate &restored 41
    ir::free restored
    let valid and size and header and tags and call and positions stable
    if valid unwrap_ok answer -1
```

## 引数の個数、公開定義番号、真偽値と分岐

公開定義番号 1 から引数のない定義を呼ぶ。別の例では真偽値を引数と結果に使う。
最後の例では 5 個の実引数を指定し、番号 4 の仮引数を拡張タグで保存する。

neplg2:test
ret: 126
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/module" as ir
#import "compiler/ir/module/interpreter" as run
#import "alloc/io/bytebuf" as bytes
#import "core/math/i32" as *
#import "core/result" as *

fn roundtrip %impure fn str impure fn i32 i32 \source\input:
    let program unwrap_ok p::parse 3 source
    let data unwrap_ok p::encode &program
    ir::free program
    let restored unwrap_ok p::decode &data
    bytes::free data
    let result run::evaluate &restored input
    ir::free restored
    unwrap_ok result

fn main %impure fn void i32 \void:
    let zero roundtrip "module 1 2 2 sig pure 0 i32 sig pure 1 i32 i32 def 0 def 1 body return i32 7 body return add call 0 0 arg 0" 35
    let choice roundtrip "module 0 2 2 sig pure 1 i32 i32 sig pure 1 bool bool def 0 def 1 body return if call 1 1 true yield arg 0 yield i32 0 body return if arg 0 yield true yield false" 42
    let wide roundtrip "module 0 2 2 sig pure 1 i32 i32 sig pure 5 i32 i32 i32 i32 i32 i32 def 0 def 1 body return call 1 5 i32 1 i32 2 i32 3 i32 4 arg 0 body return arg 4" 42
    add zero add choice wide
```

## 入れ子の式と正準形

`return i32 42` を 6 バイトの語列として直接記録する。入力の位置表は `return`、`i32` の順である。
復元した命令列は評価順となり、定数の位置を先に取得できる。
再符号化すると `let 0 i32 42 return ref 0` の 16 バイトとなり、以降の符号化で同じバイト列を得る。
予約タグ、即値が不足する `call`、短い表現を使える引数番号にはそれぞれ誤りの位置を要求する。

neplg2:test
ret: 42
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/prefix/module" as { PrefixModuleError, PrefixIrError }
#import "compiler/ir/module" as ir
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/binary/io" as io
#import "alloc/io/bytebuilder" as { byte_builder_with_capacity }
#import "alloc/io/bytebuf" as bytes
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/option" as *
#import "core/result" as *

fn sample %fn i32 fn i32 ByteBuf \tag\value:
    let buffer unwrap_ok byte_builder_with_capacity 85
    let out:
        io::begin buffer
        |> io::word 0x0652494E
        |> io::word 61
        |> io::word 0
        |> io::word 1
        |> io::word 1
        |> io::byte 0
        |> io::word 1
        |> io::byte 0
        |> io::byte 0
        |> io::word 0
        |> io::word 4
        |> io::word 1
        |> io::word 2
        |> io::word 2
        |> io::word 6
        |> io::byte 10
        |> io::byte tag
        |> io::word value
        |> io::word 5
        |> io::word 10
        |> io::word 16
        |> io::word 5
        |> io::word 17
        |> io::word 23
    unwrap_ok io::finish out 85

fn reject %impure fn i32 impure fn i32 i32 \tag\value:
    let data sample tag value
    let result p::decode &data
    bytes::free data
    match result:
        Result::Ok program:
            ir::free program
            -2
        Result::Err reason:
            match reason:
                PrefixModuleError::Prefix error:
                    match error:
                        PrefixIrError::Malformed offset: offset
                        _: -1
                _: -1

fn main %impure fn void i32 \void:
    let data sample 1 42
    let program unwrap_ok p::decode &data
    bytes::free data
    let first unwrap ir::instruction &program 0
    let last unwrap ir::instruction &program 1
    let constant and eq first.span.file_id 5 and eq first.span.start 17 eq first.span.end 23
    let result and eq last.span.file_id 5 and eq last.span.start 10 eq last.span.end 16
    let canonical unwrap_ok p::encode &program
    ir::free program
    let restored unwrap_ok p::decode &canonical
    let again unwrap_ok p::encode &restored
    let stable and eq bytes::len &canonical 95 bytes::eq &canonical &again
    bytes::free again
    bytes::free canonical
    let answer run::evaluate &restored 0
    ir::free restored
    let invalid and eq reject 14 0 52 and eq reject 27 0 52 eq reject 28 3 53
    let valid and constant and result and stable invalid
    if valid unwrap_ok answer -1
```

## 旧版との区別

第 4 版の直線的な関数と第 5 版の分岐を持つ関数は単一関数用の入口で復元する。
第 6 版で任意の定義位置を持つ場合は、定義が一つでもモジュールとして扱う。単一関数としても扱える範囲は[真偽値リテラルの検査](ir_prefix_bool.n.md)に示す。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/prefix" as single
#import "compiler/ir/model" as { IrSignature }
#import "compiler/ir/verify" as f
#import "compiler/ir/module" as ir
#import "alloc/io/bytebuf" as bytes
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *

fn previous %impure fn str impure fn i32 bool \source\version:
    let function unwrap_ok single::parse IrSignature 1 0 source
    let data unwrap_ok single::encode &function
    f::free function
    let marker eq bytes::byte_at_or &data 3 -1 version
    let restored unwrap_ok single::decode &data
    f::free restored
    let result p::decode &data
    bytes::free data
    match result:
        Result::Ok program:
            ir::free program
            false
        Result::Err _: marker

fn main %impure fn void i32 \void:
    let linear previous "return arg 0" 4
    let branch previous "return if eq arg 0 i32 0 yield i32 1 yield arg 0" 5
    let program unwrap_ok p::parse 3 "module 0 1 1 sig pure 1 i32 i32 def 0 body return arg 0"
    let data unwrap_ok p::encode &program
    ir::free program
    let marker eq bytes::byte_at_or &data 3 -1 6
    let result single::decode &data
    bytes::free data
    match result:
        Result::Ok function:
            f::free function
            0
        Result::Err _: if and linear and branch marker 1 0
```

## ファイルの破損と呼び出し先の誤り

実引数のない `call` を位置 52 に置き、呼び出し元の位置をファイル 5 の 17 から 23 とする。
存在しない定義番号は元のソース位置、負の番号と過大な件数はバイナリ上の該当フィールドで報告する。
検査値だけを変更したときには、呼び出しの検査に進む前に検査値の不一致を報告する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/prefix/module" as { PrefixModuleError, PrefixIrError }
#import "compiler/ir/model" as { IrModuleErrorKind }
#import "compiler/ir/module" as ir
#import "compiler/ir/binary/io" as io
#import "alloc/io/bytebuilder" as builder
#import "alloc/io/bytebuf" as bytes
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/math/i32" as *
#import "core/math/bool" as *
#import "core/result" as *

fn sample %fn i32 fn i32 fn i32 ByteBuf \definitions\target\argc:
    let buffer unwrap_ok builder::byte_builder_with_capacity 89
    let out:
        io::begin buffer
        |> io::word 0x0652494E
        |> io::word 65
        |> io::word 0
        |> io::word 1
        |> io::word definitions
        |> io::byte 0
        |> io::word 1
        |> io::byte 0
        |> io::byte 0
        |> io::word 0
        |> io::word 4
        |> io::word 1
        |> io::word 2
        |> io::word 2
        |> io::word 10
        |> io::byte 10
        |> io::byte 27
        |> io::word target
        |> io::word argc
        |> io::word 5
        |> io::word 10
        |> io::word 16
        |> io::word 5
        |> io::word 17
        |> io::word 23
    unwrap_ok io::finish out 89

fn changed %fn ByteBuf ByteBuf \data:
    let buffer unwrap_ok builder::byte_builder_with_capacity 89
    let head unwrap_ok builder::push_slice buffer &data 0 88
    let last bytes::byte_at_or &data 88 -1
    bytes::free data
    let value if eq last 0 1 0
    unwrap_ok builder::finish unwrap_ok builder::push head value

fn reject %impure fn ByteBuf i32 \data:
    let result p::decode &data
    bytes::free data
    match result:
        Result::Ok program:
            ir::free program
            -1
        Result::Err reason:
            match reason:
                PrefixModuleError::Prefix error:
                    match error:
                        PrefixIrError::Malformed offset: offset
                        PrefixIrError::Checksum: -2
                        _: -1
                PrefixModuleError::Verification error:
                    match error.kind:
                        IrModuleErrorKind::UnknownFunction id:
                            let source and eq error.span.file_id 5 and eq error.span.start 17 eq error.span.end 23
                            let point and eq id.index 1 and eq error.function.index 0 eq error.index 0
                            if and source point -3 -1
                        _: -1
                _: -1

fn main %impure fn void i32 \void:
    let missing eq reject sample 1 1 0 -3
    let damaged eq reject changed sample 1 1 0 -2
    let negative eq reject sample 1 -1 0 53
    let definitions eq reject sample 2147483647 1 0 16
    let arguments eq reject sample 1 1 2147483647 57
    if and missing and damaged and negative and definitions arguments 1 0
```
