extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::types::{TypeCtx, TypeId};

use super::model::{
    AggregateKind, Place, ResourceCallTarget, ResourceFunction, ResourceMatchArm,
    ResourceMatchPattern, ResourceModule, ResourceOp, ResourceTerminator,
};
use super::place_utils::place_is_never;

enum VariantSource<'a> {
    Constructor(&'a str),
    Call(&'a str),
}

/// 最終値を作る一時値を確認する。再代入のある局所変数や分岐結果は追跡しない。
fn variant_source<'a>(ops: &'a [ResourceOp], value: &Place) -> Option<VariantSource<'a>> {
    if !matches!(value.root, super::model::PlaceRoot::Temporary(_)) {
        return None;
    }
    ops.iter().rev().find_map(|op| match op {
        ResourceOp::Construct {
            output,
            kind: AggregateKind::Enum { variant, .. },
            ..
        } if output == value => Some(VariantSource::Constructor(variant)),
        ResourceOp::Call {
            output,
            target: ResourceCallTarget::User { name, .. },
            effect,
            ..
        } if output == value && effect.is_proof_pure() => Some(VariantSource::Call(name)),
        _ => None,
    })
}

/// 通常復帰時に列挙子を直接構築する関数と、その値をそのまま返す関数の索引。
pub(super) struct ReturnedVariants<'a> {
    tags: BTreeMap<&'a str, (&'a str, TypeId)>,
}

impl<'a> ReturnedVariants<'a> {
    pub(super) fn new(module: &'a ResourceModule, types: &TypeCtx) -> Self {
        let mut tags = BTreeMap::new();
        let mut callers = BTreeMap::<_, Vec<_>>::new();
        for function in &module.functions {
            let [block] = function.blocks.as_slice() else { continue };
            let ResourceTerminator::Return { value: Some(value), .. } = &block.terminator else {
                continue;
            };
            if !super::initialized_summary_variant_type::return_type_may_have_variant_param_summary(
                types, function.result,
            ) {
                continue;
            }
            let name = function.name.as_str();
            match variant_source(&block.ops, value) {
                Some(VariantSource::Constructor(tag)) => {
                    tags.insert(name, (tag, function.result));
                }
                Some(VariantSource::Call(callee)) if types.same_type(value.ty, function.result) => {
                    callers.entry(callee).or_default().push((name, function.result));
                }
                _ => {}
            }
        }
        // 構築式から呼び出し側へ各辺を一度だけたどる。構築式に到達しない
        // 相互再帰には、宣言順にかかわらず列挙子を割り当てない。
        if !callers.is_empty() {
            let mut work: Vec<_> = tags.keys().copied().collect();
            while let Some(name) = work.pop() {
                let Some(destinations) = callers.remove(name) else { continue };
                let (tag, ty) = tags[name];
                for (caller, declared) in destinations {
                    if types.same_type(ty, declared) {
                        tags.insert(caller, (tag, declared));
                        work.push(caller);
                    }
                }
            }
        }
        Self { tags }
    }

    /// 通常復帰時に戻り値そのものを生成する構築式を検査する。
    /// 本体内の先行する effect は、復帰時の列挙子を変更しない。
    pub(super) fn get(&self, types: &TypeCtx, name: &str, result: TypeId) -> Option<&'a str> {
        let &(tag, ty) = self.tags.get(name)?;
        types.same_type(ty, result).then_some(tag)
    }

    /// 純粋な直接呼び出しは別名要約の依存辺に含まれる。
    /// 呼出先の本体が変われば、タグを利用した側の要約も再計算される。
    pub(super) fn tag<'b>(
        &'b self,
        types: &TypeCtx,
        ops: &'b [ResourceOp],
        value: &Place,
    ) -> Option<&'b str> {
        match variant_source(ops, value)? {
            VariantSource::Constructor(tag) => Some(tag),
            VariantSource::Call(name) => self.get(types, name, value.ty),
        }
    }
}

pub(super) fn variant_name_tail(variant: &str) -> &str {
    crate::qualified_name::member_tail(variant)
}

pub(super) fn normalize_variant_name(variant: &str) -> String {
    String::from(variant_name_tail(variant))
}

pub(super) fn variant_names_match(left: &str, right: &str) -> bool {
    variant_name_tail(left) == variant_name_tail(right)
}

pub(super) fn variant_family_name(variant: &str) -> Option<&str> {
    let (family, _) = crate::qualified_name::split_member_tail(variant)?;
    let family = family.split_once('<').map_or(family, |(base, _)| base);
    Some(crate::qualified_name::member_tail(family))
}

pub(super) fn match_pattern_variant_name(pattern: &ResourceMatchPattern) -> Option<String> {
    let ResourceMatchPattern::Variant(variant) = pattern else {
        return None;
    };
    Some(normalize_variant_name(variant))
}

/// 引数を直接 match する関数で、通常復帰できる分岐が一つのときにその分岐を返す。
pub(super) fn returning_arm<'a>(
    function: &'a ResourceFunction,
    types: &TypeCtx,
) -> Option<&'a ResourceMatchArm> {
    let ([param], [block]) = (function.params.as_slice(), function.blocks.as_slice()) else {
        return None;
    };
    let ResourceTerminator::Return {
        value: Some(result),
        ..
    } = &block.terminator
    else {
        return None;
    };
    let mut input = None;
    let mut returning = None;
    for op in &block.ops {
        match op {
            ResourceOp::Read { source, output, .. } | ResourceOp::Move { source, output, .. }
                if source == &param.place =>
            {
                input = Some(output)
            }
            ResourceOp::Match {
                output,
                scrutinee,
                arms,
                ..
            } if output == result && Some(scrutinee) == input => {
                // ワイルドカードや複数の分岐から復帰する関数では、どのタグも確定しない。
                for arm in arms {
                    if place_is_never(types, &arm.value) {
                        continue;
                    }
                    if returning.is_some()
                        || !matches!(arm.pattern, ResourceMatchPattern::Variant(_))
                        || !arm.ops.iter().all(|op| {
                            matches!(
                                op,
                                ResourceOp::Expr { .. }
                                    | ResourceOp::Read { .. }
                                    | ResourceOp::Move { .. }
                                    | ResourceOp::EndScope { .. }
                            )
                        })
                    {
                        return None;
                    }
                    returning = Some(arm);
                }
            }
            ResourceOp::Expr { .. } | ResourceOp::EndScope { .. } => {}
            _ => return None,
        }
    }
    returning
}

/// 戻るバリアントが一つでも、分岐内で別の値を返す場合には元の射影を引き継がない。
pub(super) fn returns_bound_payload(arm: &ResourceMatchArm) -> bool {
    let Some(bound) = &arm.bind_local else {
        return false;
    };
    if matches!(
        arm.bind_mode,
        Some(super::model::ResourceMatchBindMode::Borrowed { .. })
    ) {
        return false;
    }
    arm.ops.iter().any(|op| {
        matches!(
            op,
            ResourceOp::Read { source, output, .. } | ResourceOp::Move { source, output, .. }
                if source == bound && output == &arm.value
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_name_tail_strips_qualified_path() {
        assert_eq!(variant_name_tail("Result::Ok"), "Ok");
        assert_eq!(variant_name_tail("Ok"), "Ok");
    }

    #[test]
    fn variant_names_match_compares_canonical_tail() {
        assert!(variant_names_match("Result::Ok", "Ok"));
        assert!(variant_names_match("Result<i32,str>::Ok", "Result::Ok"));
        assert!(!variant_names_match("Result::Ok", "Result::Err"));
    }

    #[test]
    fn variant_family_name_uses_canonical_generic_family_tail() {
        assert_eq!(variant_family_name("Result::Ok"), Some("Result"));
        assert_eq!(
            variant_family_name("Result<core::Foo,str>::Ok"),
            Some("Result")
        );
        assert_eq!(variant_family_name("core::Result::Err"), Some("Result"));
        assert_eq!(variant_family_name("Err"), None);
    }
}
