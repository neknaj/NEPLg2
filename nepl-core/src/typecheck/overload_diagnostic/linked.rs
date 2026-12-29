//! 外側の呼び出しの型制約から、複数の引数の曖昧性を同時に解消できるか調べる。

use alloc::format;
use alloc::vec::Vec;

use crate::diagnostic::{type_display::type_name, Label};
use crate::diagnostic_codes::{DiagnosticCode, TypeDiagnosticCode};
use crate::span::Span;
use crate::typecheck::call_expectations::CallSignature;
use crate::typecheck::model::EntryOrigin;
use crate::typecheck::signature::type_contains_unbound_var;
use crate::typecheck::{BlockChecker, StackEntry};
use crate::types::{TypeId, TypeKind};

use super::{CallSite, OverloadAmbiguityReason, MAX_CANDIDATES};

impl CallSite<'_> {
    /// 結果型が一致する宣言を型注釈で区別することはできない。
    pub(in crate::typecheck) fn ambiguity_origin(
        &self,
        ambiguity: &OverloadAmbiguityReason<'_>,
    ) -> EntryOrigin {
        let mut results = Vec::new();
        for candidate in &ambiguity.remaining_candidates {
            let Some(ty) = self.concrete_result(candidate.binding) else {
                return EntryOrigin::Implicit;
            };
            if results.iter().any(|&other| self.ctx.same_type(ty, other)) {
                return EntryOrigin::Implicit;
            }
            results.push(ty);
        }
        EntryOrigin::AmbiguousResults(results.into_boxed_slice())
    }
}

#[derive(Clone, Copy)]
struct Choice<'a> {
    index: usize,
    span: Span,
    results: &'a [TypeId],
    literal: Option<Span>,
}

struct CallConstraints<'a> {
    signatures: &'a [CallSignature<'a>],
    known: Vec<(usize, TypeId)>,
    arity: usize,
    expected: Option<TypeId>,
}

impl CallConstraints<'_> {
    /// 引数を一つ指定したとき、他方の結果候補が一つに確定することを検査する。
    /// 仮の具体化に由来する型はここで破棄し、宣言に存在する型だけを返す。
    fn implied(
        &mut self,
        checker: &mut BlockChecker<'_>,
        given: (usize, TypeId),
        target: Choice<'_>,
    ) -> Option<TypeId> {
        self.known.push(given);
        let mark = checker.ctx.checkpoint();
        let ty = checker.project_argument_type(
            self.signatures,
            target.index,
            self.expected,
            &self.known,
            Some(self.arity),
        );
        let result = ty.and_then(|ty| {
            target.results.iter().copied().find(|&t| checker.ctx.same_type(ty, t))
        });
        checker.ctx.rollback(mark);
        self.known.pop();
        result
    }

    /// 一方の注釈で他方が決まり、逆方向にも元の型だけが得られることを要求する。
    /// 同数の候補がすべて対応するので、一部だけ確定する関係は含まれない。
    fn linked(
        &mut self,
        checker: &mut BlockChecker<'_>,
        a: Choice<'_>,
        b: Choice<'_>,
    ) -> bool {
        a.results.len() == b.results.len() && a.results.iter().all(|&ty| {
            let Some(other) = self.implied(checker, (a.index, ty), b) else {
                return false;
            };
            self.implied(checker, (b.index, other), a)
                .is_some_and(|back| checker.ctx.same_type(ty, back))
        })
    }
}

impl BlockChecker<'_> {
    pub(in crate::typecheck) fn link_result_ambiguities(
        &mut self,
        func: &StackEntry,
        args: &[StackEntry],
        expected: Option<TypeId>,
    ) {
        let choices = args.iter().enumerate().filter_map(|(index, arg)| {
            let (results, literal) = match &arg.origin {
                EntryOrigin::AmbiguousResults(results) => (results, None),
                EntryOrigin::AmbiguousCharacter { results, literal } => (results, Some(*literal)),
                _ => return None,
            };
            Some(Choice { index, span: arg.expr.span, results: results.as_ref(), literal })
        }).collect::<Vec<_>>();
        if let [choice] = choices.as_slice() {
            if choice.literal.is_none() {
                self.diagnose_disjoint_result_types(func, *choice);
            }
            return;
        }
        if choices.is_empty() {
            return;
        }
        let signatures = func.call_signatures();
        let known = args.iter().enumerate()
            .filter(|(_, arg)| !arg.is_contextual_literal()
                && !self.failed_call_results.contains(&arg.ty))
            .map(|(i, arg)| (i, arg.ty))
            .collect();
        let mut constraints = CallConstraints { signatures: &signatures, known, arity: args.len(), expected };
        for (i, &a) in choices.iter().enumerate() {
            for &b in &choices[i + 1..] {
                if constraints.linked(self, a, b) {
                    match (a.literal, b.literal) {
                        (Some(literal), None) => self.link_character(a.span, literal, b.span),
                        (None, Some(literal)) => self.link_character(b.span, literal, a.span),
                        (None, None) => self.link_diagnostics(func.expr.span, a, b),
                        (Some(_), Some(_)) => {}
                    }
                }
            }
        }
    }

    /// 一つの注釈で両方の型が決まるとき、実際の候補と宣言位置を持つ
    /// 呼び出しの診断に、文字の位置と型の指定方法を合わせて示す。
    fn link_character(&mut self, owner: Span, literal: Span, call: Span) {
        let ambiguous = DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous);
        let Some(detail) = self.diagnostics.iter().rposition(|d| {
            d.code == ambiguous && d.primary.span == owner
                && d.secondary.iter().any(|label| label.span == literal)
        }) else {
            return;
        };
        let Some(main) = self.diagnostics.iter().enumerate().rposition(|(i, d)| {
            i != detail && d.code == ambiguous && d.primary.span == call
        }) else {
            return;
        };
        let extra = self.diagnostics.remove(detail);
        let primary = &mut self.diagnostics[main - usize::from(detail < main)];
        primary.secondary.extend(extra.secondary);
        primary.helps.extend(extra.helps);
    }

    /// すべての候補の型が具体的で、どの結果も引数に渡せないときは、
    /// 型注釈の追加によって解消できる曖昧性とは区別する。
    fn diagnose_disjoint_result_types(&mut self, func: &StackEntry, choice: Choice<'_>) {
        let bindings = func.call_candidates();
        if bindings.len() < 2 {
            return;
        }
        let mut required = Vec::new();
        for binding in bindings {
            let TypeKind::Function { params, .. } = self.ctx.get_ref(self.ctx.resolve_id(binding.ty))
            else {
                return;
            };
            let Some(&target) = params.get(choice.index) else {
                return;
            };
            if type_contains_unbound_var(self.ctx, target) {
                return;
            }
            for &result in choice.results {
                let mark = self.ctx.checkpoint();
                let accepts = self.ctx.unify(result, target).is_ok();
                self.ctx.rollback(mark);
                if accepts {
                    return;
                }
            }
            required.push(format!("`{}`", type_name(self.ctx, target)));
        }
        let Some(error) = self.diagnostics.iter_mut().rev().find(|d| {
            d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)
                && d.primary.span == choice.span
        }) else {
            return;
        };
        let actual = choice.results.iter()
            .map(|&ty| format!("`{}`", type_name(self.ctx, ty)))
            .collect::<Vec<_>>();
        let describe = |mut names: Vec<alloc::string::String>| {
            names.sort();
            names.dedup();
            if names.len() > MAX_CANDIDATES {
                let omitted = names.len() - MAX_CANDIDATES;
                names.truncate(MAX_CANDIDATES);
                names.push(format!("{omitted} more types"));
            }
            names.join(" or ")
        };
        error.code = DiagnosticCode::Type(TypeDiagnosticCode::OverloadNoMatch);
        error.message = format!(
            "argument {} of `{}` expects {}, found {}",
            choice.index + 1, bindings[0].name, describe(required), describe(actual)
        );
        error.secondary.push(Label {
            span: func.expr.span,
            message: Some(format!("the result is used here as argument {}", choice.index + 1)),
        });
        error.helps.clear();
    }

    /// 主診断の位置と両方の候補の宣言位置を保ち、注釈を置けるもう一方の式を示す。
    fn link_diagnostics(&mut self, consumer: Span, a: Choice<'_>, b: Choice<'_>) {
        let position = |span| self.diagnostics.iter().rposition(|d| {
            d.code == DiagnosticCode::Type(TypeDiagnosticCode::OverloadAmbiguous)
                && d.primary.span == span
        });
        let (Some(first), Some(second)) = (position(a.span), position(b.span)) else {
            return;
        };
        if first >= second {
            return;
        }
        let other = self.diagnostics.remove(second);
        let main = &mut self.diagnostics[first];
        if !main.secondary.iter().any(|label| label.span == consumer) {
            main.secondary.push(Label {
                span: consumer,
                message: Some("the parameter types of this call link the two results".into()),
            });
            if a.results.len() <= MAX_CANDIDATES {
                let mut types = a.results.iter()
                    .map(|&ty| format!("`%{}`", type_name(self.ctx, ty)))
                    .collect::<Vec<_>>();
                types.sort();
                types.dedup();
                if types.len() == a.results.len() && !types.iter().any(|ty| ty.contains('…')) {
                    main.helps.clear();
                    main.helps.push(format!(
                        "put {} before the first call to select both result types",
                        types.join(" or ")
                    ));
                }
            }
        }
        main.secondary.push(Label {
            span: b.span,
            message: Some("a type annotation here also resolves the first call".into()),
        });
        for label in other.secondary {
            if !main.secondary.contains(&label) {
                main.secondary.push(label);
            }
        }
    }
}
