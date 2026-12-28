use super::model::{Place, PlaceProjection};
use super::place_utils::place_with_checked_suffix;
use super::type_pattern::field_type_matches_result;
use crate::types::{TypeCtx, TypeId};

pub(super) fn summary_projection_is_valid(
    types: &TypeCtx,
    base: &Place,
    suffix: &[PlaceProjection],
    ty: TypeId,
) -> bool {
    let Some(projected) = place_with_checked_suffix(Some(types), base, suffix, ty) else {
        return false;
    };
    if types.same_type(projected.ty, ty) {
        return true;
    }
    // 例として Error<u8> 中の RegionToken<T> は、構造体の型引数 T = u8 を
    // 代入した型と照合する。別の具体型を持つフィールドは採用しない。
    let Some((PlaceProjection::Field { .. }, prefix)) = suffix.split_last() else {
        return false;
    };
    place_with_checked_suffix(Some(types), base, prefix, ty)
        .is_some_and(|parent| field_type_matches_result(types, parent.ty, projected.ty, ty))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::model::ResourceId;
    use crate::types::TypeKind;
    use alloc::vec;

    #[test]
    fn projected_field_must_match_the_concrete_argument_of_its_parent() {
        let mut types = TypeCtx::new();
        let element = types.fresh_var(None);
        let token = types.register_named(
            "Token".into(),
            TypeKind::Struct {
                name: "Token".into(),
                type_params: vec![element],
                fields: vec![types.i32()],
                field_names: vec!["raw".into()],
            },
        );
        let param = types.fresh_var(None);
        let field = types.apply(token, vec![param]);
        let error = types.register_named(
            "Error".into(),
            TypeKind::Struct {
                name: "Error".into(),
                type_params: vec![param],
                fields: vec![field],
                field_names: vec!["saved".into()],
            },
        );
        let bytes = types.apply(error, vec![types.u8()]);
        let saved = types.apply(token, vec![types.u8()]);
        let other = types.apply(token, vec![types.i32()]);
        let base = Place::temporary(ResourceId(0), bytes);
        let path = [PlaceProjection::Field {
            index: 0,
            offset_bytes: 0,
        }];
        assert!(summary_projection_is_valid(&types, &base, &path, saved));
        assert!(!summary_projection_is_valid(&types, &base, &path, other));
        assert!(!summary_projection_is_valid(
            &types,
            &base,
            &path,
            types.i32()
        ));
    }
}
