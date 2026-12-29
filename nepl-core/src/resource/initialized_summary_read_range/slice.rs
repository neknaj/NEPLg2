//! 共有借用を経由する読み出しで、同じ仮引数の長さが与える範囲を照合する。
//! 経路の条件は読み出し時点で収集し、初期化範囲は呼び出し元で検査する。

use super::{
    CountTerm, I32ValueCondition, Operand, RawCellAddressAliases,
    RawCellInitializationVariantParamRequirement, ReadByteCount, ReadGuard,
    ResourceI32RelationOp, ResourceLocal, SummaryOffset, SummaryProjection, TypeCtx,
};

impl RawCellInitializationVariantParamRequirement {
    pub(in crate::resource) fn capture_related_length(
        &mut self,
        types: &TypeCtx,
        params: &[ResourceLocal],
        aliases: &RawCellAddressAliases,
    ) {
        use CountTerm::{Direct, Projected};
        use ResourceI32RelationOp::{Eq, Le};

        match self.byte_count.as_ref() {
            Some(ReadByteCount::Value(term)) => {
                let (Projected { parameter, .. } | Direct(Operand::Parameter(parameter))) = term
                    else { return };
                if *parameter == self.param_index {
                    return;
                }
                if let Some(length) = term.related_length(types, params, aliases, self.param_index, Eq) {
                    self.byte_count = Some(ReadByteCount::Equal(length, term.clone()));
                }
            }
            Some(ReadByteCount::Difference(Direct(end), Direct(start)))
                if self.slice_base(*end, *start).is_some() =>
            {
                if let Some(limit) = Direct(*end).related_length(types, params, aliases, self.param_index, Le) {
                    self.byte_count = Some(ReadByteCount::BoundedSlice {
                        end: *end,
                        start: *start,
                        limit,
                    });
                }
            }
            _ => {}
        }
    }

    /// 読み出し先が base + start、長さが end - start であることを照合する。
    /// 異なる添字や、加算・乗算を含む変位には上限を適用しない。
    fn slice_base(&self, end: Operand, start: Operand) -> Option<usize> {
        use ReadGuard::{Relation, Value};
        use ResourceI32RelationOp::{Ge, Gt, Le, Lt};
        use SummaryProjection::{Deref, StorageOffset};

        let base = match (self.suffix.as_slice(), start) {
            ([base @ .., StorageOffset(SummaryOffset::Symbolic { place }), Deref],
                Operand::Parameter(i)) if place.parameter_index == i && place.suffix.is_empty() => base,
            ([base @ .., StorageOffset(SummaryOffset::Known(n)), Deref],
                Operand::Literal(i)) if usize::try_from(i).ok() == Some(*n) => base,
            ([base @ .., Deref], Operand::Literal(0)) => base,
            _ => return None,
        };
        let nonnegative = self.guards.iter().any(|guard| matches!(*guard,
            Value(i, I32ValueCondition::NonNegative | I32ValueCondition::Positive) if i == start
        ));
        let ordered = self.guards.iter().any(|guard| matches!(*guard,
            Relation(i, Lt | Le, j) | Relation(j, Gt | Ge, i) if i == start && j == end
        ));
        (nonnegative && ordered).then_some(base.len())
    }

    pub(in crate::resource) fn enclosing_read(&self) -> Option<Self> {
        let ReadByteCount::BoundedSlice {
            end, start, limit: limit @ CountTerm::Projected { parameter, .. },
        } = self.byte_count.as_ref()? else { return None };
        if *parameter != self.param_index {
            return None;
        }
        let base = self.slice_base(*end, *start)?;
        Some(self.range_read(base, ReadByteCount::Value(limit.clone())))
    }
}
