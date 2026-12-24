use alloc::string::String;
use alloc::vec::Vec;

use crate::ast::Visibility;
use crate::diagnostic::Diagnostic;
use crate::hir::{HirExpr, HirFunction};
use crate::span::Span;
use crate::types::{EnumVariantInfo, TypeId};

use super::struct_shape::StructConstructorShape;

/// Discards have separate storage and ownership, but no source-level name.
pub(super) fn local_name(name: &str, span: Span) -> String {
    if name == "_" {
        alloc::format!("#discard_{}_{}", span.file_id.0, span.start)
    } else {
        String::from(name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StructConstructorPolicy {
    Public,
    RawMemoryBoundaryOnly(RestrictedStructConstructor),
    OwnerBackedAggregateBoundaryOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RestrictedStructConstructor {
    OwnerToken,
    RawPointer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScalarMatchKind {
    I32,
    U8,
    Bool,
    Char,
}

#[derive(Debug)]
pub(super) struct CheckedFunction {
    pub(super) function: HirFunction,
    pub(super) diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone)]
pub(super) struct EnumInfo {
    pub(super) ty: TypeId,
    pub(super) visibility: Visibility,
    pub(super) span: Span,
    pub(super) type_params: Vec<TypeId>,
    pub(super) variants: Vec<EnumVariantInfo>,
}

#[derive(Debug, Clone)]
pub(super) struct StructInfo {
    pub(super) ty: TypeId,
    pub(super) visibility: Visibility,
    pub(super) span: Span,
    pub(super) type_params: Vec<TypeId>,
    pub(super) fields: Vec<TypeId>,
    pub(super) field_names: Vec<String>,
    pub(super) constructor_shape: StructConstructorShape,
    pub(super) constructor_policy: StructConstructorPolicy,
}

#[derive(Debug, Clone)]
pub(super) enum FieldIdx {
    Index(usize),
    Name(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum AssignKind {
    Let,
    Set,
    AddrOf(bool),
    Deref,
}

#[derive(Debug, Clone)]
pub(super) struct StackEntry {
    pub(super) ty: TypeId,
    pub(super) expr: HirExpr,
    pub(super) type_args: Vec<TypeId>,
    pub(super) assign: Option<AssignKind>,
    /// Source の `@name` から直接作られた関数値かどうかを保持する。
    ///
    /// `HirExprKind::FnValue` は期待型による暗黙 coercion でも使われるため、
    /// 明示的な関数参照だけを受け付ける compiler-known primitive ではこの値を検査する。
    pub(super) explicit_function_ref: bool,
    pub(super) auto_call: bool,
}
