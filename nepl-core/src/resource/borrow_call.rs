use super::borrow_state::BorrowTable;
use super::function_alias::FunctionAliasTable;
use super::model::{BorrowKind, Place, PlaceRoot, ResourceCallTarget};
use super::place_utils::place_with_suffix;
use super::summary::{BorrowTokenReturnSummary, BorrowTokenReturnSummaryIndex};

fn propagate_return_paths(
    borrows: &mut BorrowTable,
    summary: &BorrowTokenReturnSummary,
    output: &Place,
    args: &[Place],
) {
    for path in &summary.paths {
        let Some(argument) = args.get(path.parameter) else {
            continue;
        };
        let from = place_with_suffix(argument, &path.input, path.input_ty);
        let to = place_with_suffix(output, &path.output, path.output_ty);
        let kind = if path.mutable {
            BorrowKind::Unique
        } else {
            BorrowKind::Shared
        };
        if !borrows.reborrow(&from, &to, kind) {
            borrows.copy_or_move_token_tree(&from, &to, true);
        }
    }
}

pub(super) fn propagate_call_return_token(
    borrows: &mut BorrowTable,
    summaries: &BorrowTokenReturnSummaryIndex<'_>,
    output: &Place,
    target: &ResourceCallTarget,
    args: &[Place],
) {
    let ResourceCallTarget::User { name, .. } = target else {
        return;
    };
    let Some(summary) = summaries.get(name) else {
        return;
    };
    propagate_return_paths(borrows, summary, output, args);
}

pub(super) fn propagate_indirect_call_return_token(
    borrows: &mut BorrowTable,
    function_aliases: &FunctionAliasTable,
    summaries: &BorrowTokenReturnSummaryIndex<'_>,
    output: &Place,
    callee: &Place,
    args: &[Place],
) {
    let functions = function_aliases.function_symbols(callee);
    if functions.is_empty() {
        propagate_unknown_indirect_call_return_token(borrows, output, args);
        return;
    }
    for function in functions {
        if let Some(summary) = summaries.get(function) {
            propagate_return_paths(borrows, summary, output, args);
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
