extern crate alloc;

use crate::resource::{I32ArithmeticPrimitive, ResourceScalar};
use alloc::{string::String, vec, vec::Vec};

use crate::types::TypeCtx;

use super::i32_call_facts::record_direct_call_i32_facts;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, ResourceCallTarget, ResourceId};

#[test]
fn records_i32_constant_result_for_mangled_add_call() {
    let types = TypeCtx::new();
    let left = Place::temporary(ResourceId(1), types.i32());
    let right = Place::temporary(ResourceId(2), types.i32());
    let output = Place::temporary(ResourceId(3), types.i32());
    let mut raw_aliases = RawCellAddressAliases::default();

    raw_aliases.set_i32_value(&left, 12);
    raw_aliases.set_i32_value(&right, 30);
    record_direct_call_i32_facts(
        &mut raw_aliases,
        &ResourceCallTarget::User {
            name: String::from("add__i32_i32__i32__pure"),
            scalar: Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Add)),
            non_owning_address_view: false,
            type_args: Vec::new(),
        },
        &output,
        &[left, right],
    );

    assert_eq!(raw_aliases.i32_value(&output), Some(42));
}

#[test]
fn records_i32_difference_result_for_mangled_sub_call() {
    let types = TypeCtx::new();
    let minuend = Place::local(String::from("next_cap"), types.i32());
    let minuend_read = Place::temporary(ResourceId(1), types.i32());
    let subtrahend = Place::local(String::from("cap"), types.i32());
    let subtrahend_read = Place::temporary(ResourceId(2), types.i32());
    let output = Place::temporary(ResourceId(3), types.i32());
    let mut raw_aliases = RawCellAddressAliases::default();

    raw_aliases.copy_alias_if_tracked(&minuend, &minuend_read);
    raw_aliases.copy_alias_if_tracked(&subtrahend, &subtrahend_read);
    record_direct_call_i32_facts(
        &mut raw_aliases,
        &ResourceCallTarget::User {
            name: String::from("sub__i32_i32__i32__pure"),
            scalar: Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Sub)),
            non_owning_address_view: false,
            type_args: Vec::new(),
        },
        &output,
        &[minuend_read, subtrahend_read],
    );

    assert_eq!(
        raw_aliases.i32_difference_sources(&output),
        vec![(minuend, subtrahend)]
    );
}

#[test]
fn a_difference_requires_ordered_nonnegative_bounds_to_prove_its_sign() {
    use super::model::{I32ValueCondition, ResourceI32RelationOp};

    let types = TypeCtx::new();
    let start = Place::local("start".into(), types.i32());
    let end = Place::local("end".into(), types.i32());
    let length = Place::temporary(ResourceId(0), types.i32());
    let sub = ResourceCallTarget::User {
        name: "distance".into(),
        scalar: Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Sub)),
        non_owning_address_view: false,
        type_args: Vec::new(),
    };
    for (nonnegative, ordered, expected) in [
        (true, true, true), (false, true, false), (true, false, false),
    ] {
        let mut aliases = RawCellAddressAliases::default();
        if nonnegative {
            aliases.add_i32_condition(&start, I32ValueCondition::NonNegative);
        }
        if ordered {
            aliases.add_i32_relation(&start, ResourceI32RelationOp::Le, &end);
        }
        let left = Place::temporary(ResourceId(1), types.i32());
        let right = Place::temporary(ResourceId(2), types.i32());
        aliases.copy_alias_if_tracked(&end, &left);
        aliases.copy_alias_if_tracked(&start, &right);
        record_direct_call_i32_facts(&mut aliases, &sub, &length, &[left, right]);
        assert_eq!(
            aliases.i32_condition_is_known_true(&length, I32ValueCondition::NonNegative),
            expected,
        );
    }
    let mut aliases = RawCellAddressAliases::default();
    aliases.set_i32_value(&start, i32::MIN);
    aliases.set_i32_value(&end, 0);
    record_direct_call_i32_facts(&mut aliases, &sub, &length, &[end, start]);
    assert_eq!(aliases.i32_value(&length), Some(i32::MIN));
    assert!(!aliases.i32_condition_is_known_true(&length, I32ValueCondition::NonNegative));
}

#[test]
fn zero_subtraction_keeps_the_original_operands_without_self_dependencies() {
    let types = TypeCtx::new();
    let ty = types.i32();
    let source = Place::local("length".into(), ty);
    let index = Place::local("index".into(), ty);
    let lhs = Place::temporary(ResourceId(1), ty);
    let rhs = Place::temporary(ResourceId(2), ty);
    let result = Place::temporary(ResourceId(3), ty);
    let mut aliases = RawCellAddressAliases::default();
    aliases.set_i32_value(&index, 0);
    aliases.copy_alias_if_tracked(&source, &lhs);
    aliases.copy_alias_if_tracked(&index, &rhs);
    record_direct_call_i32_facts(
        &mut aliases,
        &ResourceCallTarget::User {
            name: "sub__i32_i32__i32__pure".into(),
            scalar: Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Sub)),
            non_owning_address_view: false,
            type_args: Vec::new(),
        },
        &result,
        &[lhs, rhs],
    );
    let independent = |aliases: &RawCellAddressAliases| {
        aliases.i32_differences.facts.iter().all(|fact| {
            let [left, right, results] = &fact.operands;
            results.iter().all(|p| !left.contains(p) && !right.contains(p))
        })
    };
    assert!(independent(&aliases));
    assert_eq!(
        aliases.i32_difference_sources(&result),
        vec![(source, index.clone())]
    );
    aliases.copy_alias_if_tracked(&result, &index);
    assert!(independent(&aliases));
}

#[test]
fn records_i32_offset_result_for_mangled_add_call_with_constant() {
    let types = TypeCtx::new();
    let source = Place::local(String::from("off"), types.i32());
    let constant = Place::temporary(ResourceId(1), types.i32());
    let output = Place::temporary(ResourceId(2), types.i32());
    let mut raw_aliases = RawCellAddressAliases::default();

    raw_aliases.set_i32_value(&constant, 24);
    record_direct_call_i32_facts(
        &mut raw_aliases,
        &ResourceCallTarget::User {
            name: String::from("add__i32_i32__i32__pure"),
            scalar: Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Add)),
            non_owning_address_view: false,
            type_args: Vec::new(),
        },
        &output,
        &[source.clone(), constant],
    );

    assert_eq!(raw_aliases.i32_offset_targets(&source), vec![(output, 24)]);
}

#[test]
fn records_i32_offset_for_symbolic_add_even_when_source_value_is_known() {
    let types = TypeCtx::new();
    let source = Place::local(String::from("off"), types.i32());
    let constant = Place::temporary(ResourceId(1), types.i32());
    let output = Place::temporary(ResourceId(2), types.i32());
    let mut raw_aliases = RawCellAddressAliases::default();

    raw_aliases.set_i32_value(&source, 0);
    raw_aliases.set_i32_value(&constant, 4);
    record_direct_call_i32_facts(
        &mut raw_aliases,
        &ResourceCallTarget::User {
            name: String::from("add__i32_i32__i32__pure"),
            scalar: Some(ResourceScalar::Arithmetic(I32ArithmeticPrimitive::Add)),
            non_owning_address_view: false,
            type_args: Vec::new(),
        },
        &output,
        &[source.clone(), constant],
    );

    assert_eq!(raw_aliases.i32_offset_targets(&source), vec![(output, 4)]);
}

#[test]
fn ordinary_user_and_unresolved_method_names_never_imply_arithmetic() {
    use super::model::{ResourceTraitApplication, ResourceTraitMethodId};

    let types = TypeCtx::new();
    for symbol in ["add", "sub", "mul"] {
        for target in [
            ResourceCallTarget::User {
                name: alloc::format!("other::{symbol}__i32_i32__i32__pure"),
                type_args: Vec::new(),
                scalar: None,
                non_owning_address_view: false,
            },
            ResourceCallTarget::Builtin { name: symbol.into() },
            ResourceCallTarget::Trait {
                application: ResourceTraitApplication::new("Transform".into(), Vec::new()),
                method: ResourceTraitMethodId::from_name(symbol.into()),
                self_ty: types.i32(),
            },
        ] {
            let left = Place::temporary(ResourceId(1), types.i32());
            let right = Place::temporary(ResourceId(2), types.i32());
            let output = Place::temporary(ResourceId(3), types.i32());
            let mut aliases = RawCellAddressAliases::default();
            aliases.set_i32_value(&left, 12);
            aliases.set_i32_value(&right, 30);
            record_direct_call_i32_facts(
                &mut aliases,
                &target,
                &output,
                &[left.clone(), right],
            );
            assert_eq!(aliases.i32_value(&output), None, "{target:?}");
            assert!(aliases.i32_offset_targets(&left).is_empty(), "{target:?}");
            assert!(aliases.i32_difference_sources(&output).is_empty(), "{target:?}");
            assert_eq!(aliases.i32_scaled_source(&output), None, "{target:?}");
        }
    }
}
