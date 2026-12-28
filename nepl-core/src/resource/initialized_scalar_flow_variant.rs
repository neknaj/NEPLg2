extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::initialized_alias_flow::{
    expr_kind_preserves_raw_alias, expr_kind_preserves_read_scalar_facts,
};
use super::initialized_scalar_flow::{I32ScalarConcreteVariant, I32ScalarConcreteVariants};
use super::initialized_scalar_flow_return_facts::push_unique_i32_scalar_return_projection;
use super::model::{AggregateKind, Place, PlaceProjection, ResourceOp};
use super::place_utils::{
    construct_aggregate_field_place, places_overlap, projection_result_type, replace_place_prefix,
};
use super::variant_name::{normalize_variant_name, variant_name_tail};
use crate::types::TypeCtx;

impl I32ScalarConcreteVariants {
    pub(super) fn clear(&mut self, place: &Place) {
        self.entries.retain(|entry| {
            super::place_utils::place_suffix_after_prefix(&entry.place, place).is_none()
        });
    }

    pub(super) fn set(&mut self, place: &Place, variant: &str) {
        self.clear(place);
        self.entries.push(I32ScalarConcreteVariant {
            place: place.clone(),
            variant: normalize_variant_name(variant),
        });
    }

    pub(super) fn copy(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        let copied = self
            .entries
            .iter()
            .filter_map(|entry| {
                replace_place_prefix(&entry.place, source, target).map(|place| {
                    I32ScalarConcreteVariant {
                        place,
                        variant: entry.variant.clone(),
                    }
                })
            })
            .collect::<Vec<_>>();
        self.clear(target);
        for entry in copied {
            self.push_unique(entry);
        }
    }

    #[cfg(test)]
    fn variant_for(&self, place: &Place) -> Option<&str> {
        self.entries
            .iter()
            .find(|entry| entry.place == *place)
            .map(|entry| entry.variant.as_str())
    }

    pub(super) fn push_variant_projection_paths(
        &self,
        value: &Place,
        projections: &mut Vec<Vec<PlaceProjection>>,
    ) {
        for entry in &self.entries {
            let Some(prefix) = super::place_utils::place_suffix_after_prefix(&entry.place, value)
            else {
                continue;
            };
            let mut projection = prefix;
            projection.push(PlaceProjection::EnumPayload {
                variant: entry.variant.clone(),
            });
            push_unique_i32_scalar_return_projection(projections, &projection);
        }
    }

    /// 戻り値の部分領域に属する既知のタグを、戻り値からの相対経路で索引する。
    /// Place の同一性には終点の型も必要なので、索引を作る時点で型を照合する。
    /// 各葉の検査では既知のタグとの衝突だけを調べ、集成型の配置を再計算しない。
    pub(super) fn projection_filter<'a>(
        &'a self,
        types: &TypeCtx,
        value: &Place,
    ) -> impl Fn(&[PlaceProjection]) -> bool + 'a {
        let mut known = BTreeMap::new();
        for entry in &self.entries {
            let Some(path) = entry.place.suffix_after(value) else {
                continue;
            };
            let ty = path.iter().fold(value.ty, |ty, step| {
                projection_result_type(types, ty, step).unwrap_or(ty)
            });
            if ty == entry.place.ty {
                known.entry(path).or_insert(entry.variant.as_str());
            }
        }
        move |projection| {
            known.is_empty()
                || projection.iter().enumerate().all(|(index, step)| {
                    let PlaceProjection::EnumPayload { variant } = step else {
                        return true;
                    };
                    known
                        .get(&projection[..index])
                        .is_none_or(|&tag| tag == variant_name_tail(variant))
                })
        }
    }

    pub(super) fn push_unique(&mut self, entry: I32ScalarConcreteVariant) {
        if self.entries.iter().any(|existing| existing == &entry) {
            return;
        }
        self.entries.push(entry);
    }
}

pub(super) fn propagate_i32_scalar_concrete_variant_op(
    variants: &mut I32ScalarConcreteVariants,
    op: &ResourceOp,
) {
    match op {
        ResourceOp::DeclareLocal {
            place, initializer, ..
        } => {
            if let Some(initializer) = initializer {
                variants.copy(initializer, place);
            } else {
                variants.clear(place);
            }
        }
        ResourceOp::Read { source, output, .. }
        | ResourceOp::Move { source, output, .. }
        | ResourceOp::Assign {
            target: output,
            value: source,
            ..
        } => variants.copy(source, output),
        ResourceOp::Construct {
            output,
            kind,
            inputs,
            ..
        } => {
            // 外側の値の旧タグとその配下を破棄してから、入力に由来する内側のタグを記録する。
            if let AggregateKind::Enum { variant, .. } = kind {
                variants.set(output, variant);
            } else {
                variants.clear(output);
            }
            for (index, input) in inputs.iter().enumerate() {
                let field = construct_aggregate_field_place(output, kind, index, input);
                variants.copy(input, &field);
            }
        }
        ResourceOp::Loop {
            condition_ops,
            body_ops,
            ..
        } => {
            let mut condition_variants = variants.clone();
            propagate_i32_scalar_concrete_variant_ops(&mut condition_variants, condition_ops);
            let mut body_variants = condition_variants.clone();
            propagate_i32_scalar_concrete_variant_ops(&mut body_variants, body_ops);
            *variants = merge_i32_scalar_concrete_variants(&[condition_variants, body_variants]);
        }
        // 読み出しの式種別は同じ出力を指す。直前の演算で得た列挙子を保持する。
        ResourceOp::Expr { kind, output, .. } => {
            if !expr_kind_preserves_raw_alias(*kind) && !expr_kind_preserves_read_scalar_facts(*kind) {
                variants.clear(output);
            }
        }
        ResourceOp::Call { output, .. }
        | ResourceOp::IndirectCall { output, .. }
        | ResourceOp::FunctionValue { output, .. }
        | ResourceOp::RawMemory { output, .. }
        | ResourceOp::Borrow { output, .. } => variants.clear(output),
        ResourceOp::Drop { place, .. } => variants.clear(place),
        ResourceOp::EndScope { locals, result, .. } => {
            for local in locals {
                if end_scope_result_preserves_local(local, result.as_ref()) {
                    continue;
                }
                variants.clear(local);
            }
        }
        ResourceOp::Branch { .. }
        | ResourceOp::Match { .. }
        | ResourceOp::CallEffect { .. }
        | ResourceOp::RawAddressAlias { .. }
        | ResourceOp::RawAddressView { .. }
        | ResourceOp::StorageOrigin { .. }
        | ResourceOp::CollectionSlotLifecycle { .. }
        | ResourceOp::CollectionStorageRelocate { .. }
        | ResourceOp::CollectionSlotDropTraversal { .. }
        | ResourceOp::CollectionSlotTransformRange { .. } => {}
    }
}

fn end_scope_result_preserves_local(local: &Place, result: Option<&Place>) -> bool {
    result.is_some_and(|result| places_overlap(local, result))
}

pub(super) fn propagate_i32_scalar_concrete_variant_ops(
    variants: &mut I32ScalarConcreteVariants,
    ops: &[ResourceOp],
) {
    for op in ops {
        propagate_i32_scalar_concrete_variant_op(variants, op);
    }
}

pub(super) fn merge_i32_scalar_concrete_variants(
    paths: &[I32ScalarConcreteVariants],
) -> I32ScalarConcreteVariants {
    let mut out = I32ScalarConcreteVariants::default();
    let Some(first) = paths.first() else {
        return out;
    };
    for entry in &first.entries {
        if paths
            .iter()
            .skip(1)
            .all(|path| path.entries.iter().any(|path_entry| path_entry == entry))
        {
            out.push_unique(entry.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::Span;
    use crate::types::TypeId;
    use alloc::string::String;
    use alloc::vec;

    fn local(name: &str) -> Place {
        Place::local(String::from(name), TypeId(1))
    }

    /// 型、起点、途中の射影のいずれかが異なる事実は、戻り値の分岐を制限しない。
    /// 既知のタグが内側と外側の両方にある場合も、経路を逐次構成した結果と照合する。
    #[test]
    fn indexed_variant_filter_matches_typed_place_lookup() {
        use super::super::place_utils::place_with_suffix;
        use crate::types::{EnumVariantInfo, TypeKind};
        let mut types = TypeCtx::new();
        let int = types.i32();
        let inner = types.register_named(
            String::from("Result"),
            TypeKind::Enum {
                is_linear: false,
                name: String::from("Result"),
                type_params: Vec::new(),
                variants: vec![
                    EnumVariantInfo {
                        name: "Ok".into(),
                        payload: Some(int),
                    },
                    EnumVariantInfo {
                        name: "Err".into(),
                        payload: Some(int),
                    },
                ],
            },
        );
        let pair = types.tuple(vec![inner, inner]);
        let outer = types.register_named(
            String::from("Outer"),
            TypeKind::Enum {
                is_linear: false,
                name: String::from("Outer"),
                type_params: Vec::new(),
                variants: vec![
                    EnumVariantInfo {
                        name: "Some".into(),
                        payload: Some(pair),
                    },
                    EnumVariantInfo {
                        name: "None".into(),
                        payload: None,
                    },
                ],
            },
        );
        let payload = |name: &str| PlaceProjection::EnumPayload {
            variant: name.into(),
        };
        let first = PlaceProjection::TupleField {
            index: 0,
            offset_bytes: 0,
        };
        let second = PlaceProjection::TupleField {
            index: 1,
            offset_bytes: 4,
        };
        let base = place_with_suffix(&local("value"), &[second.clone()], outer);
        let nested = vec![payload("Some"), first.clone()];
        let sibling = vec![payload("Some"), second];
        let mut variants = I32ScalarConcreteVariants::default();
        variants.set(&base, "Outer::Some");
        variants.set(&place_with_suffix(&base, &nested, inner), "Ok");
        variants.set(&place_with_suffix(&base, &sibling, outer), "Err");
        variants.set(&local("elsewhere"), "None");
        let filter = variants.projection_filter(&types, &base);
        for (path, possible) in [
            (vec![], true),
            (vec![payload("Outer::Some")], true),
            (vec![payload("None")], false),
            (vec![payload("None"), first], false),
            ([nested.as_slice(), &[payload("Result::Ok")]].concat(), true),
            ([nested.as_slice(), &[payload("Err")]].concat(), false),
            ([sibling.as_slice(), &[payload("Ok")]].concat(), true),
        ] {
            let mut ty = base.ty;
            let by_place = path.iter().enumerate().all(|(i, step)| {
                let place = place_with_suffix(&base, &path[..i], ty);
                ty = projection_result_type(&types, ty, step).unwrap_or(ty);
                match step {
                    PlaceProjection::EnumPayload { variant } => variants
                        .variant_for(&place)
                        .is_none_or(|tag| tag == variant_name_tail(variant)),
                    _ => true,
                }
            });
            assert_eq!(filter(&path), by_place, "{path:?}");
            assert_eq!(filter(&path), possible, "{path:?}");
        }
    }

    #[test]
    fn enum_construction_keeps_nested_tags_until_the_outer_value_is_replaced() {
        let input = local("item");
        let output = local("wrapper");
        let kind = AggregateKind::Enum {
            name: "Wrapper".into(),
            variant: "Wrapper::Item".into(),
        };
        let inner = construct_aggregate_field_place(&output, &kind, 0, &input);
        let mut variants = I32ScalarConcreteVariants::default();
        variants.set(&input, "Status::Ready");
        propagate_i32_scalar_concrete_variant_op(
            &mut variants,
            &ResourceOp::Construct {
                output: output.clone(),
                kind,
                inputs: vec![input],
                span: Span::dummy(),
            },
        );
        assert_eq!(variants.variant_for(&output), Some("Item"));
        assert_eq!(variants.variant_for(&inner), Some("Ready"));
        propagate_i32_scalar_concrete_variant_op(
            &mut variants,
            &ResourceOp::Construct {
                output: output.clone(),
                kind: AggregateKind::Enum {
                    name: "Wrapper".into(),
                    variant: "Empty".into(),
                },
                inputs: vec![],
                span: Span::dummy(),
            },
        );
        assert_eq!(variants.variant_for(&output), Some("Empty"));
        assert_eq!(variants.variant_for(&inner), None);
    }

    #[test]
    fn recording_the_local_read_preserves_the_variant_of_its_output() {
        use super::super::model::{ResourceExprKind, ResourceId};
        let source = local("status");
        let output = Place::temporary(ResourceId(2), source.ty);
        let mut variants = I32ScalarConcreteVariants::default();
        variants.set(&source, "Ready");
        let expr = |kind| ResourceOp::Expr {
            kind,
            output: output.clone(),
            ty: output.ty,
            span: Span::dummy(),
        };
        propagate_i32_scalar_concrete_variant_ops(
            &mut variants,
            &[
                ResourceOp::Read {
                    source,
                    output: output.clone(),
                    span: Span::dummy(),
                },
                expr(ResourceExprKind::LocalRead),
            ],
        );
        assert_eq!(variants.variant_for(&output), Some("Ready"));
        propagate_i32_scalar_concrete_variant_op(&mut variants, &expr(ResourceExprKind::Literal));
        assert_eq!(variants.variant_for(&output), None);
    }

    #[test]
    fn end_scope_clears_non_result_variant_facts() {
        let returned = local("returned");
        let temporary = local("temporary");
        let mut variants = I32ScalarConcreteVariants::default();
        variants.set(&returned, "Ok");
        variants.set(&temporary, "Err");

        propagate_i32_scalar_concrete_variant_op(
            &mut variants,
            &ResourceOp::EndScope {
                locals: vec![returned.clone(), temporary.clone()],
                result: Some(returned.clone()),
                span: Span::dummy(),
            },
        );

        assert_eq!(variants.variant_for(&returned), Some("Ok"));
        assert_eq!(variants.variant_for(&temporary), None);
    }
}
