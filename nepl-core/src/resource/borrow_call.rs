use alloc::vec::Vec;

use super::borrow_check::ResourceBorrowCheckEngine;
use super::borrow_state::BorrowTable;
use super::function_alias::FunctionAliasTable;
use super::model::{BorrowKind, Place, PlaceRoot, ResourceCallTarget};
use super::place_utils::{place_with_suffix, push_unique_place};
use super::summary::BorrowTokenReturnSummary;
use crate::span::Span;

fn propagate_return_paths(
    borrows: &mut BorrowTable,
    summary: &BorrowTokenReturnSummary,
    output: &Place,
    args: &[Place],
    unique_callee: bool,
) {
    // フィールド同士の交換を含め、入力はすべて呼び出し直前の状態から取得する。
    let mut stores = Vec::new();
    let mut overwritten = Vec::new();
    for path in &summary.paths {
        let Some(index) = path.destination else {
            continue;
        };
        let Some(argument) = args.get(index) else {
            continue;
        };
        let place = place_with_suffix(argument, &path.output, path.output_ty);
        let targets = borrows.deref_targets(&place);
        if unique_callee && path.replaces && targets.len() == 1 {
            push_unique_place(&mut overwritten, &targets[0]);
        }
        for target in targets {
            stores.push((path, target));
        }
    }
    let mut pending = Vec::new();
    let returns = summary
        .paths
        .iter()
        .filter(|path| path.destination.is_none())
        .map(|path| {
            (
                path,
                place_with_suffix(output, &path.output, path.output_ty),
            )
        });
    for (path, to) in returns.chain(stores) {
        let Some(argument) = args.get(path.parameter) else {
            continue;
        };
        let from = place_with_suffix(argument, &path.input, path.input_ty);
        let kind = if path.mutable {
            BorrowKind::Unique
        } else {
            BorrowKind::Shared
        };
        if !path.reborrowed || !borrows.collect_reborrows(&from, &to, kind, &mut pending) {
            borrows.collect_read(&from, &to, &mut pending);
        }
    }
    for target in overwritten {
        borrows.overwrite(&target);
    }
    borrows.apply_bindings(pending);
}

pub(super) fn propagate_call_return_token(
    borrows: &mut BorrowTable,
    engine: &mut ResourceBorrowCheckEngine<'_>,
    span: Span,
    output: &Place,
    target: &ResourceCallTarget,
    args: &[Place],
) {
    let ResourceCallTarget::User { name, .. } = target else {
        return;
    };
    let Some(summary) = engine.summaries.get(name) else {
        return;
    };
    engine.check_slot_call(borrows, &summary.slot_writes, args, span);
    propagate_return_paths(borrows, summary, output, args, true);
}

pub(super) fn propagate_indirect_call_return_token(
    borrows: &mut BorrowTable,
    function_aliases: &FunctionAliasTable,
    engine: &mut ResourceBorrowCheckEngine<'_>,
    span: Span,
    output: &Place,
    callee: &Place,
    args: &[Place],
) {
    let functions = function_aliases.function_symbols(callee);
    if functions.is_empty() {
        propagate_unknown_indirect_call_return_token(borrows, output, args);
        return;
    }
    let unique_callee = functions.len() == 1;
    for function in functions {
        if let Some(summary) = engine.summaries.get(function) {
            engine.check_slot_call(borrows, &summary.slot_writes, args, span);
            propagate_return_paths(borrows, summary, output, args, unique_callee);
        }
    }
}

pub(super) fn release_call_temporary_argument_tokens(
    borrows: &mut BorrowTable,
    output: &Place,
    args: &[Place],
) {
    for arg in args
        .iter()
        .filter(|arg| *arg != output && matches!(arg.root, PlaceRoot::Temporary(_)))
    {
        borrows.release_token_tree(arg);
    }
}

fn propagate_unknown_indirect_call_return_token(
    borrows: &mut BorrowTable,
    output: &Place,
    args: &[Place],
) {
    for arg in args.iter().filter(|arg| arg.ty == output.ty) {
        borrows.copy_or_move_token_tree(arg, output, true);
    }
}
