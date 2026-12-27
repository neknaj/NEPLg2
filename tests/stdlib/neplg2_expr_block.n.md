# セルフホスト版の末尾ブロック

## ブロック内の値を HIR に引き継ぐ

一つ目の式を `unit`、最後の式を整数 `42` とする。
HIR のブロックはこの順序を保持し、各値の型と使用位置を引き継ぐ。
式 ID や型情報だけを持つ引数は、独立した値として登録できない。

neplg2:test
ret: 0
```neplg2
#entry main
#target core
#indent 4
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math" as *
#import "core/option" as *
#import "core/result" as *
#import "core/traits/eq" as *
#import "neplg2/core/check/expr/argument_payload" as *
#import "neplg2/core/check/expr/checked_tree" as *
#import "neplg2/core/check/expr/checked_tree_id" as *
#import "neplg2/core/hir/hir" as *
#import "neplg2/core/infra/span" as *
#import "neplg2/core/lower/hir" as *
#import "neplg2/core/ty/ty" as *

fn value_node %fn SelfhostTypeId fn SelfhostSourceSpan fn SelfhostCheckedArgumentKind SelfhostCheckedExprNode \ty\span\kind:
    selfhost_checked_expr_node_new ty span SelfhostCheckedExprNodeKind::Value kind

fn rejected %impure fn SelfhostCheckedArgumentKind bool \kind:
    let node value_node (selfhost_type_id_new 1) (source_span_new_unchecked 3 0 1) kind
    match selfhost_checked_expr_tree_add_node selfhost_checked_expr_tree_new node:
        Result::Err error:
            match error:
                StdErrorKind::InvalidOperation: true
                _: false
        Result::Ok alloc:
            selfhost_checked_expr_tree_free into_tree alloc
            false

fn check_value %fn &SelfhostHirModule fn SelfhostHirChildRange fn i32 fn SelfhostTypeId fn SelfhostSourceSpan bool \hir\children\index\ty\span:
    match selfhost_hir_module_get_child hir children index:
        Option::None: false
        Option::Some child:
            match selfhost_hir_module_get_expr hir child:
                Option::None: false
                Option::Some expr:
                    let located and eq expr.ty ty eq expr.span span
                    match expr.payload:
                        SelfhostHirExprPayload::Unit: and located eq index 0
                        SelfhostHirExprPayload::I32Literal value: and located and eq index 1 eq value 42
                        _: false

fn main %impure fn void i32 \void:
    let unit_type selfhost_type_id_new 1
    let integer selfhost_type_id_new 2
    let first source_span_new_unchecked 3 7 11
    let last source_span_new_unchecked 3 17 19
    let span source_span_new_unchecked 3 7 19
    let a unwrap_ok selfhost_checked_expr_tree_add_node selfhost_checked_expr_tree_new value_node unit_type first SelfhostCheckedArgumentKind::UnitValue
    let aid a.expr_id
    let b unwrap_ok selfhost_checked_expr_tree_add_node (into_tree a) value_node integer last SelfhostCheckedArgumentKind::I32Literal 42
    let bid b.expr_id
    let items %Vec SelfhostCheckedExprId unwrap_ok v::push v::vec_empty aid
    let root unwrap_ok selfhost_checked_expr_tree_add_block_sequence (into_tree b) integer span (unwrap_ok v::push items bid)
    let id root.expr_id
    let tree into_tree root
    let lowered unwrap_ok selfhost_hir_lower_checked_tree_expr (unwrap_ok selfhost_hir_module_new) &tree id span
    let expr_id selfhost_hir_module_expr_alloc_expr_id &lowered
    let hir selfhost_hir_module_expr_alloc_into_module lowered
    let ok match selfhost_hir_module_get_expr &hir expr_id:
        Option::None: false
        Option::Some expr:
            match expr.payload:
                SelfhostHirExprPayload::Block children:
                    let bounds and eq expr.ty integer and eq expr.span span eq selfhost_hir_child_range_count children 2
                    and bounds and check_value &hir children 0 unit_type first check_value &hir children 1 integer last
                _: false
    selfhost_hir_module_free hir
    selfhost_checked_expr_tree_free tree
    let invalid rejected SelfhostCheckedArgumentKind::CheckedExpr aid
    if and ok and invalid rejected SelfhostCheckedArgumentKind::TypedExpression 0 1
```
