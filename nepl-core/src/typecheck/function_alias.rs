//! 関数の定義を指す別名は可視な全候補の定義と型引数を保持する。
//! 変数に格納された関数値の束縛には通常の所有権規則を適用する。

pub(super) mod local;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::vec::Vec;

use crate::ast::{FnAlias, Ident, Visibility};
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::ResolveDiagnosticCode;
use crate::resolve::ImportResolution;
use crate::types::TypeCtx;

use super::binding_rules::prepare_function;
use super::diagnostics::resolve_error;
use super::env::{BindingKind, Env};
use super::name_lookup::{unavailable_callable, visible_callables, visible_name};

/// 宣言順に登録し、未解決の参照だけを依存先の登録後に再試行する。
/// 既に解決した参照を後続の定義で変更しない。長い別名列も再帰を使わず処理する。
pub(super) fn visit(
    aliases: &[&FnAlias],
    imports: &ImportResolution,
    mut install: impl FnMut(usize) -> bool,
) -> Vec<usize> {
    let mut pending = Vec::new();
    let mut waiting = BTreeMap::new();
    for (i, alias) in aliases.iter().enumerate() {
        if !install(i) {
            pending.push(i);
            let target = &alias.target;
            for name in imports.iter_unqualified_lookup_names(target.span.file_id.0, &target.name) {
                waiting.entry(name).or_insert_with(Vec::new).push(i);
            }
        }
    }
    if pending.is_empty() {
        return pending;
    }
    let mut unresolved: BTreeSet<_> = pending.iter().copied().collect();
    let mut cursor = 0;
    while cursor < pending.len() {
        let i = pending[cursor];
        cursor += 1;
        if unresolved.contains(&i) && install(i) {
            unresolved.remove(&i);
            if let Some(dependents) = waiting.get(aliases[i].name.name.as_str()) {
                pending.extend_from_slice(dependents);
            }
        }
    }
    unresolved.into_iter().collect()
}

pub(super) fn declare(
    env: &mut Env,
    imports: &ImportResolution,
    ctx: &mut TypeCtx,
    diagnostics: &mut Vec<Diagnostic>,
    aliases: &[&FnAlias],
    reserved: impl Fn(&str) -> bool,
) {
    let unresolved = visit(aliases, imports, |i| {
        let alias = aliases[i];
        let name = &alias.name;
        if reserved(&name.name) {
            diagnostics.push(resolve_error(
                ResolveDiagnosticCode::ItemNameConflict,
                "name already used by another item",
                name.span,
            ));
            return true;
        }
        let targets = visible_callables(env, imports, ctx, &alias.target)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        if targets.is_empty() {
            return false;
        }
        for mut binding in targets {
            let BindingKind::Func { arity, type_param_bounds, .. } = &binding.kind else {
                continue;
            };
            if !prepare_function(
                diagnostics, env, imports, ctx, name, alias.no_shadow, *arity, binding.ty,
                type_param_bounds,
            ) {
                break;
            }
            binding.name.clone_from(&name.name);
            binding.span = name.span;
            binding.visibility = if env.scopes.len() == 1 { alias.vis } else { Visibility::Private };
            binding.no_shadow = alias.no_shadow;
            let _ = env.insert_local(binding);
        }
        true
    });
    if unresolved.is_empty() {
        return;
    }
    report_unresolved(env, imports, diagnostics, aliases, &unresolved);
    if let Some(scope) = env.scopes.last_mut() {
        for i in unresolved {
            let alias = aliases[i];
            scope.unavailable.push((alias.name.clone(), alias.vis));
        }
    }
}

/// 解決できない別名列には終端の欠落または閉路がある。
/// 各列を一度だけたどり、参照元に同じ診断を重ねない。
fn report_unresolved(
    env: &Env,
    imports: &ImportResolution,
    diagnostics: &mut Vec<Diagnostic>,
    aliases: &[&FnAlias],
    unresolved: &[usize],
) {
    let mut by_name = BTreeMap::new();
    for &i in unresolved {
        by_name.entry(aliases[i].name.name.as_str()).or_insert_with(Vec::new).push(i);
    }
    let dependency = |id: &Ident| {
        imports.iter_unqualified_lookup_names(id.span.file_id.0, &id.name).find_map(|name| {
            by_name.get(name)?.iter().copied().find(|&i| {
                let alias = aliases[i];
                visible_name(imports, id, &alias.name.name, alias.name.span, alias.vis)
            })
        })
    };
    let mut visited = BTreeSet::new();
    let mut missing = BTreeSet::new();
    let mut path = Vec::<usize>::new();
    for &start in unresolved {
        let mut i = start;
        path.clear();
        loop {
            let alias = aliases[i];
            let target = &alias.target;
            if !visited.insert(i) {
                if let Some(first) = path.iter().position(|&j| j == i) {
                    let mut diagnostic = resolve_error(
                        ResolveDiagnosticCode::AliasTargetNotFound,
                        format!("the alias `{}` refers back to itself", alias.name.name),
                        target.span,
                    );
                    for &j in &path[first + 1..] {
                        diagnostic = diagnostic.with_secondary_label(
                            aliases[j].target.span,
                            Some("this reference continues the cycle".into()),
                        );
                    }
                    diagnostics.push(diagnostic.with_help(
                        "make one alias refer to a function with a body",
                    ));
                }
                break;
            }
            path.push(i);
            if let Some(next) = dependency(target) {
                i = next;
                continue;
            }
            if !unavailable_callable(env, imports, target)
                && missing.insert((target.span.file_id.0, target.name.as_str()))
            {
                diagnostics.push(resolve_error(
                    ResolveDiagnosticCode::AliasTargetNotFound,
                    format!("cannot find a function named `{}` for this alias", target.name),
                    target.span,
                ).with_help("check the function name and its visibility in this scope"));
            }
            break;
        }
    }
}
