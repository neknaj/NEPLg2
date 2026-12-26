extern crate alloc;

use alloc::string::String;

use crate::diagnostic_codes::{
    DiagnosticCode, EffectDiagnosticCode, ResourceDiagnosticCode, ResourceLowerDiagnosticCode,
    ResourceRawDiagnosticCode,
};
use crate::span::Span;

use super::model::{
    ExternalIoOp, NondetOp, Place, PrivateCacheOp, PrivateEffectRegion, PrivateStateOp,
    RawAddressAliasKind, RawAddressViewKind, RawMemoryOp, UnknownEffectReason,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceEffectBoundaryDiagnostic {
    SummaryLimit(super::summary_limit::ResourceSummaryLimit),
    ImpureCallInPureFunction {
        function: String,
        call: ResourceEffectCallKind,
        span: Span,
    },
    UnsafeMemoryInPureFunction {
        function: String,
        operation: RawMemoryOp,
        span: Span,
    },
    PrivateStateInPureFunction {
        function: String,
        operation: PrivateStateOp,
        region: PrivateEffectRegion,
        span: Span,
    },
    PrivateCacheInPureFunction {
        function: String,
        operation: PrivateCacheOp,
        region: PrivateEffectRegion,
        span: Span,
    },
    PrivateCacheOutsideBoundary {
        function: String,
        operation: PrivateCacheOp,
        region: PrivateEffectRegion,
        span: Span,
    },
    PrivateCacheRegionEscape {
        function: String,
        region: PrivateEffectRegion,
        place: Place,
        span: Span,
    },
    RawMemoryFunctionValueOutsideBoundary {
        operation: RawMemoryOp,
        span: Span,
    },
    RawMemoryOutsideBoundary {
        function: String,
        operation: RawMemoryOp,
        span: Span,
    },
    RawAddressViewOutsideBoundary {
        function: String,
        kind: RawAddressViewKind,
        span: Span,
    },
    RawAddressAliasOutsideBoundary {
        function: String,
        kind: RawAddressAliasKind,
        span: Span,
    },
    CheckedMemPtrOutsideBoundary {
        function: String,
        operation: RawMemoryOp,
        argument_index: usize,
        place: Place,
        span: Span,
    },
    RawAddressEscapeFromInternalAlloc {
        function: String,
        operation: RawMemoryOp,
        place: Place,
        origin_span: Span,
        span: Span,
    },
    UnknownEffect {
        function: String,
        reason: UnknownEffectReason,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceEffectCallKind {
    Direct { name: String },
    ExternalIo { operation: ExternalIoOp },
    Nondet { operation: NondetOp },
    Indirect,
}

impl ResourceEffectBoundaryDiagnostic {
    pub fn diagnostic_code(&self) -> DiagnosticCode {
        match self {
            ResourceEffectBoundaryDiagnostic::SummaryLimit(_) => {
                DiagnosticCode::Resource(ResourceDiagnosticCode::SummaryLimit)
            }
            ResourceEffectBoundaryDiagnostic::ImpureCallInPureFunction { .. }
            | ResourceEffectBoundaryDiagnostic::UnsafeMemoryInPureFunction { .. }
            | ResourceEffectBoundaryDiagnostic::PrivateStateInPureFunction { .. }
            | ResourceEffectBoundaryDiagnostic::PrivateCacheInPureFunction { .. } => {
                DiagnosticCode::Effect(EffectDiagnosticCode::PureCallsImpure)
            }
            ResourceEffectBoundaryDiagnostic::PrivateCacheOutsideBoundary { .. }
            | ResourceEffectBoundaryDiagnostic::RawMemoryFunctionValueOutsideBoundary { .. }
            | ResourceEffectBoundaryDiagnostic::RawMemoryOutsideBoundary { .. }
            | ResourceEffectBoundaryDiagnostic::RawAddressViewOutsideBoundary { .. }
            | ResourceEffectBoundaryDiagnostic::RawAddressAliasOutsideBoundary { .. }
            | ResourceEffectBoundaryDiagnostic::CheckedMemPtrOutsideBoundary { .. } => {
                DiagnosticCode::Resource(ResourceDiagnosticCode::Raw(
                    ResourceRawDiagnosticCode::MemoryOutsideBoundary,
                ))
            }
            ResourceEffectBoundaryDiagnostic::RawAddressEscapeFromInternalAlloc { .. } => {
                DiagnosticCode::Resource(ResourceDiagnosticCode::Raw(
                    ResourceRawDiagnosticCode::IdentityEscape,
                ))
            }
            ResourceEffectBoundaryDiagnostic::PrivateCacheRegionEscape { .. } => {
                DiagnosticCode::Resource(ResourceDiagnosticCode::Raw(
                    ResourceRawDiagnosticCode::IdentityEscape,
                ))
            }
            ResourceEffectBoundaryDiagnostic::UnknownEffect { .. } => DiagnosticCode::Resource(
                ResourceDiagnosticCode::Lower(ResourceLowerDiagnosticCode::Incomplete),
            ),
        }
    }
}
