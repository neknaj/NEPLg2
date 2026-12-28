use alloc::string::String;

use crate::effects::{MemoryOverload, PrivateCacheOp, PrivateEffectRegion, RawBodyMemoryOp, RawMemoryOp};
use crate::resource_primitives::{CollectionSlotBorrowPrimitive, CollectionSlotLifecyclePrimitive};
use crate::source_map::{
    CompilerMemoryField, CompilerMemoryType, SourceCapabilities, SourceCapabilitySpan,
    SourceCapabilityUseSite,
};
use crate::span::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::source_capability) enum SourceCapabilityProofFact {
    RawMemoryStructuralBoundary,
    RawAddressViewBoundary,
    RawAddressAliasBoundary,
    OwnerTokenConstructBoundary,
    RawMemoryOperationBoundary(RawMemoryOp),
    MemoryCall(MemoryOverload),
    RawBodyMemoryOperationBoundary(RawBodyMemoryOp),
    OwnerAggregateFieldBoundary,
    OwnerAggregateConstructorBoundary(String),
    CompilerMemoryFieldBoundary(CompilerMemoryField),
    CompilerMemoryTypeDefinition(CompilerMemoryType),
    CollectionSlotLifecycleBoundary(CollectionSlotLifecyclePrimitive),
    CollectionSlotBorrowBoundary(CollectionSlotBorrowPrimitive),
    PrivateCacheBoundary {
        operation: PrivateCacheOp,
        region: PrivateEffectRegion,
    },
}

#[derive(Debug, Default)]
pub(in crate::source_capability) struct SourceCapabilityProof {
    capabilities: SourceCapabilities,
}

impl SourceCapabilityProof {
    pub(in crate::source_capability) fn into_source_capabilities(self) -> SourceCapabilities {
        self.capabilities
    }

    fn insert_use_site(&mut self, use_site: SourceCapabilityUseSite) {
        self.capabilities.insert_use_site(use_site);
    }

    fn site_span(span: Span) -> SourceCapabilitySpan {
        SourceCapabilitySpan::from_span(span)
    }

    pub(in crate::source_capability) fn insert_fact(
        &mut self,
        fact: SourceCapabilityProofFact,
        span: Span,
    ) {
        match fact {
            SourceCapabilityProofFact::RawMemoryStructuralBoundary => {
                self.insert_use_site(SourceCapabilityUseSite::RawMemoryStructuralBoundary {
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::RawAddressViewBoundary => {
                self.insert_use_site(SourceCapabilityUseSite::RawAddressViewBoundary {
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::RawAddressAliasBoundary => {
                self.insert_use_site(SourceCapabilityUseSite::RawAddressAliasBoundary {
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::OwnerTokenConstructBoundary => {
                self.insert_use_site(SourceCapabilityUseSite::OwnerTokenConstructBoundary {
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::RawMemoryOperationBoundary(operation) => {
                self.insert_use_site(SourceCapabilityUseSite::RawMemoryOperationBoundary {
                    operation,
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::MemoryCall(kind) => {
                self.insert_use_site(SourceCapabilityUseSite::MemoryCall {
                    kind,
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::RawBodyMemoryOperationBoundary(operation) => {
                self.insert_use_site(SourceCapabilityUseSite::RawBodyMemoryOperationBoundary {
                    operation,
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::OwnerAggregateFieldBoundary => {
                self.insert_use_site(SourceCapabilityUseSite::OwnerAggregateFieldBoundary {
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::OwnerAggregateConstructorBoundary(name) => {
                self.insert_use_site(SourceCapabilityUseSite::OwnerAggregateConstructorBoundary {
                    name,
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::CompilerMemoryFieldBoundary(field) => {
                self.insert_use_site(SourceCapabilityUseSite::CompilerMemoryFieldBoundary {
                    field,
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::CompilerMemoryTypeDefinition(memory_type) => {
                self.insert_use_site(SourceCapabilityUseSite::CompilerMemoryTypeDefinition {
                    memory_type,
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::CollectionSlotLifecycleBoundary(primitive) => {
                self.insert_use_site(SourceCapabilityUseSite::CollectionSlotLifecycleBoundary {
                    primitive,
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::CollectionSlotBorrowBoundary(primitive) => {
                self.insert_use_site(SourceCapabilityUseSite::CollectionSlotBorrowBoundary {
                    primitive,
                    span: Self::site_span(span),
                });
            }
            SourceCapabilityProofFact::PrivateCacheBoundary { operation, region } => {
                self.insert_use_site(SourceCapabilityUseSite::PrivateCacheBoundary {
                    operation,
                    region,
                    span: Self::site_span(span),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_cache_fact_builds_exact_use_site_capability() {
        let proven = Span::new(crate::span::FileId(7), 11, 19);
        let shifted = Span::new(crate::span::FileId(7), 12, 20);
        let mut proof = SourceCapabilityProof::default();

        proof.insert_fact(
            SourceCapabilityProofFact::PrivateCacheBoundary {
                operation: PrivateCacheOp::Lookup,
                region: PrivateEffectRegion::UnsealedIntrinsic,
            },
            proven,
        );

        let capabilities = proof.into_source_capabilities();
        assert!(capabilities.allows_private_cache_boundary_at(PrivateCacheOp::Lookup, proven));
        assert!(!capabilities.allows_private_cache_boundary_at(PrivateCacheOp::Insert, proven));
        assert!(!capabilities.allows_private_cache_boundary_at(PrivateCacheOp::Lookup, shifted));
    }
}
