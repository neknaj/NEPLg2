use alloc::vec;

use super::*;
use crate::resource::collection_slot_summary_model::CollectionSlotLifecycleFunctionSummaryIndex;
use crate::resource::initialized_alias_flow::RawCellAddressReturnSummaryIndex;
use crate::resource::initialized_scalar_flow::I32ScalarReturnSummaryIndex;
use crate::resource::initialized_summary::RawCellInitializationFunctionSummaryIndex;
use crate::resource::initialized_summary_condition::RawCellValueCondition;
use crate::resource::model::ResourceId;
use crate::types::{EnumVariantInfo, TypeCtx, TypeKind};

/// 内側の各経路から同じ引数を参照する。外側のもう一方の経路には
/// 内側の分岐条件を含めず、同じ列挙子へ至る別の経路を両方保持する。
#[test]
fn nested_conditions_keep_the_parent_and_exclude_sibling_guards() {
    use RawCellValueCondition::{EqZero, NeZero, NonPositive, Positive};

    let mut types = TypeCtx::new();
    let ty = types.register_named("State".into(), TypeKind::Enum {
        name: "State".into(),
        type_params: Vec::new(),
        variants: ["Ready", "Wait"].into_iter().map(|name| EnumVariantInfo {
            name: name.into(), payload: None,
        }).collect(),
        is_linear: false,
    });
    let params = ["x", "y"].map(|name| ResourceLocal {
        name: name.into(), ty: types.i32(), mutable: false,
        place: Place::local(name.into(), types.i32()),
    });
    let span = Span::dummy();
    let value = |id| Place::temporary(ResourceId(id), ty);
    let construct = |id, variant: &str| ResourceOp::Construct {
        output: value(id), inputs: Vec::new(), span,
        kind: AggregateKind::Enum { name: "State".into(), variant: variant.into() },
    };
    let inner = ResourceOp::Branch {
        output: value(2),
        condition: Place::temporary(ResourceId(8), types.bool()),
        condition_fact: Some(ResourceConditionFact::Positive { place: params[1].place.clone() }),
        then_ops: vec![construct(3, "Ready")],
        then_value: value(3),
        else_ops: vec![construct(4, "Wait")],
        else_value: value(4),
        span,
    };
    let x = Place::temporary(ResourceId(6), types.i32());
    let ops = [
        ResourceOp::Read { source: params[0].place.clone(), output: x.clone(), span },
        ResourceOp::Branch {
            output: value(1),
            condition: Place::temporary(ResourceId(7), types.bool()),
            condition_fact: Some(ResourceConditionFact::EqZero { place: x }),
            then_ops: vec![inner],
            then_value: value(2),
            else_ops: vec![construct(5, "Wait")],
            else_value: value(5),
            span,
        },
    ];
    let engine = ResourceCheckEngine {
        function: "choose",
        types: &types,
        raw_alias_summaries: &RawCellAddressReturnSummaryIndex::new(&[]),
        i32_scalar_summaries: &I32ScalarReturnSummaryIndex::new(&[]),
        raw_init_summaries: &RawCellInitializationFunctionSummaryIndex::new(&[]),
        collection_slot_summaries: &CollectionSlotLifecycleFunctionSummaryIndex::new(&[]),
        transform_range_certificates: None,
        diagnostics: Vec::new(),
        auto_drop_points: Vec::new(),
        deferred: Default::default(),
        path_alternatives: Default::default(),
    };
    let mut facts = VariantReturnFacts::default();
    let origin = variant_return_origin(&ops, &value(1)).unwrap();
    collect_variant_param_initialized_raw_cells_from_return(
        &mut facts, &engine, &params, &ops, &value(1), origin,
    );
    let conditions = facts.conditions.iter().map(|path| {
        let guards = path.conditions.iter().map(|condition| {
            assert!(condition.suffix.is_empty());
            (condition.param_index, condition.condition)
        }).collect::<Vec<_>>();
        (path.variant.as_str(), guards)
    }).collect::<Vec<_>>();
    assert_eq!(conditions, vec![
        ("Ready", vec![(0, EqZero), (1, Positive)]),
        ("Wait", vec![(0, EqZero), (1, NonPositive)]),
        ("Wait", vec![(0, NeZero)]),
    ]);
}
