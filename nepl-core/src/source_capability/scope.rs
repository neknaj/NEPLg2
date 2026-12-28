use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;

use crate::ast::{Ident, MatchPattern, Module, PrefixItem, Stmt, Symbol};
use crate::qualified_name::split_leading_qualifier;
use crate::source_capability::binding::{bind_symbol_kind, SourceCapabilityBindingKind};

/// モジュールの宣言は全関数で共通である。局所名は内側のブロックで
/// 追加するときにだけ分離し、同名の宣言に優先して解決する。
#[derive(Debug, Clone, Default)]
pub(super) struct SourceCapabilityScope {
    module_symbols: Rc<BTreeMap<String, SourceCapabilityBindingKind>>,
    local_symbols: Rc<BTreeMap<String, SourceCapabilityBindingKind>>,
}

impl SourceCapabilityScope {
    pub(super) fn from_module(module: &Module) -> Self {
        let mut scope = Self::default();
        for stmt in &module.root.items {
            scope.bind_top_level_stmt(stmt);
        }
        scope
    }

    pub(super) fn with_params(&self, params: &[Ident]) -> Self {
        let mut scope = self.clone();
        for param in params {
            scope.bind(&param.name);
        }
        scope
    }

    pub(super) fn bind_match_pattern(&mut self, pattern: &MatchPattern) {
        if let MatchPattern::Variant {
            bind: Some(bind), ..
        } = pattern
        {
            self.bind(&bind.name);
        }
    }

    pub(super) fn bind_stmt_locals(&mut self, stmt: &Stmt) {
        if let Stmt::Expr(expr) | Stmt::ExprSemi(expr, _) = stmt {
            for item in &expr.items {
                if let PrefixItem::Symbol(Symbol::Let { name, .. }) = item {
                    self.bind(&name.name);
                }
            }
        }
    }

    pub(super) fn shadow_kind_symbol_or_qualifier(
        &self,
        symbol: &str,
    ) -> Option<SourceCapabilityBindingKind> {
        split_leading_qualifier(symbol)
            .map(|(qualifier, _)| self.shadow_kind(qualifier))
            .unwrap_or_else(|| self.shadow_kind(symbol))
    }

    fn shadow_kind(&self, name: &str) -> Option<SourceCapabilityBindingKind> {
        self.local_symbols
            .get(name)
            .or_else(|| self.module_symbols.get(name))
            .copied()
    }

    fn bind_top_level_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::FnDef(def) => self.bind_kind(
                &def.name.name,
                SourceCapabilityBindingKind::TopLevelCallable,
            ),
            Stmt::FnAlias(alias) => self.bind_kind(
                &alias.name.name,
                SourceCapabilityBindingKind::TopLevelCallable,
            ),
            Stmt::Impl(def) => {
                for method in &def.methods {
                    self.bind_kind(&method.name.name, SourceCapabilityBindingKind::ImplMethod);
                }
            }
            Stmt::Directive(_)
            | Stmt::StructDef(_)
            | Stmt::EnumDef(_)
            | Stmt::Trait(_)
            | Stmt::Wasm(_)
            | Stmt::LlvmIr(_)
            | Stmt::Expr(_)
            | Stmt::ExprSemi(_, _) => {}
        }
    }

    fn bind(&mut self, name: &str) {
        self.bind_kind(name, SourceCapabilityBindingKind::LocalValue);
    }

    fn bind_kind(&mut self, name: &str, kind: SourceCapabilityBindingKind) {
        let symbols = match kind {
            SourceCapabilityBindingKind::LocalValue => &mut self.local_symbols,
            SourceCapabilityBindingKind::TopLevelCallable | SourceCapabilityBindingKind::ImplMethod => {
                &mut self.module_symbols
            }
        };
        bind_symbol_kind(Rc::make_mut(symbols), name, kind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::Span;
    use SourceCapabilityBindingKind::{ImplMethod, LocalValue, TopLevelCallable};

    #[test]
    fn child_scopes_share_declarations_and_keep_shadowing_local() {
        let mut root = SourceCapabilityScope::default();
        root.bind_kind("load", ImplMethod);
        root.bind_kind("load", TopLevelCallable);
        root.bind_kind("load", ImplMethod);
        root.bind_kind("helper", ImplMethod);
        let function = root.with_params(&[Ident {
            name: String::from("load"),
            span: Span::dummy(),
        }]);
        assert!(Rc::ptr_eq(&root.module_symbols, &function.module_symbols));
        assert_eq!(root.shadow_kind("load"), Some(TopLevelCallable));
        assert_eq!(function.shadow_kind_symbol_or_qualifier("load::item"), Some(LocalValue));
        let mut arm = function.clone();
        assert!(Rc::ptr_eq(&function.local_symbols, &arm.local_symbols));
        arm.bind("helper");
        arm.bind("inner");
        assert!(Rc::ptr_eq(&root.module_symbols, &arm.module_symbols));
        assert_eq!(arm.shadow_kind("helper"), Some(LocalValue));
        assert_eq!(arm.shadow_kind("load"), Some(LocalValue));
        assert_eq!(function.shadow_kind("helper"), Some(ImplMethod));
        assert_eq!(function.shadow_kind("inner"), None);
        assert_eq!(root.shadow_kind("inner"), None);
    }
}
