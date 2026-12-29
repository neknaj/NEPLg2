//! 既知の関数値を受け取る高階関数の特殊化。
//!
//! 関数を引数として渡すとき、呼び出し先が既知の引数だけを直接呼び出しにする。
//! 実引数の評価順と型を保ち、初期化の検査とコード生成で同じ本体を使用する。

use crate::function_identity::FunctionValueIdentity;
use crate::hir::{FuncRef, HirExpr, HirExprKind, HirFunction, HirModule};
use crate::typecheck::visit_function_exprs;
use crate::types::{TypeCtx, TypeKind};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

struct Template {
    index: usize,
    parameters: Vec<usize>,
}

enum Binding {
    Direct(FunctionValueIdentity),
    Alias(String),
    Unknown,
}

#[derive(Default)]
struct Locals(BTreeMap<String, Binding>);

impl Locals {
    fn record(&mut self, name: &str, binding: Binding) {
        self.0
            .entry(String::from(name))
            .and_modify(|old| *old = Binding::Unknown)
            .or_insert(binding);
    }

    // 同名の束縛が複数のスコープに現れるとき、名前だけで定義を選択できない。
    fn collect(function: &mut HirFunction, types: &TypeCtx) -> Self {
        let mut locals = Self::default();
        let function_type = |ty| {
            matches!(
                types.get_ref(types.resolve_id(ty)),
                TypeKind::Function { .. }
            )
        };
        for p in &function.params {
            if function_type(p.ty) {
                locals.record(&p.name, Binding::Unknown);
            }
        }
        visit_function_exprs(function, |expr| match &expr.kind {
            HirExprKind::Let {
                name,
                mutable,
                value,
            } if function_type(value.ty) => {
                let binding = match &value.kind {
                    HirExprKind::FnValue(v) if !*mutable => Binding::Direct(v.clone()),
                    HirExprKind::Var(alias) if !*mutable => Binding::Alias(alias.clone()),
                    _ => Binding::Unknown,
                };
                locals.record(name, binding);
            }
            HirExprKind::Match { arms, .. } => {
                for arm in arms {
                    if let Some(name) = &arm.bind_local {
                        locals.record(name, Binding::Unknown);
                    }
                }
            }
            _ => {}
        });
        locals
    }

    fn value<'a>(&'a self, arg: &'a HirExpr) -> Option<&'a FunctionValueIdentity> {
        let mut name = match &arg.kind {
            HirExprKind::FnValue(v) => return Some(v),
            HirExprKind::Var(name) => name,
            _ => return None,
        };
        for _ in 0..self.0.len() {
            match self.0.get(name)? {
                Binding::Direct(v) => return Some(v),
                Binding::Alias(next) => name = next,
                Binding::Unknown => return None,
            }
        }
        None
    }
}

type Arguments = Vec<(usize, FunctionValueIdentity)>;

pub(super) fn specialize(module: &mut HirModule, types: &TypeCtx) {
    let mut templates = BTreeMap::new();
    for (index, function) in module.functions.iter().enumerate() {
        let parameters: Vec<_> = function
            .params
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                matches!(
                    types.get_ref(types.resolve_id(p.ty)),
                    TypeKind::Function { .. }
                ) && super::function_values::only_invoked(function, *i)
            })
            .map(|(i, _)| i)
            .collect();
        if !parameters.is_empty() {
            templates.insert(function.name.clone(), Template { index, parameters });
        }
    }
    if templates.is_empty() {
        return;
    }
    let mut names: BTreeSet<_> = module.functions.iter().map(|f| f.name.clone()).collect();
    let imports: BTreeSet<_> = module
        .externs
        .iter()
        .map(|f| f.local_name.as_str())
        .collect();
    let mut variants: BTreeMap<(usize, Arguments), String> = BTreeMap::new();
    for function in &mut module.functions {
        let locals = Locals::collect(function, types);
        visit_function_exprs(function, |expr| {
            let HirExprKind::Call {
                callee: FuncRef::User(name, type_args, _),
                args,
            } = &mut expr.kind
            else {
                return;
            };
            let Some(template) = templates.get(name) else {
                return;
            };
            if !type_args.is_empty() {
                return;
            }
            let values: Arguments = template
                .parameters
                .iter()
                .copied()
                .filter_map(|i| {
                    let value = locals.value(args.get(i)?)?;
                    (names.contains(&value.symbol) && !imports.contains(value.symbol.as_str()))
                        .then(|| (i, value.clone()))
                })
                .collect();
            if values.is_empty() {
                return;
            }
            let mut next = variants.len();
            let symbol = variants
                .entry((template.index, values))
                .or_insert_with(|| loop {
                    let candidate = format!("{}__bound_{}", name, next);
                    if !imports.contains(candidate.as_str()) && names.insert(candidate.clone()) {
                        break candidate;
                    }
                    next += 1;
                });
            *name = symbol.clone();
        });
    }
    for ((index, values), name) in variants {
        let mut function = module.functions[index].clone();
        function.name = name;
        bind(&mut function, &values);
        module.functions.push(function);
    }
}

fn bind(function: &mut HirFunction, values: &[(usize, FunctionValueIdentity)]) {
    let values: Vec<_> = values
        .iter()
        .map(|(i, value)| (function.params[*i].name.clone(), value))
        .collect();
    visit_function_exprs(function, |expr| {
        let HirExprKind::CallIndirect { callee, args, .. } = &mut expr.kind else {
            return;
        };
        let HirExprKind::Var(name) = &callee.kind else {
            return;
        };
        let Some((_, value)) = values.iter().find(|(p, _)| p == name) else {
            return;
        };
        expr.kind = HirExprKind::Call {
            callee: FuncRef::User(value.symbol.clone(), Vec::new(), value.def_id),
            args: core::mem::take(args),
        };
    });
}
