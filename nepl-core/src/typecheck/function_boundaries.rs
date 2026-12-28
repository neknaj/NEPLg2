//! 関数を受け取る仮引数と関数型の注釈について、宣言登録前に返却境界を求める。
//! 仮引数の個数が同じでも、関数を返す位置が異なると間接呼び出しの署名が変わる。
//! 確定できる対応だけを収集し、型・effect・オーバーロードの照合は通常の型検査に任せる。

mod names;
mod plan;
mod shape;

use alloc::vec::Vec;

use crate::ast::{
    Block, FnBody, FnDef, Ident, MatchPattern, PrefixExpr, PrefixItem, Stmt, Symbol, TypeExpr,
};

use super::function_alias::local::{classify, initial, Declarations as ForwardDeclarations, Initial};
use super::syntax_helpers::StatementGates;
pub(super) use plan::{Declarations, Plan};
pub(super) use shape::Boundaries;
use shape::{Constraints, Function};

struct Local<'a> {
    name: &'a str,
    shape: Option<Function<'a>>,
    is_value: bool,
}

impl<'a> Local<'a> {
    fn value(name: &'a Ident, shape: Option<Function<'a>>) -> Self {
        Self { name: &name.name, shape, is_value: true }
    }
}

struct Collector<'a, 'r> {
    gates: StatementGates,
    names: names::Declarations<'a, 'r>,
    index: &'r names::Index,
    locals: Vec<Local<'a>>,
    forward: Vec<ForwardDeclarations<'a>>,
    constraints: Constraints,
}

impl<'a, 'r> Collector<'a, 'r> {
    fn new(
        gates: StatementGates,
        names: names::Declarations<'a, 'r>,
        index: &'r names::Index,
        constraints: Constraints,
    ) -> Self {
        Self { gates, names, index, constraints, locals: Vec::new(), forward: Vec::new() }
    }

    fn local_function(&mut self, mark: usize, name: &'a str, shape: Option<Function<'a>>) {
        if let Some(slot) = self.locals[mark..].iter_mut().find(|slot| slot.name == name) {
            slot.shape = slot.shape.and_then(|known| shape.filter(|next| known.same_fixed_shape(*next)));
        } else {
            self.locals.push(Local { name, shape, is_value: false });
        }
    }

    fn value_shape(&self, name: &Ident) -> Option<Option<Function<'a>>> {
        self.locals.iter().rev().find(|slot| slot.is_value && slot.name == name.name)
            .map(|slot| slot.shape)
    }

    /// 局所束縛は同名の宣言を隠す。候補が複数あるときは宣言順で一つを選ばない。
    fn declared(&self, name: &Ident) -> Option<Option<Function<'a>>> {
        let mut function = None;
        for slot in self.locals.iter().rev().filter(|slot| slot.name == name.name) {
            if slot.is_value {
                return Some(slot.shape);
            }
            function.get_or_insert(slot.shape);
        }
        function.or_else(|| self.names.function(self.index, name))
    }

    fn lookup(&self, name: &Ident) -> Option<Option<Function<'a>>> {
        if let Some(shape) = self.declared(name) {
            return Some(shape);
        }
        let &expr = self.forward.iter().rev().find_map(|scope| scope.get(name.name.as_str()))?;
        match initial(&expr.items)? {
            Initial::Annotation(ty) => Some(Function::inferred(ty)),
            Initial::Name { target, forced } => {
                let shape = self.declared(target)?;
                Some(shape.and_then(|function| {
                    if forced || function.has_parameters() {
                        Some(function)
                    } else {
                        function.result_function()
                    }
                }))
            }
        }
    }

    fn function(&mut self, f: &'a FnDef) {
        let FnBody::Parsed(block) = &f.body else { return };
        let TypeExpr::Function { params, result, .. } = f.signature.as_unspanned() else {
            return;
        };
        let mark = self.locals.len();
        for (name, ty) in f.params.iter().zip(params) {
            self.locals.push(Local::value(name, Function::inferred(ty)));
        }
        self.block(block, Function::inferred(result));
        self.locals.truncate(mark);
    }

    fn block(&mut self, block: &'a Block, expected: Option<Function<'a>>) {
        let mark = self.locals.len();
        let active = self.gates.active(block);
        let mut last_expr = None;
        let mut needs_declarations = false;
        for (index, item) in active.clone().enumerate() {
            match item {
                Stmt::FnDef(f) => {
                    self.local_function(mark, &f.name.name, Function::declared(&f.signature));
                }
                Stmt::FnAlias(_) => needs_declarations = true,
                Stmt::Expr(expr) | Stmt::ExprSemi(expr, _) => {
                    last_expr = Some(index);
                    if !needs_declarations {
                        needs_declarations = initial(&expr.items).is_some();
                    }
                }
                _ => {}
            }
        }
        let aliases = if needs_declarations {
            classify(
                active.clone(),
                |id| self.value_shape(id).is_some(),
                |id| self.declared(id).is_some(),
            )
        } else {
            Default::default()
        };
        if !aliases.functions.is_empty() {
            let imports = self.names.imports;
            let _ = super::function_alias::visit(&aliases.functions, imports, |i| {
                let alias = aliases.functions[i];
                let Some(shape) = self.declared(&alias.target) else { return false };
                self.local_function(mark, &alias.name.name, shape);
                true
            });
        }
        if let Some((index, _)) = aliases.values.last() {
            last_expr = last_expr.max(Some(*index));
        }
        let forward_mark = self.forward.len();
        if !aliases.declarations.is_empty() {
            self.forward.push(aliases.declarations);
        }
        let mut values = aliases.values.into_iter().peekable();
        for (index, item) in active.enumerate() {
            match item {
                Stmt::FnDef(f) => self.function(f),
                Stmt::FnAlias(alias) if values.next_if(|(i, _)| *i == index).is_some() => {
                    let shape = self.lookup(&alias.target).flatten();
                    self.locals.push(Local::value(&alias.name, shape));
                }
                Stmt::Expr(expr) | Stmt::ExprSemi(expr, _) => {
                    let result = if Some(index) == last_expr
                        && matches!(item, Stmt::Expr(_)) && expr.trailing_semis == 0
                    {
                        expected
                    } else {
                        None
                    };
                    self.expression(expr, result);
                }
                _ => {}
            }
        }
        self.locals.truncate(mark);
        self.forward.truncate(forward_mark);
    }

    /// パイプは左辺の結果を次の呼び出しの先頭引数に渡す。
    fn pipe_target(&self, items: &[PrefixItem]) -> Option<Function<'a>> {
        let head = items.iter().find(|item| !matches!(item, PrefixItem::TypeAnnotation(..)))?;
        let PrefixItem::Symbol(Symbol::Ident(name, _, false)) = head else { return None };
        let call = self.lookup(name)??;
        if call.width() == 0 { return None; }
        Function::inferred(call.parameter(0))
    }

    fn expression(&mut self, expr: &'a PrefixExpr, expected: Option<Function<'a>>) {
        let (binding, items, result) = match expr.items.split_first() {
            Some((PrefixItem::Symbol(Symbol::Let { name, .. }), rest)) => (Some(name), rest, None),
            Some((PrefixItem::Symbol(Symbol::Set { name }), rest)) => {
                (None, rest, self.lookup(name).flatten())
            }
            _ => (None, expr.items.as_slice(), expected),
        };
        let mut segments = items.split(|item| matches!(item, PrefixItem::Pipe(_))).peekable();
        let mut piped = false;
        let mut value = None;
        while let Some(segment) = segments.next() {
            let target = match segments.peek() {
                Some(next) => self.pipe_target(next),
                None => result,
            };
            let binding_value = binding.is_some() && segments.peek().is_none();
            value = self.segment(segment, target, piped, binding_value);
            piped = true;
        }
        if let Some(name) = binding {
            self.locals.push(Local::value(name, value));
        }
    }

    /// 未決定の呼び出しで後続引数の位置を仮定しない。次の既知の呼び出しでは
    /// その仮引数から再び対応を求める。連続する注釈は同じ値を制約する。
    fn segment(
        &mut self,
        items: &'a [PrefixItem],
        expected: Option<Function<'a>>,
        piped: bool,
        binding_value: bool,
    ) -> Option<Function<'a>> {
        let mut pending = Vec::new();
        let mut annotations = Vec::new();
        let mut first = true;
        let mut value = None;
        let mut returned: Option<Function<'a>> = None;
        let mut bound_call: Option<(Function<'a>, usize)> = None;
        for (position, item) in items.iter().enumerate() {
            if let PrefixItem::TypeAnnotation(ty, _) = item {
                if let Some(annotation) = Function::inferred(ty) {
                    annotations.push(annotation);
                }
                continue;
            }
            // 宣言の引数をすべて読んだ時点で式が終われば返された関数が値になる。
            // 続く引数がある場合に限り、その関数の引数を読み取る。
            if pending.is_empty() {
                if let Some(next) = returned.take() {
                    for index in (0..next.width()).rev() {
                        pending.push(Function::inferred(next.parameter(index)));
                    }
                    if binding_value {
                        bound_call = Some((next, pending.len()));
                    }
                }
            }
            let outer = if first {
                expected
            } else {
                let argument = pending.pop().flatten();
                // 先頭の関数の未処理引数はスタックの底にある。
                // 入れ子の呼び出しが要求する引数はこれに含めない。
                if let Some((_, remaining)) = &mut bound_call {
                    *remaining = (*remaining).min(pending.len());
                }
                argument
            };
            let mut target = outer;
            for annotation in annotations.drain(..) {
                if let Some(prior) = target {
                    self.constraints.align(annotation, prior, true);
                }
                target = Some(annotation);
            }
            match item {
                PrefixItem::Symbol(Symbol::Ident(name, _, reference)) => match self.lookup(name) {
                    Some(Some(call)) => {
                        let input = usize::from(piped && first);
                        // 引数が必要な関数を単独で束縛すると関数自身が値になる。
                        let standalone = binding_value && !piped && first && position + 1 == items.len()
                            && call.has_parameters();
                        let value_ref = *reference || standalone;
                        let applied = target.and_then(|ty| self.constraints.align(call, ty, value_ref));
                        let mut count = if value_ref { 0 } else { applied.unwrap_or(call.width()) };
                        if first {
                            value = if value_ref || applied == Some(0) { Some(call) } else { target };
                        }
                        if !value_ref && applied.is_none() && input <= call.arity() {
                            if let Some(result) = call.result_function() {
                                if let Some(required) = target {
                                    // 引数なしの呼び出しや effect の切替位置でも返却型を照合する。
                                    if self.constraints.align(result, required, true).is_some() {
                                        count = call.arity();
                                    }
                                } else if first {
                                    count = call.arity();
                                    returned = Some(result);
                                }
                            }
                        }
                        for index in (input..count).rev() {
                            pending.push(Function::inferred(call.parameter(index)));
                        }
                        if binding_value && first && target.is_none() && !value_ref {
                            bound_call = Some((call, pending.len()));
                        }
                    }
                    Some(None) => {}
                    None => {
                        pending.clear();
                        returned = None;
                    }
                },
                PrefixItem::Symbol(Symbol::If(_)) => pending.extend([target, target, None]),
                PrefixItem::Block(block, _) => self.block(block, target),
                PrefixItem::Match(expr, _) => {
                    self.expression(&expr.scrutinee, None);
                    for arm in &expr.arms {
                        let mark = self.locals.len();
                        if let MatchPattern::Variant { bind: Some(name), .. } = &arm.pattern {
                            self.locals.push(Local::value(name, None));
                        }
                        self.block(&arm.body, target);
                        self.locals.truncate(mark);
                    }
                }
                PrefixItem::Tuple(args, _) => {
                    for arg in args {
                        self.expression(arg, None);
                    }
                }
                PrefixItem::Intrinsic(intrinsic, _) => {
                    for arg in &intrinsic.args {
                        self.expression(arg, None);
                    }
                }
                PrefixItem::Literal(..) => {}
                _ => {
                    pending.clear();
                    returned = None;
                }
            }
            first = false;
        }
        if pending.is_empty() {
            return returned.or(value);
        }
        if let Some((call, remaining)) = bound_call {
            if pending.len() == remaining {
                return self.constraints.bound_result(call, remaining);
            }
        }
        value
    }
}
