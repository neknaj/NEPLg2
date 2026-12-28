use super::*;
use crate::resource::model::{RawAddressAliasKind, ResourceMatchArm, ResourceMatchPattern};

/// 初期状態の等しさと、解析の途中で得られる別名の同一性を区別する。
/// 追跡の起点にならない二つの整数からも、異なる戻り値の候補が得られる。
#[test]
fn unmarked_parameters_share_one_traversal_but_have_distinct_return_paths() {
    let mut types = TypeCtx::new();
    let ptr = mem_ptr_type(&mut types);
    types.mark_compiler_memory_type(ptr, CompilerMemoryType::RawPointer);
    let integer = types.i32();
    let span = Span::dummy();
    let wrap = |source, target| ResourceOp::RawAddressAlias {
        source: place(source, integer),
        target: place(target, ptr).with_projection(
            PlaceProjection::Field { index: 0, offset_bytes: 0 }, integer,
        ),
        kind: RawAddressAliasKind::InternalHelper,
        span,
    };
    let select = function(
        "select",
        vec![
            local("x", integer), local("p", ptr), local("y", integer),
            local("q", ptr), local("unused", integer),
        ],
        vec![ResourceOp::Branch {
            output: place("out", ptr),
            condition: place("flag", types.bool()),
            condition_fact: None,
            then_ops: vec![wrap("x", "left")],
            then_value: place("left", ptr),
            else_ops: vec![wrap("y", "right")],
            else_value: place("right", ptr),
            span,
        }],
        ResourceTerminator::Return { value: Some(place("out", ptr)), span },
        ptr,
    );
    let mut marked = Vec::new();
    let mut shared = Vec::new();
    for_each_raw_alias_seed(&select, &types, |seed, parameters| {
        if let Some(seed) = seed {
            assert_eq!(parameters.len(), 1);
            assert_eq!(seed, &select.params[parameters[0]].place);
            marked.push(parameters[0]);
        } else {
            shared.push(parameters.to_vec());
        }
    });
    assert_eq!(marked, vec![1, 3]);
    assert_eq!(shared, vec![vec![0, 2, 4]]);
    let module = ResourceModule { functions: vec![select], entry: None, string_literals: vec![] };
    let summaries = compute_raw_cell_address_return_summaries(&module, &types);
    let aliases = &summary(&summaries, "select").aliases;
    assert_eq!(aliases.len(), 2);
    for (alias, index) in aliases.iter().zip([0, 2]) {
        assert!(alias.conditional);
        assert_eq!(alias.parameter_index, index);
        assert!(alias.parameter_projection.is_empty());
        assert_eq!(alias.return_projection, vec![
            PlaceProjection::Field { index: 0, offset_bytes: 0 },
        ]);
    }
}

/// ループ条件で確定した対応は、通常復帰する match の経路すべてに伝わる。
#[test]
fn only_returning_match_paths_share_the_loop_condition_state() {
    let mut types = TypeCtx::new();
    let ptr = mem_ptr_type(&mut types);
    types.mark_compiler_memory_type(ptr, CompilerMemoryType::RawPointer);
    let span = Span::dummy();
    let arm = |pattern, value| ResourceMatchArm {
        pattern, value, bind_local: None, bind_source_name: None, bind_mode: None,
        ops: vec![], span,
    };
    for returned_first in [false, true] {
        let mut arms = vec![
            arm(ResourceMatchPattern::BoolLiteral(true), place("saved", ptr)),
            arm(ResourceMatchPattern::BoolLiteral(false), place("trap", types.never())),
        ];
        if !returned_first {
            arms.reverse();
        }
        let choose = function(
            "choose",
            vec![local("p", ptr), local("q", ptr)],
            vec![
                ResourceOp::Loop {
                    condition_ops: vec![ResourceOp::Read {
                        source: place("p", ptr), output: place("saved", ptr), span,
                    }],
                    condition: place("loop", types.bool()),
                    condition_fact: None, body_ops: vec![], span,
                },
                ResourceOp::Match {
                    output: place("out", ptr), scrutinee: place("flag", types.bool()),
                    scrutinee_is_borrow_target: false, arms, span,
                },
            ],
            ResourceTerminator::Return { value: Some(place("out", ptr)), span },
            ptr,
        );
        let module = ResourceModule { functions: vec![choose], entry: None, string_literals: vec![] };
        let summaries = compute_raw_cell_address_return_summaries(&module, &types);
        let aliases = &summary(&summaries, "choose").aliases;
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].parameter_index, 0);
        assert!(!aliases[0].conditional);
    }
}
