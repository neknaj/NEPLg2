//! 構築した値の読み出し長を、実際にそのフィールドへ渡した引数までたどる。
//! 空の結果を返す枝には入力の長さとの等式がない。条件付きの別名は
//! 事前条件の候補にだけ使い、等式や初期化済み範囲としては登録しない。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use crate::resource::initialized_alias_flow_apply::direct_return_mappings;
use crate::resource::model::{
    visit_ops_with_prefix, AggregateKind, ResourceCallTarget, ResourceMatchBindMode,
    ResourceOp, ResourceTerminator,
};
use crate::resource::owner_summary_owner_token_type::type_contains_owner_token;
use crate::resource::place_utils::{construct_aggregate_field_place, place_with_suffix};
use crate::resource::variant_name::{match_pattern_variant_name, variant_names_match};
use super::{
    CountTerm, Operand, Place, PlaceProjection, RawCellAddressAliases, ReadByteCount,
    ReadInputs, ResourceCheckEngine,
};

pub(super) fn input_count(
    engine: &ResourceCheckEngine<'_>,
    inputs: Option<&ReadInputs<'_>>,
    aliases: &RawCellAddressAliases,
    args: &[Place],
    count: &ReadByteCount,
) -> Option<CountTerm> {
    let term = match count {
        ReadByteCount::Value(term)
        | ReadByteCount::OwnedPrefix(term)
        | ReadByteCount::Difference(term, CountTerm::Direct(Operand::Literal(0))) => term,
        _ => return None,
    };
    let CountTerm::Projected { parameter, .. } = term else { return None };
    let inputs = inputs?;
    let arg = args.get(*parameter)?;
    if inputs.repeated(arg) || engine.types.is_copy(arg.ty)
        || !type_contains_owner_token(engine.types, arg.ty)
    {
        return None;
    }
    let requested = term.instantiate(engine.types, Some(inputs), args)?;
    let mut trace = Trace { engine, remaining: 16 };
    let source = trace.source(inputs, requested)??;
    let param = &inputs.function().params[source.parameter];
    let place = place_with_suffix(&param.place, &source.path, engine.types.i32());
    if source.path.iter().any(|step| matches!(step, PlaceProjection::EnumPayload { .. })) {
        return CountTerm::payload_length(engine.types, param, source.parameter, &place);
    }
    CountTerm::capture(engine.types, &inputs.function().params, inputs, aliases, &place)
}

#[derive(PartialEq, Eq)]
struct Source {
    parameter: usize,
    path: Vec<PlaceProjection>,
}

struct Trace<'a, 'b> {
    engine: &'a ResourceCheckEngine<'b>,
    remaining: usize,
}

impl Trace<'_, '_> {
    /// 内側の None は空の長さまたは該当する列挙子の不在を表す。
    /// 不明な定義、異なる出自、再帰による探索上限では推論を打ち切る。
    fn source(&mut self, inputs: &ReadInputs<'_>, requested: Place) -> Option<Option<Source>> {
        self.remaining = self.remaining.checked_sub(1)?;
        let function = inputs.function();
        let [block] = function.blocks.as_slice() else { return None };
        let mut defs = BTreeMap::new();
        visit_ops_with_prefix(&block.ops, &mut |_, op| {
            let mut define = |p: &Place| {
                defs.entry(p.root.clone()).and_modify(|slot| *slot = None).or_insert(Some(op));
            };
            match op {
                ResourceOp::DeclareLocal { place, .. } => define(place),
                ResourceOp::Match { output, arms, .. } => {
                    define(output);
                    for bind in arms.iter().filter_map(|arm| arm.bind_local.as_ref()) {
                        define(bind);
                    }
                }
                ResourceOp::Read { output, .. } | ResourceOp::Move { output, .. }
                | ResourceOp::Borrow { output, .. } | ResourceOp::Construct { output, .. }
                | ResourceOp::Branch { output, .. } | ResourceOp::Call { output, .. } => {
                    define(output);
                }
                _ => {}
            }
        });
        let types = self.engine.types;
        let mut result = None;
        let mut work = vec![requested];
        let mut seen = BTreeSet::new();
        while let Some(value) = work.pop() {
            if !seen.insert(value.clone()) || inputs.operand(&value) == Some(Operand::Literal(0)) {
                continue;
            }
            if inputs.repeated(&value) || seen.len() > defs.len().saturating_mul(2) + 1 {
                return None;
            }
            if let Some((parameter, path)) = function.params.iter().enumerate().find_map(|(i, p)| {
                (!p.mutable).then(|| value.suffix_after(&p.place).map(|path| (i, path)))?
            }) {
                let current = Source { parameter, path: path.to_vec() };
                if result.as_ref().is_some_and(|earlier| *earlier != current) {
                    return None;
                }
                result = Some(current);
                continue;
            }
            let project = |p: &Place, path: &[PlaceProjection]| place_with_suffix(p, path, types.i32());
            match (*defs.get(&value.root)?)? {
                ResourceOp::DeclareLocal { place, mutable: false, initializer: Some(init), .. } => {
                    work.push(project(init, value.suffix_after(place)?));
                }
                ResourceOp::Read { source, output, .. } | ResourceOp::Move { source, output, .. } => {
                    work.push(project(source, value.suffix_after(output)?));
                }
                ResourceOp::Borrow { source, output, .. } => {
                    let [PlaceProjection::Deref, path @ ..] = value.suffix_after(output)? else {
                        return None;
                    };
                    work.push(project(source, path));
                }
                ResourceOp::Branch { output, then_value, else_value, .. } => {
                    let path = value.suffix_after(output)?;
                    work.push(project(then_value, path));
                    work.push(project(else_value, path));
                }
                ResourceOp::Match { output, arms, scrutinee, scrutinee_is_borrow_target, .. } => {
                    if let Some(path) = value.suffix_after(output) {
                        work.extend(arms.iter().map(|arm| project(&arm.value, path)));
                    } else {
                        let (arm, path) = arms.iter().find_map(|arm| {
                            Some((arm, value.suffix_after(arm.bind_local.as_ref()?)?))
                        })?;
                        if *scrutinee_is_borrow_target
                            || matches!(arm.bind_mode, Some(ResourceMatchBindMode::Borrowed { .. }))
                        {
                            return None;
                        }
                        let variant = match_pattern_variant_name(&arm.pattern)?;
                        let payload = scrutinee.clone().with_projection(
                            PlaceProjection::EnumPayload { variant }, arm.bind_local.as_ref()?.ty,
                        );
                        work.push(project(&payload, path));
                    }
                }
                ResourceOp::Construct { output, kind, inputs, .. } => {
                    if let (AggregateKind::Enum { variant, .. },
                        [PlaceProjection::EnumPayload { variant: selected }, ..]) =
                        (kind, value.suffix_after(output)?)
                    {
                        if !variant_names_match(variant, selected) {
                            continue;
                        }
                    }
                    work.push(inputs.iter().enumerate().find_map(|(i, input)| {
                        let field = construct_aggregate_field_place(output, kind, i, input);
                        Some(project(input, value.suffix_after(&field)?))
                    })?);
                }
                ResourceOp::Call { output, target, args, .. } => {
                    let ResourceCallTarget::User { name, scalar: None, .. } = target else {
                        return None;
                    };
                    let path = value.suffix_after(output)?;
                    if let Some(summary) = self.engine.i32_scalar_summaries.get(name) {
                        if summary.facts.constants.iter().any(|fact| {
                            fact.return_projection == path && fact.value == 0
                        }) {
                            continue;
                        }
                        if let Some(alias) = summary.facts.aliases.iter().find(|a| {
                            a.return_projection == path
                        }) {
                            work.push(project(args.get(alias.parameter_index)?, &alias.parameter_projection));
                            continue;
                        }
                    }
                    let before = work.len();
                    for mapping in direct_return_mappings(
                        None, output, target, args, self.engine.raw_alias_summaries, types,
                    ) {
                        if mapping.target == value && types.resolve_id(mapping.source.ty) == types.i32() {
                            work.push(mapping.source);
                        }
                    }
                    if before == work.len() {
                        let body = self.engine.raw_init_summaries.read_inputs(name)?;
                        let [block] = body.function().blocks.as_slice() else { return None };
                        let ResourceTerminator::Return { value: Some(base), .. } = &block.terminator else {
                            return None;
                        };
                        if let Some(origin) = self.source(body, project(base, path))? {
                            work.push(project(args.get(origin.parameter)?, &origin.path));
                        }
                    }
                }
                _ => return None,
            }
        }
        Some(result)
    }
}
