# NIR 第 6 版と第 7 版拡張案の関数と署名

## 関数値を生成する定義と間接呼び出し

定義 1 は定義 0 の関数値を生成し、引数を渡して間接呼び出しを行う。
関数値の生成位置は命令表の先頭から数えると 3、定義 1 の本体内では 1 である。
第 6 版の保存時には、公開する定義によらず、関数値を生成する命令の位置を報告する。
保存に失敗した後も元のモジュールは評価できる。自動選択では第 7 版を使い、参照先と位置を保持する。

署名 0 と 1 は引数型、結果型、effect が同一である。
間接呼び出しで異なる署名番号を要求すると、モジュールの検査で呼び出し位置を報告する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module" as { IrModule }
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/prefix/module" as { PrefixModuleError }
#import "compiler/ir/prefix/module/v6" as v6
#import "alloc/collections/vec" as v
#import "alloc/io/bytebuf" as bytes
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn sample %impure fn i32 impure fn i32 Result IrModule IrModuleError \entry\signature:
    let span IrSpan 9 30 70
    let parameters unwrap_ok v::filled 1 IrType::I32
    let signatures unwrap_ok v::filled 2 IrFunctionType IrRange 0 1 IrType::I32 true
    let definitions unwrap_ok v::filled 2 IrDefinition IrSignatureId 0 IrRange 0 2 span
    v::replace &definitions 1 IrDefinition IrSignatureId 0 IrRange 2 4 span
    let arguments unwrap_ok v::filled 1 IrValueId 0
    let target IrCallee::Indirect IrValueId 1
    let call IrCall target IrSignatureId signature IrRange 0 1
    let input IrInstruction IrOp::Input 0 span
    let code unwrap_ok v::push v::empty input
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 0 span
    let code unwrap_ok v::push code input
    let code unwrap_ok v::push code IrInstruction IrOp::Function IrFunctionId 0 IrSpan 9 41 44
    let code unwrap_ok v::push code IrInstruction IrOp::Call call IrSpan 9 50 54
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 2 span
    ir::verify parameters signatures definitions code arguments IrFunctionId entry

fn unsupported %impure fn PrefixModuleError unit \error:
    match error:
        PrefixModuleError::UnsupportedInstruction point:
            assert_eq 1 point.function.index
            assert_eq 1 point.index
            assert_eq 9 point.span.file_id
            assert_eq 41 point.span.start
            assert_eq 44 point.span.end
        _: test_fail "関数値を生成する命令の位置"

fn check %impure fn i32 unit \entry:
    let program unwrap_ok sample entry 0
    unsupported unwrap_err v6::format &program
    unsupported unwrap_err v6::encode &program
    let answer unwrap_ok run::evaluate &program 42
    let data unwrap_ok p::encode &program
    ir::free program
    assert_eq 42 answer
    assert_eq 7 bytes::byte_at_or &data 3 -1
    let restored unwrap_ok p::decode &data
    bytes::free data
    let reference unwrap ir::instruction &restored 3
    let application unwrap ir::instruction &restored 4
    assert_eq 41 reference.span.start
    assert_eq 44 reference.span.end
    assert_eq 9 application.span.file_id
    assert_eq 50 application.span.start
    assert_eq 54 application.span.end
    match reference.op:
        IrOp::Function id: assert_eq 0 id.index
        _: test_fail "復元した関数値"
    match application.op:
        IrOp::Call call:
            assert_eq 0 call.signature.index
            assert_eq 1 call.arguments.count
            match call.target:
                IrCallee::Indirect id: assert_eq 1 id.index
                _: test_fail "復元した呼び出し先の値番号"
        _: test_fail "復元した間接呼び出し"
    let value unwrap_ok run::evaluate &restored 42
    ir::free restored
    assert_eq answer value

fn main %impure fn void i32 \void:
    check 1
    check 0
    let error unwrap_err sample 1 1
    assert_eq 1 error.function.index
    assert_eq 2 error.index
    assert_eq 9 error.span.file_id
    assert_eq 50 error.span.start
    assert_eq 54 error.span.end
    match error.kind:
        IrModuleErrorKind::TypeMismatch _: unit
        _: test_fail "間接呼び出しで要求した署名番号"
    0
```

## 未使用の署名に含まれる関数型

公開定義は整数を受け取り、その値を返す。定義から参照されない署名 1 の仮引数型か結果型が
署名 0 を参照する関数型の場合、第 6 版の出力は署名 1 を報告する。第 7 版では未使用の署名も保持する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/module" as ir
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/prefix/module" as { PrefixModuleError }
#import "compiler/ir/prefix/module/v6" as v6
#import "alloc/collections/vec" as v
#import "alloc/io/bytebuf" as bytes
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn unsupported %impure fn PrefixModuleError unit \error:
    match error:
        PrefixModuleError::UnsupportedType id: assert_eq 1 id.index
        _: test_fail "関数型を含む署名の番号"

fn check %impure fn IrType impure fn IrType unit \parameter\result:
    let span IrSpan 4 1 5
    let parameters unwrap_ok v::filled 2 IrType::I32
    v::replace &parameters 1 parameter
    let signatures unwrap_ok v::filled 2 IrFunctionType IrRange 0 1 IrType::I32 true
    v::replace &signatures 1 IrFunctionType IrRange 1 1 result true
    let definitions unwrap_ok v::filled 1 IrDefinition IrSignatureId 0 IrRange 0 2 span
    let code unwrap_ok v::push v::empty IrInstruction IrOp::Input 0 span
    let code unwrap_ok v::push code IrInstruction IrOp::Return IrValueId 0 span
    let program unwrap_ok ir::verify parameters signatures definitions code v::empty IrFunctionId 0
    unsupported unwrap_err v6::format &program
    unsupported unwrap_err v6::encode &program
    let answer unwrap_ok run::evaluate &program 42
    let data unwrap_ok p::encode &program
    let source unwrap_ok p::format &program
    ir::free program
    assert_eq 42 answer
    assert_eq 7 bytes::byte_at_or &data 3 -1
    let restored unwrap_ok p::decode &data
    let again unwrap_ok p::encode &restored
    let text unwrap_ok p::format &restored
    assert_eq 2 ir::signature_count &restored
    let signature unwrap ir::signature &restored 1
    assert_eq 1 signature.parameters.count
    ir::free restored
    assert bytes::eq &data &again
    assert bytes::eq &source &text
    bytes::free data
    bytes::free again
    bytes::free source
    bytes::free text

fn main %impure fn void i32 \void:
    let function IrType::Function IrSignatureId 0
    check function IrType::I32
    check IrType::I32 function
    0
```

## テキストの値番号と呼び出し先の変更

`ref 0` の位置に対応する値の束縛がなければ、定義 0 が存在しても受理しない。
後続の定義の署名を変更した場合、引数型と effect の不一致は `call` に、結果型の不一致は
その結果を使う `return` に報告する。各定義の本体は、変更後の署名に対して単独では正しい。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as { IrModuleErrorKind }
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/prefix/module" as { PrefixModuleError, PrefixIrError }
#import "core/result" as *
#import "core/test" as *

fn rejected %impure fn str impure fn i32 impure fn i32 impure fn i32 IrModuleErrorKind \source\index\start\end:
    match unwrap_err p::parse 6 source:
        PrefixModuleError::Verification error:
            assert_eq 0 error.function.index
            assert_eq index error.index
            assert_eq 6 error.span.file_id
            assert_eq start error.span.start
            assert_eq end error.span.end
            error.kind
        _:
            test_fail "変更後の署名と呼び出し元の照合"
            #intrinsic "unreachable"

fn main %impure fn void i32 \void:
    let missing "module 0 1 1 sig pure 1 i32 i32 def 0 body return ref 0"
    match unwrap_err p::parse 6 missing:
        PrefixModuleError::Prefix cause:
            match cause:
                PrefixIrError::InvalidReference at:
                    assert_eq 6 at.file_id
                    assert_eq 50 at.start
                    assert_eq 55 at.end
                _: test_fail "未定義の値番号"
        _: test_fail "値番号と定義番号の区別"
    let changed_effect "module 0 2 2 sig pure 1 i32 i32 sig impure 1 i32 i32 def 0 def 1 body return call 1 1 arg 0 body return arg 0"
    match rejected changed_effect 1 77 85:
        IrModuleErrorKind::ImpureCall id: assert_eq 1 id.index
        _: test_fail "呼び出し先の effect"
    let parameter "module 0 2 2 sig pure 1 i32 i32 sig pure 1 bool i32 def 0 def 1 body return call 1 1 arg 0 body return i32 7"
    match rejected parameter 1 76 84:
        IrModuleErrorKind::TypeMismatch _: unit
        _: test_fail "呼び出し先の仮引数型"
    let result "module 0 2 2 sig pure 1 i32 i32 sig pure 1 i32 bool def 0 def 1 body return call 1 1 arg 0 body return true"
    match rejected result 2 69 75:
        IrModuleErrorKind::TypeMismatch _: unit
        _: test_fail "呼び出し先の結果型"
    0
```

## バイナリの署名番号と依存先の再検査

署名 0 と署名 1 は同じ型の列と effect を持つ。定義 1 の署名番号だけを更新すると、
復元した直接呼び出しはその定義の現在の署名番号を参照する。
署名 1 の effect、仮引数型、結果型を一つずつ変更し、検査値を再計算する。
第 6 版で未定義の型タグはバイナリ上の該当位置で報告する。
型と effect の不一致は、保存した呼び出し元のソース位置で報告する。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as { IrOp, IrCallee, IrSpan, IrModuleErrorKind }
#import "compiler/ir/module" as ir
#import "compiler/ir/module/interpreter" as run
#import "compiler/ir/prefix/module" as p
#import "compiler/ir/prefix/module" as { PrefixModuleError, PrefixIrError }
#import "compiler/ir/binary/io" as io
#import "compiler/ir/prefix/module/v6" as v6
#import "alloc/io/bytebuilder" as builder
#import "alloc/io/bytebuf" as bytes
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/math/i32" as *
#import "core/option" as *
#import "core/result" as *
#import "core/test" as *

fn changed %fn &ByteBuf fn i32 fn i32 ByteBuf \source\offset\replacement:
    let size bytes::len source
    let mut out io::begin unwrap_ok builder::byte_builder_with_capacity size
    let mut i 0
    while lt i sub size 4:
        do:
            let value if eq i offset replacement bytes::byte_at_or source i -1
            set out io::byte out value
            set i add i 1
    unwrap_ok io::finish out size

fn restored %impure fn &ByteBuf impure fn i32 unit \source\signature:
    let legacy unwrap_ok v6::decode source
    let encoded unwrap_ok v6::encode &legacy
    ir::free legacy
    assert bytes::eq source &encoded
    bytes::free encoded
    let program unwrap_ok p::decode source
    let item unwrap ir::instruction &program 1
    match item.op:
        IrOp::Call call:
            assert_eq signature call.signature.index
            match call.target:
                IrCallee::Direct id: assert_eq 1 id.index
                _: test_fail "直接呼び出しの定義番号"
        _: test_fail "復元した呼び出し命令"
    let answer unwrap_ok run::evaluate &program 42
    let again unwrap_ok p::encode &program
    ir::free program
    assert_eq 42 answer
    assert bytes::eq source &again
    bytes::free again

fn rejected %impure fn ByteBuf impure fn i32 impure fn IrSpan IrModuleErrorKind \data\index\span:
    let reason unwrap_err p::decode &data
    bytes::free data
    match reason:
        PrefixModuleError::Verification error:
            assert_eq 0 error.function.index
            assert_eq index error.index
            assert_eq span.file_id error.span.file_id
            assert_eq span.start error.span.start
            assert_eq span.end error.span.end
            error.kind
        _:
            test_fail "保存した命令の位置"
            #intrinsic "unreachable"

fn main %impure fn void i32 \void:
    let source "module 0 2 2 sig pure 1 i32 i32 sig pure 1 i32 i32 def 0 def 1 body return call 1 1 arg 0 body return arg 0"
    let program unwrap_ok p::parse 7 source
    let call unwrap ir::instruction &program 1
    let result unwrap ir::instruction &program 2
    let data unwrap_ok p::encode &program
    ir::free program
    let redirected changed &data 50 0
    restored &redirected 0
    bytes::free redirected
    match rejected changed &data 27 1 1 call.span:
        IrModuleErrorKind::ImpureCall id: assert_eq 1 id.index
        _: test_fail "復元した呼び出し先の effect"
    match rejected changed &data 32 1 1 call.span:
        IrModuleErrorKind::TypeMismatch _: unit
        _: test_fail "復元した呼び出し先の仮引数型"
    match rejected changed &data 33 1 2 result.span:
        IrModuleErrorKind::TypeMismatch _: unit
        _: test_fail "復元した呼び出し先の結果型"
    let invalid changed &data 32 2
    let reason unwrap_err p::decode &invalid
    bytes::free invalid
    match reason:
        PrefixModuleError::Prefix cause:
            match cause:
                PrefixIrError::Malformed pos: assert_eq 32 pos
                _: test_fail "未定義の型タグの位置"
        _: test_fail "未定義の型タグ"
    restored &data 1
    bytes::free data
    0
```
