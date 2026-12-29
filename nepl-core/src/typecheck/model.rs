use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use crate::ast::Visibility;
use crate::diagnostic::Diagnostic;
use crate::hir::{HirExpr, HirFunction};
use crate::span::Span;
use crate::types::{EnumVariantInfo, TypeId};

use super::env::Binding;
use super::struct_shape::StructConstructorShape;

pub(super) use crate::hir::local_name;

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
    pub(super) declared_in_source: bool,
    pub(super) constructor_shape: StructConstructorShape,
    pub(super) constructor_policy: StructConstructorPolicy,
}

impl StructInfo {
    /// 読み込んだ宣言の所有権制約は複製を禁止する根拠になる。
    /// 処理系のメモリ操作を許可する型の認定は、定義元の検査で別途行う。
    pub(super) fn has_imported_owner_restriction(&self) -> bool {
        !self.declared_in_source
            && self.constructor_policy
                == StructConstructorPolicy::RawMemoryBoundaryOnly(RestrictedStructConstructor::OwnerToken)
    }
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

#[derive(Debug, Clone, Default)]
pub(super) enum EntryOrigin {
    #[default]
    Implicit,
    Explicit,
    /// 型注釈のない文字リテラルだけが、引数や代入先の型に応じて整数になる。
    CharLiteral,
    /// 既定の型で記録した整数。候補を選ぶまで値を表現できる他の型も受理する。
    IntegerLiteral,
    /// 名前解決で可視性と型引数の個数を確認した、直接呼び出しの候補を保持する。
    CallCandidates(Box<[Binding]>),
    /// 各候補を結果型で一意に識別できる場合、外側の呼び出しで診断の関連を検査する。
    AmbiguousResults(Box<[TypeId]>),
    /// 型変数を介して結果型に対応する文字。もう一方の引数の結果型と照合する。
    AmbiguousCharacter { literal: Span, results: Box<[TypeId]> },
    /// 後続の引数が型を決める場合は、呼び出しの引数がそろうまで候補を保持する。
    Overloaded {
        explicit: bool,
        candidates: Box<[Binding]>,
    },
}

impl From<bool> for EntryOrigin {
    fn from(explicit: bool) -> Self {
        if explicit {
            Self::Explicit
        } else {
            Self::Implicit
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct StackEntry {
    pub(super) ty: TypeId,
    pub(super) expr: HirExpr,
    pub(super) type_args: Vec<TypeId>,
    pub(super) assign: Option<AssignKind>,
    pub(super) origin: EntryOrigin,
    pub(super) auto_call: bool,
}
