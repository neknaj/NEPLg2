extern crate alloc;

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use crate::span::Span;
use crate::types::TypeCtx;

use super::condition_fact::{condition_fact_truth, constant_condition_truth};
use super::initialized::ResourceCheckEngine;
use super::initialized_alias::RawCellAddressAliases;
use super::model::{
    CellState, Place, PlaceRoot, RawMemoryOp, ResourceFunction, ResourceId, ResourceOp,
};
use super::place_utils::{place_is_never, places_overlap};
use super::report::{ResourceCheckDiagnostic, ResourceCheckOperation};

impl ResourceCheckEngine<'_> {
    pub(super) fn push_unavailable(
        &mut self,
        operation: ResourceCheckOperation,
        place: &Place,
        state: CellState,
        span: Span,
    ) {
        self.diagnostics
            .push(ResourceCheckDiagnostic::CellUnavailable {
                function: String::from(self.function),
                operation,
                place: place.clone(),
                state,
                span,
                moved_at: Vec::new(),
            });
    }
}

/// 失敗した式から派生する一時値と局所束縛を追跡する。移動を生じた位置は
/// 再初期化と分岐の到達可能性を考慮して選択する。
pub(super) fn retain_primary_cell_diagnostics(
    function: &ResourceFunction,
    types: &TypeCtx,
    diagnostics: &mut Vec<ResourceCheckDiagnostic>,
) {
    if diagnostics.is_empty() {
        return;
    }
    let mut trace = DiagnosticTrace {
        types,
        diagnostics,
        failed: BTreeSet::new(),
        secondary: BTreeSet::new(),
    };
    for block in &function.blocks {
        trace.visit(&block.ops, &mut PathOrigins::default());
    }
    let failed = trace.failed;
    let secondary = trace.secondary;
    let mut position = 0;
    diagnostics.retain(|diagnostic| {
        let derived = secondary.contains(&position);
        position += 1;
        if derived {
            return false;
        }
        !matches!(diagnostic, ResourceCheckDiagnostic::CellUnavailable {
            place,
            state: CellState::Uninit,
            ..
        } if failed_temporary(place, &failed))
    });
}

fn failed_temporary(place: &Place, failed: &BTreeSet<ResourceId>) -> bool {
    place.projections.is_empty()
        && matches!(place.root, PlaceRoot::Temporary(id) if failed.contains(&id))
}

/// 移動元の候補は経路の和集合である。初期化の失敗から派生したと断定
/// できる束縛は、合流点に到達するすべての経路に共通するものに限る。
#[derive(Clone, Default)]
struct PathOrigins<'a> {
    moves: Vec<(&'a Place, Span)>,
    failed_locals: BTreeSet<&'a PlaceRoot>,
}

impl<'a> PathOrigins<'a> {
    fn reset(&mut self, target: &Place) {
        self.moves
            .retain(|(source, _)| source.suffix_after(target).is_none());
        self.failed_locals.remove(&target.root);
    }

    fn merge_seed(&self) -> Self {
        Self {
            moves: Vec::new(),
            failed_locals: self.failed_locals.clone(),
        }
    }

    fn merge(&mut self, other: Self) {
        self.failed_locals
            .retain(|root| other.failed_locals.contains(root));
        for site in other.moves {
            if !self.moves.contains(&site) {
                self.moves.push(site);
            }
        }
    }
}

struct DiagnosticTrace<'a> {
    types: &'a TypeCtx,
    diagnostics: &'a mut [ResourceCheckDiagnostic],
    failed: BTreeSet<ResourceId>,
    secondary: BTreeSet<usize>,
}

impl DiagnosticTrace<'_> {
    /// 失敗した一時値を消費できず、局所変数が未初期化のまま残った
    /// 宣言だけを選択する。初期化式のない宣言は独立して検査する。
    fn failed_initializer(&self, initializer: &Place, span: Span) -> bool {
        failed_temporary(initializer, &self.failed)
            && self.diagnostics.iter().any(|diagnostic| {
                matches!(diagnostic,
                    ResourceCheckDiagnostic::CellUnavailable {
                        operation: ResourceCheckOperation::DeclareInitializer,
                        place,
                        state: CellState::Uninit,
                        span: at,
                        ..
                    } if place == initializer && *at == span
                )
            })
    }

    fn access_failed<'a>(
        &mut self,
        sites: &mut PathOrigins<'a>,
        source: &'a Place,
        operation: ResourceCheckOperation,
        span: Span,
    ) -> bool {
        let mut failed = failed_temporary(source, &self.failed);
        let mut track = false;
        for (index, diagnostic) in self.diagnostics.iter_mut().enumerate() {
            let ResourceCheckDiagnostic::CellUnavailable {
                operation: access,
                place,
                state,
                span: at,
                moved_at,
                ..
            } = diagnostic
            else {
                continue;
            };
            let direct = *access == operation && *at == span && place == source;
            failed |= direct;
            if direct
                && matches!(state, CellState::Uninit)
                && sites.failed_locals.contains(&source.root)
            {
                self.secondary.insert(index);
            }
            if matches!(state, CellState::Moved | CellState::MaybeMoved)
                && matches!(source.root, PlaceRoot::Local(_))
                && places_overlap(place, source)
            {
                track = true;
                if direct {
                    for &(prior, origin) in &sites.moves {
                        if places_overlap(prior, source)
                            && origin != span
                            && !moved_at.iter().any(|(_, at)| *at == origin)
                        {
                            moved_at.push((prior.clone(), origin));
                        }
                    }
                }
            }
        }
        if track
            && !failed
            && !span.is_empty()
            && (operation == ResourceCheckOperation::Move
                || (operation == ResourceCheckOperation::Read && !self.types.is_copy(source.ty)))
        {
            sites.reset(source);
            sites.moves.push((source, span));
        }
        failed
    }

    fn visit<'a>(&mut self, ops: &'a [ResourceOp], sites: &mut PathOrigins<'a>) {
        use ResourceCheckOperation as Access;

        for op in ops {
            let output = match op {
                ResourceOp::DeclareLocal {
                    place,
                    initializer,
                    span,
                    ..
                } => {
                    sites.reset(place);
                    if matches!(place.root, PlaceRoot::Local(_))
                        && initializer
                            .as_ref()
                            .is_some_and(|value| self.failed_initializer(value, *span))
                    {
                        sites.failed_locals.insert(&place.root);
                    }
                    continue;
                }
                ResourceOp::EndScope { locals, .. } => {
                    for local in locals {
                        sites.reset(local);
                    }
                    continue;
                }
                ResourceOp::Assign { target, value, .. } => {
                    if !failed_temporary(value, &self.failed) {
                        sites.reset(target);
                    }
                    continue;
                }
                ResourceOp::Read {
                    source,
                    output,
                    span,
                } if self.access_failed(sites, source, Access::Read, *span) => output,
                ResourceOp::Move {
                    source,
                    output,
                    span,
                } if self.access_failed(sites, source, Access::Move, *span) => output,
                ResourceOp::Borrow {
                    source,
                    output,
                    span,
                    ..
                } if self.access_failed(sites, source, Access::Borrow, *span) => output,
                ResourceOp::RawMemory {
                    operation: RawMemoryOp::Load | RawMemoryOp::LoadU8,
                    output,
                    span,
                    ..
                } if !span.is_empty()
                    && self.diagnostics.iter().any(|d| {
                        matches!(d,
                            ResourceCheckDiagnostic::CellUnavailable {
                                operation: Access::RawMemoryLoadCell | Access::RawMemoryLoadAddress,
                                span: at, ..
                            } if at == span
                        )
                    }) =>
                {
                    output
                }
                ResourceOp::IndirectCall { callee, output, .. }
                    if failed_temporary(callee, &self.failed) =>
                {
                    output
                }
                ResourceOp::Call { args, output, .. }
                | ResourceOp::IndirectCall { args, output, .. }
                | ResourceOp::RawMemory { args, output, .. }
                | ResourceOp::Construct {
                    inputs: args,
                    output,
                    ..
                } if args.iter().any(|arg| failed_temporary(arg, &self.failed)) => output,
                ResourceOp::Branch {
                    condition,
                    condition_fact,
                    then_ops,
                    else_ops,
                    then_value,
                    else_value,
                    output,
                    ..
                } => {
                    let truth = condition_fact.as_ref().and_then(|fact| {
                        condition_fact_truth(&RawCellAddressAliases::default(), fact)
                    });
                    let mut failed = failed_temporary(condition, &self.failed);
                    let mut merged = sites.merge_seed();
                    for (guard, body, value) in
                        [(true, then_ops, then_value), (false, else_ops, else_value)]
                    {
                        if truth == Some(!guard) {
                            continue;
                        }
                        let mut branch = sites.clone();
                        self.visit(body, &mut branch);
                        if !place_is_never(self.types, value) {
                            merged.merge(branch);
                            failed |= failed_temporary(value, &self.failed);
                        }
                    }
                    *sites = merged;
                    if !failed {
                        continue;
                    }
                    output
                }
                ResourceOp::Loop {
                    condition_ops,
                    condition_fact,
                    body_ops,
                    ..
                } => {
                    self.visit(condition_ops, sites);
                    if condition_fact.as_ref().and_then(constant_condition_truth) == Some(false) {
                        continue;
                    }
                    let mut iteration = sites.clone();
                    self.visit(body_ops, &mut iteration);
                    sites.merge(iteration);
                    continue;
                }
                ResourceOp::Match {
                    scrutinee,
                    arms,
                    output,
                    ..
                } => {
                    let mut merged = sites.merge_seed();
                    let mut failed = failed_temporary(scrutinee, &self.failed);
                    for arm in arms {
                        let mut branch = sites.clone();
                        if let Some(local) = &arm.bind_local {
                            branch.reset(local);
                        }
                        self.visit(&arm.ops, &mut branch);
                        if !place_is_never(self.types, &arm.value) {
                            merged.merge(branch);
                            failed |= failed_temporary(&arm.value, &self.failed);
                        }
                    }
                    *sites = merged;
                    if !failed {
                        continue;
                    }
                    output
                }
                _ => continue,
            };
            if let PlaceRoot::Temporary(id) = output.root {
                self.failed.insert(id);
            }
        }
    }
}
