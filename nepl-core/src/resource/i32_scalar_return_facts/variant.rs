//! 列挙子内の整数の条件
//! 仮引数の値は列挙子内で使えるが、列挙子を選択して初めて成立する
//! 条件から元の引数や別の列挙子を制約することはできない。

use super::{I32ScalarReturnFacts, I32ScalarReturnRelation, Place, PlaceProjection, RawCellAddressAliases};
use crate::resource::initialized_alias_scalar::I32AliasFacts;

fn context(path: &[PlaceProjection]) -> &[PlaceProjection] {
    match path.iter().rposition(|p| matches!(p, PlaceProjection::EnumPayload { .. })) {
        Some(index) => &path[..=index],
        None => &[],
    }
}

/// 選択済みの列挙子と矛盾する射影を除外する。外側のタグが確定しても、
/// 内側の列挙子の条件は、そのタグが選択されるまで局所的に扱う。
pub(super) fn active(path: &[PlaceProjection], selected: Option<&str>) -> Option<bool> {
    let rest = match (selected, path) {
        (Some(tag), [PlaceProjection::EnumPayload { variant }, rest @ ..]) => {
            if !crate::resource::variant_name::variant_names_match(tag, variant) {
                return None;
            }
            rest
        }
        _ => path,
    };
    Some(context(rest).is_empty())
}

impl I32ScalarReturnRelation {
    /// 双方向に参照する関係の両辺は、最も内側の列挙子まで位置とタグが一致する。
    pub(super) fn same_variant_context(&self) -> bool {
        context(&self.left_return_projection) == context(&self.right_return_projection)
    }
}

/// 同じ列挙子内では、フィールド間の関係を介しても定数や条件が伝播する。
pub(super) fn constrained(facts: &I32ScalarReturnFacts, path: &[PlaceProjection]) -> bool {
    let tag = context(path);
    if tag.is_empty() {
        return false;
    }
    let linked = facts.relations.iter().any(|r| {
        r.left_return_projection == path || r.right_return_projection == path
    });
    let affects = |field: &[PlaceProjection]| field == path || (linked && context(field) == tag);
    facts.constants.iter().any(|f| affects(&f.return_projection))
        || facts.return_conditions.iter().any(|f| affects(&f.return_projection))
}

/// 呼び出し時点の値と条件だけを転記し、逆向きに伝わる等式や変位を含めない。
pub(super) fn copy_input_facts(aliases: &mut RawCellAddressAliases, input: &Place, field: &Place) {
    if input == field {
        return;
    }
    let mut facts = I32AliasFacts::default();
    for source in aliases.scalar_aliases_for(input) {
        facts.extend(aliases.i32_facts.facts_with_replaced_prefix(&source, field));
    }
    aliases.clear_scalar_facts(field);
    aliases.i32_facts.extend(facts);
}

/// 所有領域や生のアドレスの別名が既にある場合にも、条件が届く範囲を確認する。
pub(super) fn local(aliases: &RawCellAddressAliases, output: &Place, field: &Place) -> bool {
    let Some(path) = field.suffix_after(output) else { return false };
    let tag = context(path);
    tag.is_empty() || aliases.scalar_aliases_for(field).iter().all(|alias| {
        alias.suffix_after(output).is_some_and(|path| context(path) == tag)
    })
}
