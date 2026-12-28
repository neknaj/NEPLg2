extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::String;

use crate::types::{TypeCtx, TypeId};

use super::model::{
    AggregateKind, Place, ResourceCallTarget, ResourceFunction, ResourceMatchArm,
    ResourceMatchPattern, ResourceModule, ResourceOp, ResourceTerminator,
};
use super::place_utils::place_is_never;

/// 一時値を生成した構築式から列挙子を求める。再代入を伴う局所変数には適用しない。
fn constructed_variant<'a>(
    ops: &'a [ResourceOp],
    value: &Place,
    from_call: impl Fn(&str) -> Option<&'a str>,
) -> Option<&'a str> {
    if !matches!(value.root, super::model::PlaceRoot::Temporary(_)) {
        return None;
    }
    ops.iter().rev().find_map(|op| match op {
        ResourceOp::Construct {
            output,
            kind: AggregateKind::Enum { variant, .. },
            ..
        } if output == value => Some(variant.as_str()),
        ResourceOp::Call {
            output,
            target: ResourceCallTarget::User { name, .. },
            effect,
            ..
        } if output == value && effect.is_proof_pure() => from_call(name),
        _ => None,
    })
}

/// すべての通常復帰で同じ列挙子を直接構築する関数を記録する。
/// 分岐した値を返す関数や、別の関数を経由する構築はこの索引に含めない。
pub(super) struct ReturnedVariants<'a> {
    tags: BTreeMap<&'a str, (&'a str, TypeId)>,
}

impl<'a> ReturnedVariants<'a> {
    pub(super) fn new(module: &'a ResourceModule) -> Self {
        let tags = module.functions.iter().filter_map(|function| {
            let [block] = function.blocks.as_slice() else { return None };
            let ResourceTerminator::Return { value: Some(value), .. } = &block.terminator else {
                return None;
            };
            let tag = constructed_variant(&block.ops, value, |_| None)?;
            Some((function.name.as_str(), (tag, function.result)))
        }).collect();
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
        constructed_variant(ops, value, |name| self.get(types, name, value.ty))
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
