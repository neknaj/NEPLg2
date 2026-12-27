# NEPL の関数から共通 IR を生成する

セルフホスト版で名前と型を解決し、共通 IR の検証を通過した命令列を実行する。命令と診断のバイト範囲は入力ソース上で照合する。

## 式、算術演算、同名の宣言と未対応入力

`transform` は 1 個の整数を受け取り、3 倍してから 1 を加える。パイプは左辺を第 1 引数に渡す。仮引数が `add` という名前でも、値の参照に加算命令は生じない。

算術関数が未解決の場合はその名前、対象外の宣言には `fn`、戻り値を捨てる式には `;`、整数の基数に合わない桁にはその桁を示すことを確認する。関数の前に日本語の文書を置き、UTF-8 のバイト範囲を検査する。

neplg2:test
ret: 1
```neplg2
#entry main
#target core
#indent 4
#no_prelude
#import "compiler/ir/model" as *
#import "compiler/ir/verify" as *
#import "compiler/ir/interpreter" as *
#import "neplg2/core/lower/ir" as *
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/str" as text

fn spelling %fn str fn IrSpan fn str bool \source\span\expected:
    and (eq span.file_id 17) (text::range_eq source span.start span.end expected)

fn sample %impure fn void bool \void:
    let source "//: 日本語の文書\n#entry transform\n#target core\n#import \"core/math/i32\" as *\nfn transform %fn i32 i32 \\x: add mul x 3 1\n"
    match compile 17 source:
        Result::Err _: false
        Result::Ok function:
            let product unwrap get &function 2
            let sum unwrap get &function 4
            let product_ok match product.op:
                IrOp::Binary op:
                    match op.kind:
                        IrBinaryOp::Mul: spelling source product.span "mul"
                        _: false
                _: false
            let sum_ok match sum.op:
                IrOp::Binary op:
                    match op.kind:
                        IrBinaryOp::Add:
                            and (eq op.left.index 2) (spelling source sum.span "add")
                        _: false
                _: false
            let shape and (eq (len &function) 6) (and product_ok sum_ok)
            let result evaluate &function 8
            free function
            match result:
                Result::Ok value: and shape (eq value 25)
                Result::Err _: false

fn computes %impure fn str impure fn i32 impure fn i32 bool \source\input\expected:
    match compile 17 source:
        Result::Err _: false
        Result::Ok function:
            let result evaluate &function input
            free function
            match result:
                Result::Ok value: eq value expected
                Result::Err _: false

fn unresolved %fn NeplLowerErrorKind bool \kind:
    match kind:
        NeplLowerErrorKind::UnresolvedName: true
        _: false

fn unsupported %fn NeplLowerErrorKind bool \kind:
    match kind:
        NeplLowerErrorKind::UnsupportedDeclaration: true
        _: false

fn wrong_target %fn NeplLowerErrorKind bool \kind:
    match kind:
        NeplLowerErrorKind::UnsupportedTarget: true
        _: false

fn not_arithmetic %fn NeplLowerErrorKind bool \kind:
    match kind:
        NeplLowerErrorKind::UnsupportedCall: true
        _: false

fn body_error %fn NeplLowerErrorKind bool \kind:
    match kind:
        NeplLowerErrorKind::UnsupportedBody: true
        _: false

fn unknown_import %fn NeplLowerErrorKind bool \kind:
    match kind:
        NeplLowerErrorKind::UnsupportedImport: true
        _: false

fn call_error %fn NeplLowerErrorKind bool \kind:
    match kind:
        NeplLowerErrorKind::Call _: true
        _: false

fn rejects %impure fn str impure fn str impure fn fn NeplLowerErrorKind bool bool \source\marked\accept:
    match compile 17 source:
        Result::Ok function:
            free function
            false
        Result::Err error:
            and (accept error.kind) (spelling source error.span marked)

fn main %impure fn void i32 \void:
    let nested sample
    let pipe computes "#entry f\n#target core\n#import \"core/math\" as *\nfn f %fn i32 i32 \\x: x |> mul 4 |> sub 7\n" 8 25
    let shadow computes "#entry f\n#target core\n#import \"core/math/i32\" as *\nfn f %fn i32 i32 \\add: add\n" -11 -11
    let constant computes "#entry f\n#target core\nfn f %fn i32 i32 \\x: -2147483648\n" 1 -2147483648
    let signed computes "#entry f\n#target core\n#import \"core/math/i32\" as *\nfn f %fn i32 i32 \\x: rem_s div_s x 3 5\n" -38 -2
    let missing rejects "#entry f\n#target core\nfn f %fn i32 i32 \\x: add x 1\n" "add" @unresolved
    let other rejects "#entry f\n#target core\nfn f %fn i32 i32 \\x: add x 1\nfn add %fn i32 fn i32 i32 \\a\\b: a\n" "fn" @unsupported
    let recursive rejects "#entry add\n#target core\nfn add %fn i32 i32 \\x: add x\n" "add" @not_arithmetic
    let target rejects "#entry f\n#target std\nfn f %fn i32 i32 \\x: x\n" "#target std" @wrong_target
    let skipped rejects "#entry f\n#target core\nfn f %fn i32 i32 \\x: x\nextra\n" "extra" @body_error
    let discarded rejects "#entry f\n#target core\nfn f %fn i32 i32 \\x: x;\n" ";" @body_error
    let alias rejects "#entry f\n#target core\n#import \"core/math\" as m\nfn f %fn i32 i32 \\x: add x 1\n" "#import \"core/math\" as m" @unknown_import
    let digit rejects "#entry f\n#target core\nfn f %fn i32 i32 \\x: 0b102\n" "2" @call_error
    let values and nested and pipe and shadow and constant signed
    let errors and missing and other and recursive target
    let limits and skipped and discarded and alias digit
    if (and values (and errors limits)) 1 0
```
