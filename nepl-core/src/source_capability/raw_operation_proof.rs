use alloc::collections::BTreeSet;

use crate::effects::{raw_body_memory_operations, MemoryOverload, RawBodyMemoryOp, RawMemoryOp};
use crate::hir::HirBody;
use crate::source_capability::raw_body_operation_compat::raw_body_operation_supports_boundary;
use crate::source_capability::raw_operation_compat::raw_memory_operation_supports_boundary;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::source_capability) enum RawOperationBoundaryContract {
    None,
    RawMemoryOperation(RawMemoryOp),
    Overloaded(MemoryOverload),
}

impl RawOperationBoundaryContract {
    /// 同名のメモリ操作では、本体が実行する操作から幅を一意に決定する。
    /// 両方の幅を使う処理や、メモリ操作の根拠がない関数は境界に含めない。
    pub(in crate::source_capability) fn proven_operation(
        self,
        supports: impl Fn(RawMemoryOp) -> bool,
    ) -> Option<RawMemoryOp> {
        match self {
            Self::None => None,
            Self::RawMemoryOperation(operation) => supports(operation).then_some(operation),
            Self::Overloaded(kind) => {
                let (byte, word) = kind.operations();
                match (supports(byte), supports(word)) {
                    (true, false) => Some(byte),
                    (false, true) => Some(word),
                    _ => None,
                }
            }
        }
    }
}

/// ソース上の権限は同一関数の全ターゲットを含む。
/// 型検査で選択した本体に同じ操作が存在し、異なる操作を伴わないことを確認する。
pub(crate) fn selected_raw_body_supports_operation(body: &HirBody, operation: RawMemoryOp) -> bool {
    let instructions = raw_body_memory_operations(body);
    !instructions.is_empty()
        && instructions
            .into_iter()
            .all(|op| raw_body_operation_supports_boundary(op, operation))
}

#[derive(Debug, Clone, Default)]
pub(in crate::source_capability) struct RawOperationFunctionEvidence {
    operations: BTreeSet<RawMemoryOp>,
    raw_body_operations: BTreeSet<RawBodyMemoryOp>,
}

impl RawOperationFunctionEvidence {
    pub(in crate::source_capability) fn insert_operation(&mut self, operation: RawMemoryOp) {
        self.operations.insert(operation);
    }

    pub(in crate::source_capability) fn insert_raw_body_operation(
        &mut self,
        operation: RawBodyMemoryOp,
    ) {
        self.raw_body_operations.insert(operation);
    }

    pub(in crate::source_capability) fn supports_operation(&self, operation: RawMemoryOp) -> bool {
        self.operations
            .iter()
            .copied()
            .any(|evidence| raw_memory_operation_supports_boundary(evidence, operation))
            || self
                .raw_body_operations
                .iter()
                .copied()
                .any(|evidence| raw_body_operation_supports_boundary(evidence, operation))
    }
}
