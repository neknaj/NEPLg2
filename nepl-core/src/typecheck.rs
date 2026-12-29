extern crate alloc;
#[cfg(not(target_os = "none"))]
extern crate std;

mod ascription;
mod assignment_apply;
mod binding_rules;
mod block_check;
mod body_prefix;
mod call_binding_lookup;
mod call_expectations;
mod call_pipe;
mod call_reduction;
mod call_resolution;
mod captures;
mod compiler_memory_type;
mod constructor_access;
mod constructor_apply;
pub(crate) use constructor_access::ConstructorChecks;
mod context;
mod control_apply;
mod control_special;
mod copy_capability;
mod diagnostics;
mod driver;
mod driver_entry;
mod driver_span;
mod effect_check;
mod env;
mod extern_import;
mod field_access;
mod field_apply;
mod function_alias;
mod function_apply;
mod function_boundaries;
mod function_check;
mod function_ref;
mod generic_call_constraints;
mod hir_finalize;
mod hir_visit;
pub(crate) use hir_visit::visit as visit_function_exprs;
mod initializers;
mod indirect_apply;
mod integer;
mod layout_query;
mod match_check;
mod match_owner;
mod materializer;
mod memo_call;
mod memory_operation;
mod model;
mod name_lookup;
mod overload_candidate;
mod overload_diagnostic;
mod overload_narrowing;
mod overload_selection;
mod prefix_check;
mod public_signature;
mod public_surface;
mod selected_call_apply;
mod signature;
pub(crate) use signature::has_declared_function_symbol;
mod struct_shape;
mod syntax_helpers;
mod trait_bound_apply;
mod trait_call_apply;
mod trait_check;
mod traits;
mod type_argument_inference;
mod type_expectation;
mod type_expr;
use crate::intrinsic_kinds::{
    CoreIntrinsicKind, CoreIntrinsicResultKind, FieldAccessorKind, ScalarIntrinsicKind,
    ScalarIntrinsicType,
};
use context::BlockChecker;
use function_check::check_function;
use model::{AssignKind, FieldIdx, ScalarMatchKind, StackEntry};
use traits::BoundEnv;

pub use body_prefix::BodyPrefixStats;
pub(crate) use body_prefix::{BodySession, CheckedBodies};
pub(crate) use driver::typecheck_in_session;
pub use driver::{
    typecheck, typecheck_with_materialized_public_surfaces,
    typecheck_with_materialized_public_surfaces_and_test_mode, typecheck_with_test_mode,
    MaterializedPublicSurfaceInput, TypeCheckResult,
};
pub use materializer::{
    PublicSurfaceMaterializeReject, PublicSurfaceMaterializeRejectReason,
    PublicSurfaceMaterializeReport,
};
pub use public_signature::{
    TypedPublicSignatureEntry, TypedPublicSignatureKind, TypedPublicSignatureTable,
};
pub(crate) use public_surface::public_callable_signature_hash;
pub use public_surface::{
    materialized_callable_symbol_for_link_symbol, public_callable_link_symbol_stable_hash,
    PublicCallableLinkSymbol, PublicCallableSurface, PublicEffect, PublicEnumSurface,
    PublicEnumVariantSurface, PublicFieldAccessorKind, PublicFieldSurface, PublicImplKind,
    PublicImplSurface, PublicNominalTypeIdentity, PublicNominalTypeKind,
    PublicStructConstructorPolicy, PublicStructSurface, PublicSurfaceMaterializerBlocker,
    PublicSurfaceMaterializerBlockerReason, PublicSurfaceShape, PublicTraitCapability,
    PublicTraitIdentity, PublicTraitMethodSurface, PublicTraitRef, PublicTraitSurface,
    PublicTypeParam, PublicTypeParamBoundTarget, PublicTypeParamBounds, PublicTypeParamRef,
    PublicTypeTerm, TypedPublicSurfaceEntry, TypedPublicSurfaceTable,
};
