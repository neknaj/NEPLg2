//! 再帰呼び出しを通じて引き継ぐメモリ位置の近似。
extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use crate::types::TypeId;

use super::summary_projection::{SummaryOffset, SummaryProjection};

/// 型と射影、倍率、変位が一定なら、呼び出し元の仮引数番号の候補は有限である。
/// 射影後の番号を要約に保持し、異なる実引数にはそれぞれの初期化を要求する。
fn scalar_read_shape(offset: &SummaryOffset) -> Option<(TypeId, &[SummaryProjection], usize, i64)> {
    let (place, scale, shift) = match offset {
        SummaryOffset::Symbolic { place } => (place, 1, 0),
        SummaryOffset::ScaledSymbolic { place, scale } => (place, *scale, 0),
        SummaryOffset::Offset { place, offset } => (place, 1, *offset),
        SummaryOffset::ScaledOffset {
            place,
            offset,
            scale,
        } => (place, *scale, *offset),
        SummaryOffset::Known(_) | SummaryOffset::Unknown => return None,
    };
    Some((place.ty, &place.suffix, scale, shift))
}

/// 再帰のたびに位置が変化する場合、特定の位置の初期化と容量の確認だけでは
/// すべてのアクセスを保証できない。同一位置を引き継ぐ場合は、正確な射影を保持する。
pub(super) fn widen_recursive_access(
    source: &[SummaryProjection],
    suffix: &mut Vec<SummaryProjection>,
) {
    if source == suffix.as_slice() {
        return;
    }
    let mut old_offsets = source.iter().filter_map(|projection| match projection {
        SummaryProjection::StorageOffset(offset) => Some(offset),
        _ => None,
    });
    for projection in suffix.iter_mut() {
        if let SummaryProjection::StorageOffset(offset) = projection {
            let prior = old_offsets.next();
            if prior == Some(&*offset) {
                continue;
            }
            if let Some(shape) = prior.and_then(scalar_read_shape) {
                if scalar_read_shape(offset) == Some(shape)
                    || matches!(offset, SummaryOffset::Known(_))
                {
                    continue;
                }
            }
            *offset = SummaryOffset::Unknown;
        }
    }
    // 再帰的な構造体の参照をさらにたどる経路も有限長の条件に集約する。
    let depth = |path: &[SummaryProjection]| {
        path.iter()
            .filter(|p| !matches!(p, SummaryProjection::StorageOffset(_)))
            .count()
    };
    if depth(suffix) > depth(source) {
        suffix.clear();
        suffix.push(SummaryProjection::StorageOffset(SummaryOffset::Unknown));
        suffix.push(SummaryProjection::Deref);
    }
}

/// 依存先から並ぶ DFS の帰り順を逆にたどり、逆辺を使って強連結成分を求める。
/// 再帰を含む成分の内部だけで読み出し位置を集約する。計算量は O(V + E) である。
pub(super) fn recursive_components(order: &[usize], dependents: &[Vec<usize>]) -> Vec<usize> {
    let mut components = vec![usize::MAX; dependents.len()];
    let mut stack = Vec::new();
    for &root in order.iter().rev() {
        if components[root] != usize::MAX {
            continue;
        }
        components[root] = root;
        stack.push(root);
        while let Some(index) = stack.pop() {
            for &caller in &dependents[index] {
                if components[caller] == usize::MAX {
                    components[caller] = root;
                    stack.push(caller);
                }
            }
        }
    }
    components
}
