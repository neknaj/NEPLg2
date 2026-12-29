//! 呼び出しに渡る関数値の定義を、実引数から逆向きに求める。
//! ここでは再計算のための依存辺だけを作る。各呼び出しで実際に使う
//! 候補は、代入順と分岐を反映した FunctionAliasTable から取得する。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use crate::resource::model::{
    visit_ops_with_prefix, Place, ResourceCallTarget, ResourceFunction, ResourceOp,
};

pub(super) fn argument_targets(function: &ResourceFunction, targets: &mut BTreeSet<String>) {
    let mut sources: BTreeMap<&Place, Vec<&Place>> = BTreeMap::new();
    let mut values = BTreeMap::new();
    let mut pending = Vec::new();
    for block in &function.blocks {
        visit_ops_with_prefix(&block.ops, &mut |_, op| match op {
            ResourceOp::Call { target: ResourceCallTarget::User { .. }, args, .. } => {
                pending.extend(args);
            }
            ResourceOp::FunctionValue { output, identity, .. } => {
                values.insert(output, identity);
            }
            ResourceOp::Read { source, output, .. }
            | ResourceOp::Move { source, output, .. }
            | ResourceOp::DeclareLocal { place: output, initializer: Some(source), .. }
            | ResourceOp::Assign { target: output, value: source, .. } => {
                sources.entry(output).or_default().push(source);
            }
            ResourceOp::Branch { output, then_value, else_value, .. } => {
                sources.entry(output).or_default().extend([then_value, else_value]);
            }
            ResourceOp::Match { output, arms, .. } => {
                sources.entry(output).or_default().extend(arms.iter().map(|arm| &arm.value));
            }
            _ => {}
        });
    }
    let mut visited = BTreeSet::new();
    while let Some(place) = pending.pop() {
        if !visited.insert(place) {
            continue;
        }
        if let Some(value) = values.get(place) {
            targets.insert(value.symbol.clone());
        }
        if let Some(inputs) = sources.get(place) {
            pending.extend(inputs.iter().copied());
        }
    }
}
