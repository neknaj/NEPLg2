use super::initialized_alias::RawCellAddressAliases;
use super::model::{Place, ResourceExprKind};
use super::owner_check::ResourceOwnerCheckEngine;

impl ResourceOwnerCheckEngine<'_> {
    pub(super) fn check_expr(
        &mut self,
        raw_aliases: &mut RawCellAddressAliases,
        kind: ResourceExprKind,
        output: &Place,
    ) {
        match kind {
            ResourceExprKind::LiteralI32(value) => raw_aliases.set_i32_value(output, value),
            ResourceExprKind::LiteralStrBytes(bytes) => {
                raw_aliases.clear(output);
                super::initialized_str_layout::record_literal_length(
                    self.types, raw_aliases, output, bytes,
                );
            }
            ResourceExprKind::LayoutSizeOf(ty) => raw_aliases.set_i32_type_size(output, ty),
            ResourceExprKind::LocalRead
            | ResourceExprKind::Call
            | ResourceExprKind::IndirectCall
            | ResourceExprKind::Intrinsic
            | ResourceExprKind::Branch
            | ResourceExprKind::Match
            | ResourceExprKind::Construct => {}
            ResourceExprKind::Literal
            | ResourceExprKind::FunctionValue
            | ResourceExprKind::Loop
            | ResourceExprKind::Block
            | ResourceExprKind::Let
            | ResourceExprKind::Set
            | ResourceExprKind::Deref
            | ResourceExprKind::Drop => raw_aliases.clear(output),
            ResourceExprKind::Borrow => {}
        }
    }
}
