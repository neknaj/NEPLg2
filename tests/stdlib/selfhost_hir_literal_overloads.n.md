# セルフホスト版 HIR のリテラル

## 第 3 引数の型で格納形式を選択し、検査済みの型 ID とソース範囲を保持する

文字 `𠮷` の Unicode スカラー値は 134071 である。整数 134071 と文字 `𠮷` は
同じ `I32Literal` に格納され、式の型 ID で区別できる。

neplg2:test
ret: 5
```neplg2
#entry main
#target core
#no_prelude
#import "core/math" as *
#import "core/test" as *
#import "core/traits/eq" as *
#import "neplg2/core/hir/hir" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/ty/ty/id" as *

fn checked_payload %fn SelfhostTypeId fn SelfhostSourceSpan fn SelfhostHirExpr SelfhostHirExprPayload \ty\span\expr:
    assert_eq ty expr.ty
    assert_eq span expr.span
    expr.payload

fn main %fn void i32 \void:
    let int_ty selfhost_type_id_new 11
    let char_ty selfhost_type_id_new 12
    let bool_ty selfhost_type_id_new 13
    let float_ty selfhost_type_id_new 14
    let text_ty selfhost_type_id_new 15
    let digits source_span_new_unchecked 7 0 6
    let letter source_span_new_unchecked 7 7 13
    let truth source_span_new_unchecked 7 14 18
    let decimal source_span_new_unchecked 7 19 23
    let text source_span_new_unchecked 7 24 31
    let integer literal int_ty digits 134071
    let character literal char_ty letter %char '𠮷'
    match checked_payload int_ty digits integer:
        SelfhostHirExprPayload::I32Literal value:
            assert_eq 134071 value
        _:
            assert false
    match checked_payload char_ty letter character:
        SelfhostHirExprPayload::I32Literal value:
            assert_eq 134071 value
        _:
            assert false
    match checked_payload bool_ty truth literal bool_ty truth true:
        SelfhostHirExprPayload::BoolLiteral value:
            assert value
        _:
            assert false
    match checked_payload float_ty decimal literal float_ty decimal 1.25:
        SelfhostHirExprPayload::F32Literal value:
            assert_eq 1.25 value
        _:
            assert false
    match checked_payload text_ty text literal text_ty text "日\n":
        SelfhostHirExprPayload::StrLiteral value:
            assert_eq "日\n" value
        _:
            assert false
    5
```
