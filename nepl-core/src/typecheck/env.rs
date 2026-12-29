use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{Effect, Ident, Visibility};
use crate::builtins::BuiltinKind;
use crate::function_identity::FunctionValueIdentity;
use crate::resolve::DefId;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::signature::{mangle_function_symbol_for_def, same_function_signature};
use super::{BoundEnv, FieldAccessorKind};
// ---------------------------------------------------------------------
// Environment
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Binding {
    pub(super) name: String,
    pub(super) ty: TypeId,
    pub(super) visibility: Visibility,
    pub(super) mutable: bool,
    pub(super) no_shadow: bool,
    pub(super) defined: bool,
    pub(super) span: Span,
    pub(super) kind: BindingKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ConstructorKind {
    Struct,
    EnumVariant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum BindingKind {
    /// Shadowed variables need distinct names after nested functions are lifted.
    Var(Option<String>),
    Func {
        /// 構築子の直接適用と、関数値を介した適用を同じ定義に結び付ける。
        constructor: Option<ConstructorKind>,
        def_id: Option<DefId>,
        symbol: String,
        effect: Effect,
        arity: usize,
        builtin: Option<BuiltinKind>,
        field_accessor: Option<FieldAccessorKind>,
        type_param_bounds: BoundEnv,
        /// Parameters fixed by enclosing functions, in lexical order. These
        /// are appended to the specialization key, never supplied by the user.
        inherited_type_args: Vec<TypeId>,
    },
}

impl Binding {
    /// 修飾名と短い名前で同じバリアントを選択する。直接適用では EnumConstruct を生成する。
    pub(super) fn enum_constructors(
        owner: &str,
        variant: &str,
        ty: TypeId,
        arity: usize,
        visibility: Visibility,
        span: Span,
        def_id: Option<DefId>,
    ) -> [Self; 2] {
        let symbol = alloc::format!("{owner}::{variant}");
        let constructor = |name| Self {
            name,
            ty,
            visibility,
            mutable: false,
            no_shadow: false,
            defined: true,
            span,
            kind: BindingKind::Func {
                constructor: Some(ConstructorKind::EnumVariant),
                def_id,
                symbol: symbol.clone(),
                effect: Effect::Pure,
                arity,
                builtin: None,
                field_accessor: None,
                type_param_bounds: BoundEnv::new(),
                inherited_type_args: Vec::new(),
            },
        };
        [constructor(variant.into()), constructor(symbol.clone())]
    }

    pub(super) fn hir_name(&self) -> &str {
        match &self.kind {
            BindingKind::Var(Some(local)) => local,
            _ => &self.name,
        }
    }
}

impl BindingKind {
    pub(super) fn constructor(&self) -> Option<ConstructorKind> {
        match self {
            BindingKind::Func { constructor, .. } => *constructor,
            BindingKind::Var(_) => None,
        }
    }

    pub(super) fn is_enum_variant(&self) -> bool {
        self.constructor() == Some(ConstructorKind::EnumVariant)
    }

    pub(super) fn is_var(&self) -> bool {
        matches!(self, BindingKind::Var(_))
    }

    pub(super) fn is_callable(&self) -> bool {
        matches!(self, BindingKind::Func { .. })
    }
}

/// callable binding を高階関数値として扱えない理由。
///
/// `.neplmeta` materializer で復元した callable は ABI symbol と型を持つが、現段階では
/// source body に対応する `DefId` を持たない。そのため通常の直接呼び出し候補としては
/// 使えても、`@name`、indirect call、`memo_call @name` のように関数値 identity を
/// 後段へ渡す経路では fail-closed に拒否する必要がある。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FunctionValueIdentityReject {
    NotCallable,
    UnresolvedIdentity,
}

/// callable binding から、Resource IR / backend へ渡せる解決済み関数値 identity を作る。
///
/// `FunctionValueIdentity` は単なる表示名ではなく、monomorphize、Resource IR summary、
/// `memo_call` の private cache namespace が参照する型付き identity である。`def_id=None`
/// の binding をここで許すと、body skip で復元した依存 callable が identity 必須経路へ
/// 紛れ込み、後段で backend unknown になるまで検出が遅れる。
pub(super) fn resolved_function_value_identity(
    binding: &Binding,
    function_ty: TypeId,
    mut type_args: Vec<TypeId>,
) -> Result<FunctionValueIdentity, FunctionValueIdentityReject> {
    let BindingKind::Func {
        symbol,
        def_id,
        effect,
        inherited_type_args,
        ..
    } = &binding.kind
    else {
        return Err(FunctionValueIdentityReject::NotCallable);
    };
    let Some(def_id) = *def_id else {
        return Err(FunctionValueIdentityReject::UnresolvedIdentity);
    };
    type_args.extend_from_slice(inherited_type_args);
    Ok(FunctionValueIdentity::new(
        symbol.clone(),
        Some(def_id),
        function_ty,
        *effect,
        type_args,
    ))
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Scope {
    /// An initializer can read the preceding binding of its own name.
    pub(super) initializing: Option<Span>,
    pub(super) values: Vec<Binding>,
    /// 解決エラーを既に報告した宣言。使用位置からの派生診断を防ぐ。
    pub(super) unavailable: Vec<(Ident, Visibility)>,
    callables: Vec<Binding>,
    /// 同名の関数の宣言位置を登録順に保持する。可視性と型制約は検索時に判定する。
    callable_indices: BTreeMap<String, Vec<usize>>,
    /// 元の名前が遮蔽されても、別名が参照する定義の本体は生成する。
    /// 名前解決への再登録を避け、定義位置による検索だけに使用する。
    alias_targets: BTreeMap<DefId, usize>,
}

impl Scope {
    fn index_callable(&mut self, index: usize) {
        let binding = &self.callables[index];
        self.callable_indices
            .entry(binding.name.clone())
            .or_default()
            .push(index);
        if let BindingKind::Func { def_id: Some(id), .. } = &binding.kind {
            if binding.defined && Some(*id) != DefId::from_span(binding.span) {
                self.alias_targets.insert(*id, index);
            }
        }
    }

    fn push_callable(&mut self, binding: Binding) {
        self.callables.push(binding);
        self.index_callable(self.callables.len() - 1);
    }

    fn remove_callables(&mut self, name: &str, matches: impl Fn(&Binding) -> bool) {
        if !self.callables_named(name).any(&matches) {
            return;
        }
        self.callables.retain(|b| b.name != name || !matches(b));
        // 同名の定義を置換すると、後続の異なる名前の位置も変わる。
        self.callable_indices.clear();
        self.alias_targets.clear();
        for i in 0..self.callables.len() {
            self.index_callable(i);
        }
    }

    pub(super) fn callables(&self) -> &[Binding] {
        &self.callables
    }

    pub(super) fn callables_named(&self, name: &str) -> impl DoubleEndedIterator<Item = &Binding> {
        self.callable_indices
            .get(name)
            .into_iter()
            .flatten()
            .map(|&i| &self.callables[i])
    }

    /// 別名で取り込んだ複数の候補も、元の宣言順で照合する。
    pub(super) fn shadow_candidates<'a>(
        &'a self,
        names: &'a [String],
    ) -> impl Iterator<Item = &'a Binding> {
        let mut indices = names
            .iter()
            .filter_map(|name| self.callable_indices.get(name))
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        if names.len() > 1 {
            indices.sort_unstable();
            indices.dedup();
        }
        self.values
            .iter()
            .rev()
            .filter(|b| names.contains(&b.name))
            .chain(indices.into_iter().rev().map(|i| &self.callables[i]))
    }
}

/// 登録後の大域スコープは関数本体の検査中もスナップショットと共有する。
/// 定義を変更するときだけ索引と束縛をまとめて複製する。局所スコープは直接保持する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ScopeStorage {
    Global(Arc<Scope>),
    Local(Scope),
}

impl core::ops::Deref for ScopeStorage {
    type Target = Scope;

    fn deref(&self) -> &Scope {
        match self {
            Self::Global(scope) => scope,
            Self::Local(scope) => scope,
        }
    }
}

impl core::ops::DerefMut for ScopeStorage {
    fn deref_mut(&mut self) -> &mut Scope {
        match self {
            Self::Global(scope) => Arc::make_mut(scope),
            Self::Local(scope) => scope,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Env {
    pub(super) scopes: Vec<ScopeStorage>,
}

impl Env {
    pub(super) fn new() -> Self {
        Self {
            scopes: vec![ScopeStorage::Global(Arc::default())],
        }
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(ScopeStorage::Local(Scope::default()));
    }

    pub(super) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub(super) fn insert_into_scope(scope: &mut Scope, binding: Binding) {
        if binding.kind.is_var() {
            scope.values.push(binding);
        } else {
            scope.push_callable(binding);
        }
    }

    pub(super) fn insert_global(&mut self, binding: Binding) {
        if let Some(scope) = self.scopes.first_mut() {
            Self::insert_into_scope(scope, binding);
        }
    }

    pub(super) fn remove_duplicate_func_in_file(
        &mut self,
        name: &str,
        ty: TypeId,
        type_param_bounds: &BoundEnv,
        span: Span,
        ctx: &TypeCtx,
    ) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.remove_callables(name, |b| {
                // 一つの別名宣言に含まれる候補同士は互いを隠さない。
                b.span != span && b.span.file_id == span.file_id
                    && b.kind.is_callable()
                    && same_callable_signature_and_bounds(ctx, b, ty, type_param_bounds)
            });
        }
    }

    pub(super) fn qualify_same_signature_func_symbols(
        &mut self,
        name: &str,
        ty: TypeId,
        ctx: &TypeCtx,
    ) -> bool {
        let Some(scope) = self.scopes.first_mut() else {
            return false;
        };
        if !scope.callable_indices.contains_key(name) {
            return false;
        }
        let scope: &mut Scope = scope;
        let mut found = false;
        for &i in scope.callable_indices.get(name).into_iter().flatten() {
            let binding = &mut scope.callables[i];
            if binding.kind.constructor().is_some()
                || !binding.kind.is_callable()
                || !same_function_signature(ctx, binding.ty, ty)
            {
                continue;
            }
            found = true;
            if let BindingKind::Func {
                symbol, builtin, ..
            } = &mut binding.kind
            {
                if builtin.is_none() {
                    *symbol = mangle_function_symbol_for_def(
                        &binding.name,
                        binding.ty,
                        ctx,
                        binding.span,
                    );
                }
            }
        }
        found
    }

    pub(super) fn insert_local(&mut self, mut binding: Binding) -> Result<(), ()> {
        if let BindingKind::Var(local) = &mut binding.kind {
            if self.scopes.iter().rev().any(|scope| {
                scope.values.iter().any(|outer| outer.name == binding.name)
            }) {
                *local = Some(alloc::format!(
                    "{}#{}_{}", binding.name, binding.span.file_id.0, binding.span.start
                ));
            }
        }
        if let Some(scope) = self.scopes.last_mut() {
            // 不変な値の前方参照用の仮束縛と、同じスコープの関数は共存する。
            // 仮束縛が初期化されるまでは可視な関数を参照できる。
            let duplicate = if binding.kind.is_var() {
                binding.defined && scope.values.iter().any(|v| v.name == binding.name)
            } else {
                scope.values.iter().any(|v| v.defined && v.name == binding.name)
            };
            if duplicate {
                return Err(());
            }
            Self::insert_into_scope(scope, binding);
        }
        Ok(())
    }

    /// HIR の局所変数名で束縛を検索し、同名の変数を区別する。
    pub(super) fn lookup_hir_value(&self, name: &str) -> Option<&Binding> {
        self.scopes.iter().rev().find_map(|scope| {
            scope
                .values
                .iter()
                .rev()
                .find(|binding| binding.defined && binding.hir_name() == name)
        })
    }

    pub(super) fn lookup_current_value(&self, name: &str) -> Option<&Binding> {
        self.scopes
            .last()
            .and_then(|scope| scope.values.iter().rev().find(|b| b.name == name))
    }

    /// バリアントの短い名前は呼び出し時の候補であり、型宣言の名前を占有しない。
    pub(super) fn lookup_declared_item(&self, name: &str) -> Option<&Binding> {
        // When resolving identifiers for reading, skip hoisted bindings
        // that are not yet defined. This prevents the RHS of a hoisted
        // `let` from accidentally seeing the placeholder binding.
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope
                .values
                .iter()
                .rev()
                .find(|b| b.name == name && b.defined)
                .or_else(|| {
                    scope
                        .callables_named(name)
                        .rev()
                        .find(|b| b.defined && !b.kind.is_enum_variant())
                })
            {
                return Some(b);
            }
        }
        None
    }

    pub(super) fn lookup_all_any_defined(&self, name: &str) -> Vec<&Binding> {
        for scope in self.scopes.iter().rev() {
            let mut items: Vec<&Binding> = scope
                .values
                .iter()
                .filter(|b| b.name == name && b.defined)
                .collect();
            items.extend(scope.callables_named(name).filter(|b| b.defined));
            if !items.is_empty() {
                return items;
            }
        }
        Vec::new()
    }

    pub(super) fn lookup_value(&self, name: &str) -> Option<&Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(value) = scope.values.iter().find(|b| b.defined && b.name == name) {
                return Some(value);
            }
            // 内側の関数宣言は、同名の外側の値を隠す。未定義の仮束縛は除く。
            if scope.callables_named(name).any(|b| b.defined) {
                break;
            }
        }
        None
    }

    pub(super) fn lookup_value_with_scope(&self, name: &str) -> Option<(&Binding, usize)> {
        for idx in (0..self.scopes.len()).rev() {
            let scope = &self.scopes[idx];
            if let Some(b) = scope
                .values
                .iter()
                .rev()
                .find(|b| b.name == name && b.defined)
            {
                return Some((b, idx));
            }
        }
        None
    }

    pub(super) fn lookup_all_callables(&self, name: &str) -> Vec<&Binding> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.callables_named(name))
            .filter(|b| b.defined)
            .collect()
    }

    pub(super) fn lookup_all_callables_by_symbol(&self, symbol: &str) -> Vec<&Binding> {
        let mut items = Vec::new();
        for scope in self.scopes.iter().rev() {
            for b in scope.callables.iter().filter(|b| {
                b.defined
                    && (b.kind.constructor().is_none() || b.name == symbol)
                    && matches!(
                        &b.kind,
                        BindingKind::Func { symbol: s, .. } if s == symbol
                    )
            }) {
                items.push(b);
            }
        }
        items
    }

    pub(super) fn lookup_callable_defined_at(&self, name: &str, span: Span) -> Option<&Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some(binding) = scope
                .callables_named(name)
                .rev()
                .find(|b| b.defined && b.span == span)
            {
                return Some(binding);
            }
        }
        let definition = DefId::from_span(span)?;
        self.scopes.iter().rev().find_map(|scope| {
            let index = *scope.alias_targets.get(&definition)?;
            scope.callables.get(index)
        })
    }

    pub(super) fn local_name(&self, name: &str, span: Span) -> String {
        self.lookup_current_value(name)
            .map(|binding| String::from(binding.hir_name()))
            .unwrap_or_else(|| super::model::local_name(name, span))
    }

    pub(super) fn lookup_func_symbol(
        &self,
        name: &str,
        ty: TypeId,
        span: Span,
        ctx: &TypeCtx,
    ) -> Option<String> {
        if let Some(binding) = self.lookup_callable_defined_at(name, span) {
            if same_function_signature(ctx, binding.ty, ty) {
                if let BindingKind::Func { symbol, .. } = &binding.kind {
                    return Some(symbol.clone());
                }
            }
        }
        for binding in self.lookup_all_callables(name) {
            if let BindingKind::Func { symbol, .. } = &binding.kind {
                if same_function_signature(ctx, binding.ty, ty) {
                    return Some(symbol.clone());
                }
            }
        }
        None
    }

    pub(super) fn lookup_mut(&mut self, name: &str) -> Option<&mut Binding> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(pos) = scope.values.iter().rposition(|b| b.name == name) {
                return scope.values.get_mut(pos);
            }
        }
        None
    }
}

pub(super) fn same_callable_signature_and_bounds(
    ctx: &TypeCtx,
    binding: &Binding,
    ty: TypeId,
    type_param_bounds: &BoundEnv,
) -> bool {
    if !same_function_signature(ctx, binding.ty, ty) {
        return false;
    }

    let BindingKind::Func {
        type_param_bounds: binding_bounds,
        ..
    } = &binding.kind
    else {
        return false;
    };

    if binding_bounds.is_empty() && type_param_bounds.is_empty() {
        return true;
    }
    let binding_type_params = match ctx.get(binding.ty) {
        TypeKind::Function { type_params, .. } => type_params,
        _ => Vec::new(),
    };
    let type_params = match ctx.get(ty) {
        TypeKind::Function { type_params, .. } => type_params,
        _ => Vec::new(),
    };

    binding_bounds.signature_equivalent(ctx, &binding_type_params, type_param_bounds, &type_params)
}

#[cfg(test)]
#[path = "env_tests.rs"]
mod tests;
