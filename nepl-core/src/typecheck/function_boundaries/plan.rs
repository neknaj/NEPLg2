//! 宣言の収集時に、返却境界を必要とする関数と関数を返す定義の所在を記録する。
//! 本体の編集では、依存先の制約に利用側の各関数の制約を加え、返却境界を再計算する。

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::ast::{FnAlias, FnBody, FnDef, Stmt, Visibility};
use crate::resolve::ImportResolution;
use crate::span::Span;

use super::{names, Boundaries, Collector, Constraints, Function, StatementGates};

pub(in crate::typecheck) struct Declarations<'a> {
    gates: StatementGates,
    functions: Vec<&'a FnDef>,
    check_body: Vec<usize>,
    providers: BTreeMap<u32, bool>,
}

/// AST とソースの一致を確認済みの宣言と、先頭部分の制約。名前索引は一時的な
/// 参照を保持しない。番号は gate と依存先の除外を適用した後の宣言順である。
#[derive(Debug)]
struct Stable {
    gates: StatementGates,
    imports: ImportResolution,
    active: Vec<Span>,
    aliases: Vec<Span>,
    index: names::Index,
    prefix: usize,
    constraints: Constraints,
}

#[derive(Debug, Default)]
pub(in crate::typecheck) struct Plan {
    pub(in crate::typecheck) resolved: Option<Arc<Boundaries>>,
    stable: Option<Arc<Stable>>,
}

impl Plan {
    pub(in crate::typecheck) fn same_dependencies(&self, other: &Self, root: u32) -> bool {
        match (&self.stable, &other.stable) {
            (None, None) => {}
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => {}
            _ => return false,
        }
        let previous = self.resolved.as_deref().into_iter().flat_map(|set| set.outside(root));
        let current = other.resolved.as_deref().into_iter().flat_map(|set| set.outside(root));
        previous.eq(current)
    }
}

impl<'a> Declarations<'a> {
    pub(in crate::typecheck) fn new(gates: StatementGates) -> Self {
        Self {
            gates,
            functions: Vec::new(),
            check_body: Vec::new(),
            providers: BTreeMap::new(),
        }
    }

    pub(in crate::typecheck) fn push(&mut self, f: &'a FnDef) {
        let index = self.functions.len();
        self.functions.push(f);
        let Some(ty) = Function::declared(&f.signature) else { return };
        if ty.returns_function() {
            let public = self.providers.entry(f.name.span.file_id.0).or_default();
            *public |= f.vis == Visibility::Pub;
        }
        if ty.needs_boundaries()
            || matches!(&f.body, FnBody::Parsed(block)
                if block.items.iter().any(|item| matches!(item, Stmt::FnDef(_) | Stmt::FnAlias(_))))
        {
            self.check_body.push(index);
        }
    }

    /// 関数値を返す定義がなければ、返却を要求できるのは複数引数の関数を
    /// 受け取る本体と、局所関数を宣言した本体に限られる。
    fn include_consumers(
        &mut self,
        imports: &ImportResolution,
        aliases: &[&FnAlias],
        index: &names::Index,
    ) {
        for (alias, target) in aliases.iter().zip(&index.targets) {
            let Some(source) = *target else { continue };
            if Function::declared(&self.functions[source].signature)
                .is_some_and(Function::returns_function)
            {
                let public = self.providers.entry(alias.name.span.file_id.0).or_default();
                *public |= alias.vis == Visibility::Pub;
            }
        }
        if self.providers.is_empty() {
            return;
        }
        let mut visible = BTreeMap::new();
        let mut required = self.check_body.iter().copied().peekable();
        let mut bodies = Vec::new();
        for (index, f) in self.functions.iter().enumerate() {
            if required.next_if_eq(&index).is_some() {
                bodies.push(index);
                continue;
            }
            let file = f.name.span.file_id.0;
            if *visible.entry(file).or_insert_with(|| {
                self.providers.iter().any(|(&owner, &public)| {
                    imports.same_module(file, owner)
                        || public && imports.may_import_from(file, owner)
                })
            }) {
                bodies.push(index);
            }
        }
        self.check_body = bodies;
    }

    /// 返却境界を求めた宣言列を、そのまま署名の登録と本体の検査へ渡す。
    /// 名前索引と各関数の型パラメータのスコープは、同じ列の番号で対応する。
    pub(in crate::typecheck) fn resolve(
        mut self,
        imports: &ImportResolution,
        aliases: &[&'a FnAlias],
        session: Option<(usize, Option<&Plan>)>,
    ) -> (Plan, Vec<&'a FnDef>) {
        if self.check_body.is_empty() {
            return (Plan::default(), self.functions);
        }
        let prefix = session.map_or(self.functions.len(), |(count, _)| count);
        let stable = session.and_then(|(_, cached)| cached?.stable.as_ref()).filter(|prior| {
            prior.prefix == prefix && prior.gates == self.gates
                && &prior.imports == imports
                && prior.active.iter().copied().eq(self.functions.iter().map(|f| f.name.span))
                && prior.aliases.iter().copied().eq(aliases.iter().map(|a| a.name.span))
        });
        let mut plan = Plan::default();
        let mut fixed = Constraints::default();
        if let Some(prior) = stable {
            self.include_consumers(imports, aliases, &prior.index);
            plan.stable = Some(Arc::clone(prior));
            fixed = prior.constraints.clone();
        } else {
            let index = names::Declarations { imports, functions: &self.functions, aliases }.build();
            self.include_consumers(imports, aliases, &index);
            let names = names::Declarations { imports, functions: &self.functions, aliases };
            let mut collect = Collector::new(self.gates, names, &index, fixed);
            for &index in &self.check_body {
                if index >= prefix { break; }
                collect.function(self.functions[index]);
            }
            fixed = collect.constraints;
            if session.is_some() {
                plan.stable = Some(Arc::new(Stable {
                    gates: self.gates,
                    imports: imports.clone(),
                    active: self.functions.iter().map(|f| f.name.span).collect(),
                    aliases: aliases.iter().map(|a| a.name.span).collect(),
                    index,
                    prefix,
                    constraints: fixed.clone(),
                }));
            }
        }
        // ルートのどの本体でも、局所関数の追加や引数の変更によって
        // 依存先の仮引数に要求される返却位置が変化し得る。
        if let Some(stable) = &plan.stable {
            let names = names::Declarations { imports, functions: &self.functions, aliases };
            let mut collect = Collector::new(self.gates, names, &stable.index, fixed);
            let start = self.check_body.partition_point(|&index| index < prefix);
            for &index in &self.check_body[start..] {
                collect.function(self.functions[index]);
            }
            fixed = collect.constraints;
        }
        let resolved = fixed.finish();
        plan.resolved = (!resolved.is_empty()).then(|| Arc::new(resolved));
        (plan, self.functions)
    }
}
