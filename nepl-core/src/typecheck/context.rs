use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::ast::Effect;
use crate::compiler::{BuildProfile, CompileTarget};
use crate::diagnostic::Diagnostic;
use crate::hir::HirFunction;
use crate::resolve::ImportResolution;
use crate::source_map::SourceMap;
use crate::types::{TypeCtx, TypeId};

use super::env::Env;
use super::model::{EnumInfo, StructInfo};
use super::traits::{BoundEnv, ImplInfo, PendingTraitCheck, TraitInfo};
use super::type_expr::{LabelEnv, StringTable};
// ---------------------------------------------------------------------
// Block checker
// ---------------------------------------------------------------------

pub(super) struct BlockChecker<'a> {
    pub(super) ctx: &'a mut TypeCtx,
    pub(super) env: &'a mut Env,
    pub(super) labels: &'a mut LabelEnv,
    pub(super) string_table: &'a mut StringTable,
    pub(super) diagnostics: Vec<Diagnostic>,
    /// Each rejected call gets an independent type variable. Dependent calls can
    /// then consume it without trying to resolve another overload on missing input.
    pub(super) failed_call_results: Vec<TypeId>,
    pub(super) pending_trait_bound_checks: Vec<PendingTraitCheck>,
    pub(super) pending_struct_values: Vec<super::constructor_apply::PendingStructValue>,
    pub(super) current_effect: Effect,
    /// 複数の effect を受理する無名関数で、本体が要求する最小の effect を記録する。
    /// 候補の優先順位を決める current_effect は本体の走査順によらず一定とする。
    pub(super) inferred_effect: Option<Effect>,
    pub(super) enums: &'a BTreeMap<String, EnumInfo>,
    pub(super) structs: &'a BTreeMap<String, StructInfo>,
    pub(super) constructor_functions: &'a mut BTreeMap<String, HirFunction>,
    pub(super) type_param_bounds: BoundEnv,
    pub(super) import_resolution: &'a ImportResolution,
    pub(super) traits: &'a BTreeMap<String, TraitInfo>,
    pub(super) impls: &'a Vec<ImplInfo>,
    pub(super) generated_functions: &'a mut super::captures::NestedFunctions,
    pub(super) target: CompileTarget,
    pub(super) profile: BuildProfile,
    pub(super) test_mode: bool,
    pub(super) source_map: Option<&'a SourceMap>,
}
