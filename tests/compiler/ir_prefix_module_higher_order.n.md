# 共通 IR の前置記法と NIR 第 7 版拡張案

## 関数を返す関数と関数引数

定義 1 は定義 3 の関数値を返す。定義 2 は関数値と整数を受け取り、署名 0 で間接呼び出しを行う。
定義 0 は定義 1 の結果と入力を定義 2 に渡す。テキストを正規化して再解析した場合と、
バイナリから復元した場合の結果を、最初に検査したモジュールの実行結果と照合する。
関数型、関数値、間接呼び出しの即値と前置順を、署名と本体の配置から求めた位置で検査する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/prefix/module/v6" as v6
#import "compiler/ir/prefix/module" as { PrefixModuleError, PrefixIrError }
#import "compiler/ir/module" as ir
#import "compiler/ir/module/interpreter" as run
#import "alloc/io/bytebuf" as bytes
#import "alloc/io/endian/little" as little
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let source "module 0 3 4 sig pure 1 i32 i32 sig pure 0 fn 0 sig pure 2 fn 0 i32 i32 def 0 def 1 def 2 def 0 body return call 2 2 call 1 0 arg 0 body return function 3 body return call_indirect 0 1 arg 0 arg 1 body return add arg 0 i32 1"
    let canonical "module 0 3 4 sig pure 1 i32 i32 sig pure 0 fn 0 sig pure 2 fn 0 i32 i32 def 0 def 1 def 2 def 0 body let 0 call 1 0 let 1 arg 0 let 2 call 2 2 ref 0 ref 1 return ref 2 body let 0 function 3 return ref 0 body let 0 arg 0 let 1 arg 1 let 2 call_indirect 0 1 ref 0 ref 1 return ref 2 body let 0 arg 0 let 1 i32 1 let 2 add ref 0 ref 1 return ref 2"
    let program unwrap_ok p::parse 11 source
    let expected unwrap_ok run::evaluate &program 41
    let text unwrap_ok p::format &program
    let data unwrap_ok p::encode &program
    ir::free program
    assert_eq 42 expected
    assert bytes::eq &text canonical
    bytes::free text
    let parsed unwrap_ok p::parse 12 canonical
    let value unwrap_ok run::evaluate &parsed 41
    ir::free parsed
    assert_eq expected value
    assert_eq 463 bytes::len &data
    assert_eq 0x0752494E unwrap little::read &data 0
    assert_eq 439 unwrap little::read &data 4
    assert_eq 2 bytes::byte_at_or &data 32 -1
    assert_eq 0 unwrap little::read &data 33
    assert_eq 2 bytes::byte_at_or &data 42 -1
    assert_eq 0 unwrap little::read &data 43
    assert_eq 31 bytes::byte_at_or &data 232 -1
    assert_eq 3 unwrap little::read &data 233
    assert_eq 32 bytes::byte_at_or &data 292 -1
    assert_eq 0 unwrap little::read &data 293
    assert_eq 1 unwrap little::read &data 297
    assert_eq 24 bytes::byte_at_or &data 301 -1
    assert_eq 0 unwrap little::read &data 302
    assert_eq 24 bytes::byte_at_or &data 306 -1
    assert_eq 1 unwrap little::read &data 307
    match unwrap_err v6::decode &data:
        PrefixModuleError::Prefix reason:
            match reason:
                PrefixIrError::Malformed pos: assert_eq 0 pos
                _: test_fail "第 6 版の読み取りでの版番号"
        _: test_fail "第 6 版の読み取り範囲"
    let restored unwrap_ok p::decode &data
    let again unwrap_ok p::encode &restored
    assert bytes::eq &data &again
    bytes::free data
    bytes::free again
    let application unwrap ir::instruction &restored 8
    assert_eq 11 application.span.file_id
    assert_eq 167 application.span.start
    assert_eq 184 application.span.end
    let output unwrap_ok p::format &restored
    let actual unwrap_ok run::evaluate &restored 41
    ir::free restored
    assert bytes::eq &output canonical
    bytes::free output
    assert_eq expected actual
    0
```

## 呼び出し先の分岐と入れ子の実引数

条件に従って減算または加算を選ぶ。第 2 引数は実引数のない間接呼び出しの結果である。
外側の呼び出し先と第 1 引数は、内側の呼び出しが完了するまで保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "alloc/io/bytebuf" as bytes
#import "core/result" as *
#import "core/test" as *

fn check %impure fn &IrModule unit \program:
    assert_eq 2 ir::argument_count program
    assert_eq 42 unwrap_ok run::evaluate program 50
    assert_eq 41 unwrap_ok run::evaluate program 33

fn main %impure fn void i32 \void:
    let source "module 0 3 4 sig pure 1 i32 i32 sig pure 2 i32 i32 i32 sig pure 0 i32 def 0 def 1 def 1 def 2 body return call_indirect 1 2 if eq arg 0 i32 50 yield function 1 yield function 2 arg 0 call_indirect 2 0 function 3 body return sub arg 0 arg 1 body return add arg 0 arg 1 body return i32 8"
    let program unwrap_ok p::parse 4 source
    check &program
    let data unwrap_ok p::encode &program
    ir::free program
    let restored unwrap_ok p::decode &data
    bytes::free data
    check &restored
    ir::free restored
    0
```

## 間接呼び出しの評価順と最初の停止位置

定義 2 は入力で 1 を割ってから、減算を行う定義 1 の関数値を返す。
二つの実引数では、入力を 2 と 4 で割った整数の商をそれぞれ除数に使う。
入力が 0 なら関数を得る式、1 なら第 1 実引数、2 なら第 2 実引数で最初のゼロ除算が起こる。
入力が 4 のときは 50 から 8 を引く。二つの実引数の順序を入れ替えると結果が変わる。

バイナリから復元した診断は元の入力を指す。正規化したテキストを再解析した診断は、
新しい入力にある同じ除算を指す。どちらも関数番号と関数内の命令番号は変わらない。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/module/interpreter" as { IrModuleRuntimeErrorKind }
#import "compiler/ir/interpreter" as { IrRuntimeErrorKind }
#import "alloc/io/bytebuf" as bytes
#import "core/math/i32/arith" as *
#import "core/result" as *
#import "core/test" as *

fn trap %impure fn &IrModule impure fn i32 impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit \program\input\definition\index\file\start:
    let error unwrap_err run::evaluate program input
    assert_eq definition error.function.index
    assert_eq index error.index
    assert_eq file error.span.file_id
    assert_eq start error.span.start
    assert_eq add start 5 error.span.end
    match error.kind:
        IrModuleRuntimeErrorKind::Runtime reason:
            match reason:
                IrRuntimeErrorKind::DivisionByZero: unit
                _: test_fail "ゼロ除算の診断"
        _: test_fail "算術演算の停止"

fn check %impure fn &IrModule impure fn i32 impure fn i32 impure fn i32 impure fn i32 unit \program\file\target\left\right:
    trap program 0 2 2 file target
    trap program 1 0 6 file left
    trap program 2 0 11 file right
    assert_eq 42 unwrap_ok run::evaluate program 4

fn main %impure fn void i32 \void:
    let source "module 0 3 3 sig pure 1 i32 i32 sig pure 2 i32 i32 i32 sig pure 1 i32 fn 1 def 0 def 1 def 2 body return call_indirect 1 2 call 2 1 arg 0 div_s i32 100 div_s arg 0 i32 2 div_s i32 8 div_s arg 0 i32 4 body return sub arg 0 arg 1 body let 2 div_s i32 1 arg 0 return function 1"
    let program unwrap_ok p::parse 11 source
    check &program 11 239 138 170
    let text unwrap_ok bytes::from_utf8 unwrap_ok p::format &program
    let data unwrap_ok p::encode &program
    ir::free program
    let parsed unwrap_ok p::parse 12 text
    check &parsed 12 461 199 285
    ir::free parsed
    assert_eq 7 bytes::byte_at_or &data 3 -1
    let restored unwrap_ok p::decode &data
    bytes::free data
    check &restored 11 239 138 170
    ir::free restored
    0
```

## 関数値の型と effect の検査

署名の参照先は先に定義した署名に限る。公開定義の引数には関数値を渡せない。
間接呼び出しでは署名番号の同一性、純粋性、実引数数を照合する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/prefix/module" as { PrefixModuleError, PrefixIrError }
#import "compiler/ir/model" as { IrType, IrModuleErrorKind }
#import "core/result" as *
#import "core/test" as *

fn main %impure fn void i32 \void:
    let same "module 0 2 2 sig pure 1 i32 i32 sig pure 1 i32 i32 def 0 def 0 body return call_indirect 1 1 function 1 arg 0 body return arg 0"
    match unwrap_err p::parse 3 same:
        PrefixModuleError::Verification error:
            assert_eq 0 error.function.index
            assert_eq 2 error.index
            match error.kind:
                IrModuleErrorKind::TypeMismatch cause:
                    assert_eq 0 cause.operand.index
                    match cause.expected:
                        IrType::Function id: assert_eq 1 id.index
                        _: test_fail "要求した関数型"
                    match cause.actual:
                        IrType::Function id: assert_eq 0 id.index
                        _: test_fail "関数値の型"
                _: test_fail "同形の別署名"
        _: test_fail "署名番号の不一致"
    let effect "module 0 2 2 sig pure 1 i32 i32 sig impure 1 i32 i32 def 0 def 1 body return call_indirect 1 1 function 1 arg 0 body return arg 0"
    match unwrap_err p::parse 3 effect:
        PrefixModuleError::Verification error:
            match error.kind:
                IrModuleErrorKind::ImpureCall id: assert_eq 1 id.index
                _: test_fail "間接呼び出しの effect"
        _: test_fail "純粋な関数からの呼び出し"
    let recursive "module 0 1 1 sig pure 0 fn 0 def 0 body return function 0"
    match unwrap_err p::parse 3 recursive:
        PrefixModuleError::Verification error:
            match error.kind:
                IrModuleErrorKind::UnknownSignature id: assert_eq 0 id.index
                _: test_fail "同じ署名への参照"
        _: test_fail "関数型の宣言順"
    let external "module 0 2 1 sig pure 0 i32 sig pure 1 fn 0 i32 def 1 body return i32 1"
    match unwrap_err p::parse 3 external:
        PrefixModuleError::Verification error:
            match error.kind:
                IrModuleErrorKind::InvalidEntry id: assert_eq 0 id.index
                _: test_fail "公開定義の関数型引数"
        _: test_fail "公開定義の検査"
    let arity "module 0 1 1 sig pure 1 i32 i32 def 0 body return call_indirect 0 0 function 0"
    match unwrap_err p::parse 3 arity:
        PrefixModuleError::Verification error:
            match error.kind:
                IrModuleErrorKind::ArgumentCount count: assert_eq 0 count
                _: test_fail "実引数の個数"
        _: test_fail "間接呼び出しの引数検査"
    let missing "module 0 1 1 sig pure 0 i32 def 0 body return call_indirect 0 0"
    match unwrap_err p::parse 3 missing:
        PrefixModuleError::Prefix cause:
            match cause:
                PrefixIrError::Truncated at:
                    assert_eq 3 at.file_id
                    assert_eq 63 at.start
                    assert_eq at.start at.end
                _: test_fail "実引数なしの呼び出しでの関数値の欠落"
        _: test_fail "最初の子の欠落"
    0
```

## 検査値が一致する不正なバイナリ

1 バイトを変更した後に検査値を計算する。形式上の誤りにはバイナリの位置を要求する。
定義や署名の不整合には元の関数番号と命令位置を要求する。署名 0 の effect が変わると、
その関数値を受け取る定義 2 の間接呼び出しで不一致となる。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as { IrModuleErrorKind }
#import "compiler/ir/module" as ir
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/prefix/module" as { PrefixModuleError, PrefixIrError }
#import "compiler/ir/binary/io" as io
#import "alloc/io/bytebuilder" as builder
#import "alloc/io/bytebuf" as bytes
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/math/i32" as *
#import "core/result" as *
#import "core/test" as *

fn encoded %impure fn str ByteBuf \source:
    let program unwrap_ok p::parse 11 source
    let data unwrap_ok p::encode &program
    ir::free program
    data

fn changed %impure fn &ByteBuf impure fn i32 impure fn i32 PrefixModuleError \source\offset\replacement:
    let size bytes::len source
    let mut out io::begin unwrap_ok builder::byte_builder_with_capacity size
    let mut i 0
    while lt i sub size 4:
        do:
            let value if eq i offset replacement bytes::byte_at_or source i -1
            set out io::byte out value
            set i add i 1
    let data unwrap_ok io::finish out size
    let reason unwrap_err p::decode &data
    bytes::free data
    reason

fn malformed %impure fn PrefixModuleError impure fn i32 unit \reason\position:
    match reason:
        PrefixModuleError::Prefix cause:
            match cause:
                PrefixIrError::Malformed pos: assert_eq position pos
                _: test_fail "バイナリの該当位置"
        _: test_fail "形式の検査"

fn main %impure fn void i32 \void:
    let plain encoded "module 0 1 1 sig pure 1 i32 i32 def 0 body return arg 0"
    assert_eq 6 bytes::byte_at_or &plain 3 -1
    malformed changed &plain 3 7 0
    bytes::free plain
    let functions encoded "module 0 1 2 sig pure 1 i32 i32 def 0 def 0 body return call_indirect 0 1 function 1 arg 0 body return arg 0"
    assert_eq 7 bytes::byte_at_or &functions 3 -1
    malformed changed &functions 3 6 72
    bytes::free functions
    let data encoded "module 0 3 4 sig pure 1 i32 i32 sig pure 0 fn 0 sig pure 2 fn 0 i32 i32 def 0 def 1 def 2 def 0 body return call 2 2 call 1 0 arg 0 body return function 3 body return call_indirect 0 1 arg 0 arg 1 body return add arg 0 i32 1"
    malformed changed &data 3 6 32
    malformed changed &data 32 3 32
    malformed changed &data 36 128 33
    malformed changed &data 236 128 233
    malformed changed &data 296 128 293
    malformed changed &data 300 127 297
    malformed changed &data 292 33 292
    match changed &data 233 4:
        PrefixModuleError::Verification error:
            assert_eq 1 error.function.index
            assert_eq 0 error.index
            match error.kind:
                IrModuleErrorKind::UnknownFunction id: assert_eq 4 id.index
                _: test_fail "存在しない定義番号"
        _: test_fail "関数値の参照先"
    match changed &data 293 1:
        PrefixModuleError::Verification error:
            assert_eq 2 error.function.index
            assert_eq 2 error.index
            match error.kind:
                IrModuleErrorKind::TypeMismatch cause: assert_eq 0 cause.operand.index
                _: test_fail "間接呼び出しの署名番号"
        _: test_fail "復元した関数型"
    match changed &data 20 1:
        PrefixModuleError::Verification error:
            assert_eq 2 error.function.index
            assert_eq 2 error.index
            assert_eq 11 error.span.file_id
            assert_eq 167 error.span.start
            assert_eq 184 error.span.end
            match error.kind:
                IrModuleErrorKind::ImpureCall id: assert_eq 0 id.index
                _: test_fail "依存する関数型の effect"
        _: test_fail "復元した間接呼び出し"
    bytes::free data
    0
```
