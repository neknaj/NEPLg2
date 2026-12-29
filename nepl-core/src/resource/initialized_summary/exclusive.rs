//! 所有者の排他借用を関数へ渡すとき、借用中のメタデータ更新と
//! 所有領域への書き込みを区別する。関数の本体を確認できない経路は除く。

use alloc::collections::BTreeSet;
use alloc::vec::Vec;
use crate::resource::model::{visit_ops_with_prefix, Place, PlaceProjection, ResourceCallTarget, ResourceOp, ResourceTerminator};
use crate::types::{TypeCtx, TypeKind};
use super::RawCellInitializationFunctionSummaryIndex;

impl RawCellInitializationFunctionSummaryIndex<'_> {
    /// 一時的な排他借用を直接受け取る関数と、その先で排他借用を受け取る
    /// すべての関数を確認する。循環する呼び出しの本体は一度だけ検査する。
    pub(in crate::resource) fn preserves_owner_fields(
        &self,
        types: &TypeCtx,
        caller: &str,
        borrow: &Place,
    ) -> bool {
        let Some(inputs) = self.read_inputs(caller) else { return false };
        let mut pending = Vec::new();
        for block in &inputs.function().blocks {
            visit_ops_with_prefix(&block.ops, &mut |_, op| {
                if let ResourceOp::Call { target: ResourceCallTarget::User { name, .. }, args, .. } = op {
                    if args.contains(borrow) {
                        pending.push(name.as_str());
                    }
                }
            });
        }
        if pending.len() != 1 {
            return false;
        }
        let exclusive = |arg: &Place| {
            let ty = types.resolve_named_type_id(types.resolve_id(arg.ty));
            matches!(types.get_ref(ty), TypeKind::Reference(_, true))
        };
        let mut visited = BTreeSet::new();
        while let Some(name) = pending.pop() {
            if !visited.insert(name) {
                continue;
            }
            let Some(inputs) = self.read_inputs(name) else { return false };
            for block in &inputs.function().blocks {
                if matches!(block.terminator, ResourceTerminator::RawBody { .. }) {
                    return false;
                }
                let mut preserved = true;
                visit_ops_with_prefix(&block.ops, &mut |_, op| match op {
                    ResourceOp::Assign { target, .. } => {
                        preserved &= !target.projections.contains(&PlaceProjection::Deref);
                    }
                    ResourceOp::Call { target, args, .. } if args.iter().any(exclusive) => {
                        if let ResourceCallTarget::User { name, .. } = target {
                            pending.push(name.as_str());
                        } else {
                            preserved = false;
                        }
                    }
                    ResourceOp::IndirectCall { args, .. } | ResourceOp::RawMemory { args, .. }
                    | ResourceOp::Construct { inputs: args, .. } => {
                        preserved &= !args.iter().any(exclusive);
                    }
                    _ => {}
                });
                if !preserved {
                    return false;
                }
            }
        }
        true
    }
}
