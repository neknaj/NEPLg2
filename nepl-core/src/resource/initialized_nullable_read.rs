//! 借用元の射影または 0 を返す関数を識別する。
//! 0 以外の経路が複数あるときは既存の経路別検査に委ねる。
use alloc::vec;
use alloc::vec::Vec;

use crate::resource_primitives::type_is_raw_pointer;
use crate::types::{TypeCtx, TypeKind};

use super::compiler_memory_place::mem_ptr_raw_field_place;
use super::model::{
    BorrowKind, Place, PlaceProjection, RawAddressAliasKind, RawAddressViewKind,
    ResourceCallTarget, ResourceExprKind, ResourceFunction, ResourceMatchArm, ResourceMatchBindMode,
    ResourceOp, ResourceTerminator,
};
use super::place_utils::place_is_never;
use super::variant_name::match_pattern_variant_name;

pub(super) fn nullable_projection(
    types: &TypeCtx,
    function: &ResourceFunction,
) -> Option<Vec<PlaceProjection>> {
    let [parameter] = function.params.as_slice() else { return None };
    let [block] = function.blocks.as_slice() else { return None };
    let ResourceTerminator::Return { value: Some(result), .. } = &block.terminator else {
        return None;
    };
    if !type_is_raw_pointer(types, result.ty)
        || parameter.mutable
        || !matches!(types.get_ref(types.resolve_id(parameter.ty)), TypeKind::Reference(_, false))
    {
        return None;
    }
    // 各参照の指示先を仮引数からの射影として保持する。別の起点の参照や
    // 再代入が加わる経路については、この証明を利用しない。
    let mut references = vec![(&parameter.place, vec![PlaceProjection::Deref])];
    let mut input_projection = None;
    let mut absent = false;
    for op in &block.ops {
        match op {
            ResourceOp::Expr { .. } => {}
            ResourceOp::EndScope { locals, .. } => {
                references.retain(|(place, _)| !locals.contains(place));
            }
            ResourceOp::DeclareLocal {
                place: output, mutable: false, initializer: Some(source), ..
            }
            | ResourceOp::Read { source, output, .. } => {
                let (_, path) = references.iter().rev().find(|(place, _)| *place == source)?;
                references.push((output, path.clone()));
            }
            ResourceOp::Borrow { source, output, kind: BorrowKind::Shared, .. } => {
                let path = borrowed_path(&references, source)?;
                references.push((output, path));
            }
            ResourceOp::Match { output, scrutinee, scrutinee_is_borrow_target: true, arms, .. }
                if output == result && input_projection.is_none() && !absent =>
            {
                let mut path = borrowed_path(&references, scrutinee)?;
                for arm in arms {
                    if place_is_never(types, &arm.value) {
                        continue;
                    }
                    match returned_address(types, scrutinee, arm)? {
                        Origin::Zero => absent = true,
                        Origin::Borrowed(payload, field) if input_projection.is_none() => {
                            path.push(payload);
                            path.push(field);
                            input_projection = Some(core::mem::take(&mut path));
                        }
                        _ => return None,
                    }
                }
            }
            _ => return None,
        }
    }
    input_projection.filter(|_| absent)
}

fn borrowed_path(
    references: &[(&Place, Vec<PlaceProjection>)],
    source: &Place,
) -> Option<Vec<PlaceProjection>> {
    references.iter().rev().find_map(|(place, path)| {
        let [PlaceProjection::Deref, fields @ ..] = source.suffix_after(place)? else {
            return None;
        };
        if !fields.iter().all(|field| matches!(field, PlaceProjection::Field { .. })) {
            return None;
        }
        let mut projection = path.clone();
        projection.extend_from_slice(fields);
        Some(projection)
    })
}

enum Origin {
    Zero,
    Borrowed(PlaceProjection, PlaceProjection),
}

fn returned_address(types: &TypeCtx, scrutinee: &Place, arm: &ResourceMatchArm) -> Option<Origin> {
    if !type_is_raw_pointer(types, arm.value.ty) {
        return None;
    }
    let raw = mem_ptr_raw_field_place(types, &arm.value, types.i32());
    let mut zero = None;
    let mut payload = None;
    let mut borrowed = None;
    let mut call = None;
    let mut result = None;
    for op in &arm.ops {
        match op {
            ResourceOp::Expr { kind: ResourceExprKind::LiteralI32(0), output, .. } => {
                zero = Some(output);
            }
            ResourceOp::Expr { .. } | ResourceOp::CallEffect { .. } | ResourceOp::EndScope { .. } => {}
            ResourceOp::Borrow { source, output, kind: BorrowKind::Shared, synthetic: true, .. }
                if arm.bind_mode == Some(ResourceMatchBindMode::Borrowed { is_mut: false })
                    && arm.bind_local.as_ref() == Some(output)
                    && matches!(source.suffix_after(scrutinee), Some([PlaceProjection::EnumPayload { .. }])) =>
            {
                let expected = PlaceProjection::EnumPayload {
                    variant: match_pattern_variant_name(&arm.pattern)?,
                };
                if source.suffix_after(scrutinee)? != [expected.clone()] || payload.is_some() {
                    return None;
                }
                payload = Some((output, expected));
            }
            ResourceOp::Read { source, output, .. }
                if payload.as_ref().is_some_and(|(place, _)| *place == source) =>
            {
                borrowed = Some(output);
            }
            ResourceOp::Call {
                output, target: ResourceCallTarget::User { non_owning_address_view, .. }, args, ..
            } if output == &arm.value && call.is_none() => {
                let [arg] = args.as_slice() else { return None };
                call = Some((arg, *non_owning_address_view));
            }
            ResourceOp::RawAddressAlias { source, target, kind: RawAddressAliasKind::InternalHelper, .. }
                if result.is_none() && target == &raw && zero == Some(source)
                    && call.is_some_and(|(arg, _)| arg == source) =>
            {
                result = Some(Origin::Zero);
            }
            ResourceOp::RawAddressView { source, target, kind: RawAddressViewKind::NonOwningProjection, .. }
                if result.is_none() && target == &raw =>
            {
                let (input, true) = call? else { return None };
                let [PlaceProjection::Deref, field @ PlaceProjection::Field { .. }] =
                    source.suffix_after(input)? else {
                    return None;
                };
                if borrowed != Some(input) {
                    return None;
                }
                result = Some(Origin::Borrowed(payload.take()?.1, field.clone()));
            }
            _ => return None,
        }
    }
    result
}
