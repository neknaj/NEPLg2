use alloc::vec::Vec;

use super::effect_summary::ParameterReturn;
use super::effect_summary_seed::ParameterReturnSummaries;
use super::function_alias::FunctionAliasTable;
use super::model::{AggregateKind, Place, PlaceProjection};
use super::place_utils::{
    construct_aggregate_field_place, place_with_suffix, projection_result_type, push_unique_place,
    reference_target_place, replace_place_prefix,
};
use crate::types::{TypeCtx, TypeId, TypeKind};

#[derive(Clone)]
pub(super) struct ParameterSeedAliases<'a> {
    parameter: &'a Place,
    types: Option<&'a TypeCtx>,
    calls: ParameterReturnSummaries<'a>,
    entries: Vec<ParameterSeedAlias>,
    pub(super) functions: FunctionAliasTable,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ParameterSeedAlias {
    alias: Place,
    source: Place,
}

impl<'a> ParameterSeedAliases<'a> {
    pub(super) fn new(
        parameter: &'a Place,
        types: Option<&'a TypeCtx>,
        calls: ParameterReturnSummaries<'a>,
    ) -> Self {
        Self {
            parameter,
            types,
            calls,
            entries: Vec::new(),
            functions: FunctionAliasTable::default(),
        }
    }

    /// 収集した射影は解析候補である。実際の戻り値との対応は候補ごとに本体を検査して確定する。
    pub(super) fn collect_sources(&self, place: &Place, places: &mut Vec<Place>) {
        self.each_source(place, |source| push_unique_place(places, &source));
    }

    fn each_source(&self, place: &Place, mut visit: impl FnMut(Place)) {
        let mut project = |alias: &Place, base: &Place| {
            let Some(suffix) = place.suffix_after(alias) else {
                return;
            };
            if let Some(ty) = self.projected_type(base, suffix, place.ty) {
                visit(place_with_suffix(base, suffix, ty));
            }
        };
        project(self.parameter, self.parameter);
        for entry in &self.entries {
            project(&entry.alias, &entry.source);
        }
    }

    /// 別名の由来をたどる際は、射影を適用する側の型を用いる。
    /// 分岐で合流した値のうち、具体型に存在しないフィールドや列挙型の
    /// ペイロードを除外する。型が未確定の位置と生メモリの参照は候補に残す。
    fn projected_type(
        &self,
        base: &Place,
        suffix: &[PlaceProjection],
        fallback: TypeId,
    ) -> Option<TypeId> {
        let Some(types) = self.types else {
            return Some(fallback);
        };
        let mut ty = base.ty;
        for projection in suffix {
            let resolved = types.resolve_named_type_id(ty);
            let mut head = resolved;
            if let TypeKind::Apply { base, .. } = types.get_ref(head) {
                head = types.resolve_named_type_id(*base);
            }
            if matches!(types.get_ref(head), TypeKind::Var(_) | TypeKind::Named(_))
                || matches!(projection, PlaceProjection::StorageOffset(_))
                || matches!(projection, PlaceProjection::Deref)
                    && !matches!(types.get_ref(head), TypeKind::Reference(_, _))
            {
                return Some(fallback);
            }
            ty = projection_result_type(types, resolved, projection)?;
        }
        let resolved = types.resolve_named_type_id(ty);
        if matches!(
            types.get_ref(resolved),
            TypeKind::Var(_) | TypeKind::Named(_)
        ) {
            return Some(fallback);
        }
        Some(ty)
    }

    /// 引数の一部を取り出す場合も、その部分を含む構造体全体を移す場合も対応を保つ。
    fn append_copies(&self, source: &Place, target: &Place, copies: &mut Vec<ParameterSeedAlias>) {
        self.each_source(source, |source| {
            copies.push(ParameterSeedAlias {
                alias: target.clone(),
                source,
            })
        });
        for entry in &self.entries {
            if entry.alias.projections.len() > source.projections.len() {
                if let Some(mut alias) = replace_place_prefix(&entry.alias, source, target) {
                    let suffix = &alias.projections[target.projections.len()..];
                    let Some(ty) = self.projected_type(target, suffix, alias.ty) else {
                        continue;
                    };
                    alias.ty = ty;
                    copies.push(ParameterSeedAlias {
                        alias,
                        source: entry.source.clone(),
                    });
                }
            }
        }
    }

    pub(super) fn record_copy(&mut self, source: &Place, target: &Place) {
        if source == target {
            return;
        }
        let mut copies = Vec::new();
        self.append_copies(source, target, &mut copies);
        self.clear(target);
        self.entries.extend(copies);
        self.functions.copy_alias(source, target);
    }

    pub(super) fn record_borrow(&mut self, source: &Place, output: &Place) {
        let target = reference_target_place(output, source.ty);
        self.record_copy(source, &target);
    }

    pub(super) fn record_construct(
        &mut self,
        output: &Place,
        kind: &AggregateKind,
        inputs: &[Place],
    ) {
        self.clear(output);
        for (index, input) in inputs.iter().enumerate() {
            let alias = construct_aggregate_field_place(output, kind, index, input);
            self.record_copy(input, &alias);
        }
    }

    pub(super) fn record_call(
        &mut self,
        name: &str,
        args: &[Place],
        output: &Place,
        places: &mut Vec<Place>,
    ) {
        self.record_returns(self.calls.get(name), args, output, places);
    }

    pub(super) fn record_indirect_call(
        &mut self,
        callee: &Place,
        args: &[Place],
        output: &Place,
        places: &mut Vec<Place>,
    ) {
        let calls = self.calls;
        let returns = self
            .functions
            .function_symbols(callee)
            .into_iter()
            .flat_map(|name| calls.get(name))
            .collect::<Vec<_>>();
        self.record_returns(returns, args, output, places);
    }

    /// 実引数の一時変数から元の仮引数まで遡り、戻り値に対応する射影を後続の呼び出しに渡す。
    fn record_returns(
        &mut self,
        returns: impl IntoIterator<Item = &'a ParameterReturn>,
        args: &[Place],
        output: &Place,
        places: &mut Vec<Place>,
    ) {
        let mut copies = Vec::new();
        for mapping in returns {
            // 呼び出し側で追加する候補は引数に含まれる値の位置である。
            // アドレス演算の結果を引数の一部として連結すると、再帰のたびに
            // 同じオフセットが増える。演算の由来は本体の各命令から検査する。
            if mapping.source_projections.iter().any(|projection| {
                matches!(projection, PlaceProjection::StorageOffset(_))
            }) {
                continue;
            }
            let Some((source, alias)) = mapping.resolve(self.types, args, output) else {
                continue;
            };
            self.append_copies(&source, &alias, &mut copies);
        }
        copies.sort_unstable();
        copies.dedup();
        for copy in &copies {
            push_unique_place(places, &copy.source);
        }
        self.clear(output);
        self.entries.extend(copies);
    }

    /// 各分岐の値を同じ出力位置に移した後、候補を合併する。
    pub(super) fn merge_paths(&mut self, paths: Vec<Self>) {
        let mut functions = Vec::new();
        let mut entries = Vec::new();
        if paths.is_empty() {
            return;
        }
        for path in paths {
            functions.push(path.functions);
            entries.extend(path.entries);
        }
        entries.sort_unstable();
        entries.dedup();
        self.entries = entries;
        self.functions = FunctionAliasTable::merge_paths(&functions);
    }

    fn clear(&mut self, target: &Place) {
        self.entries.retain(|entry| {
            entry.alias.suffix_after(target).is_none()
                && target.suffix_after(&entry.alias).is_none()
        });
    }
}

#[cfg(test)]
#[path = "effect_summary_seed_alias_tests.rs"]
mod tests;
