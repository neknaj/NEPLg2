//! 各部分式を開始位置、終端、結果型で共有する。未完了の外側の呼び出しの
//! 組合せを先に列挙せず、内側で成立した区切りだけを外側の照合に使う。

use alloc::vec;
use alloc::vec::Vec;

use super::{Argument, BlockChecker, CallSignature, Form, NameRole, Term, TypeId, TypeKind};

/// 一つの項だけを観測し、その項を含む部分式の結果とともに外側へ伝える。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Query {
    None,
    Name(usize),
    Parameter(usize),
}

#[derive(Clone, Copy)]
enum Evidence {
    None,
    Name(NameRole),
    Parameter(TypeId),
    Ambiguous,
}

#[derive(Clone, Copy)]
struct Operand {
    end: usize,
    ty: Option<TypeId>,
    evidence: Evidence,
}

/// 同じ宣言に対して、後続の引数型と結果型に影響を与える制約だけを区別する。
struct PartialCall {
    end: usize,
    known: Vec<(usize, TypeId)>,
    params: Vec<TypeId>,
    result: TypeId,
    evidence: Evidence,
}

impl BlockChecker<'_> {
    fn merge_evidence(&self, left: Evidence, right: Evidence) -> Evidence {
        match (left, right) {
            (Evidence::None, evidence) | (evidence, Evidence::None) => evidence,
            (Evidence::Name(a), Evidence::Name(b)) if a == b => left,
            (Evidence::Parameter(a), Evidence::Parameter(b)) if self.ctx.same_type(a, b) => left,
            _ => Evidence::Ambiguous,
        }
    }

    fn same_operand_type(&self, a: Option<TypeId>, b: Option<TypeId>) -> bool {
        a == b || a.zip(b).is_some_and(|(x, y)| self.ctx.same_type(x, y))
    }

    fn insert_operand(&self, row: &mut Vec<Operand>, operand: Operand) {
        if let Some(other) = row.iter_mut().find(|other| {
            other.end == operand.end && self.same_operand_type(other.ty, operand.ty)
        }) {
            other.evidence = self.merge_evidence(other.evidence, operand.evidence);
        } else {
            row.push(operand);
        }
    }

    /// 同一宣言の同じ引数位置で型変数の対応を比較する。
    /// 既知の引数型をすべて用いて再具体化し、複数の引数に共通する型変数を保つ。
    fn call_operands(
        &mut self,
        signature: CallSignature<'_>,
        term: &Term,
        row: usize,
        query: Query,
        chart: &[Vec<Operand>],
        budget: &mut usize,
    ) -> Result<Vec<PartialCall>, ()> {
        let index = (term.end == 0).then_some(term.supplied);
        let Some((params, result)) =
            self.projected_signature(signature, index, term.expected, &term.known, None)
        else {
            return Ok(Vec::new());
        };
        let first = row + 1;
        let arity = params.len();
        if arity < term.supplied || arity - term.supplied > chart.len() - first - 1 {
            return Ok(Vec::new());
        }
        let mut states = vec![PartialCall {
            end: first,
            known: term.known.clone(),
            params,
            result,
            evidence: if query == Query::Name(row) {
                Evidence::Name(NameRole::Call)
            } else {
                Evidence::None
            },
        }];
        for pos in term.supplied..arity {
            let mut next = Vec::<PartialCall>::new();
            for state in states {
                for arg in &chart[state.end] {
                    *budget = budget.checked_sub(1).ok_or(())?;
                    if chart.len() - arg.end - 1 < arity - pos - 1 {
                        continue;
                    }
                    let mut known = state.known.clone();
                    if let Some(ty) = arg.ty {
                        known.push((pos, ty));
                    }
                    let mark = self.ctx.checkpoint();
                    let Some((params, result)) = self.projected_signature(
                        signature, None, term.expected, &known, Some(arity),
                    ) else {
                        self.ctx.rollback(mark);
                        continue;
                    };
                    let evidence = self.merge_evidence(state.evidence, arg.evidence);
                    let other = next.iter_mut().find(|other| {
                        other.end == arg.end
                            && self.ctx.same_type(other.result, result)
                            && (query != Query::Parameter(row)
                                || self.ctx.same_type(other.params[term.supplied], params[term.supplied]))
                            && other.params[pos + 1..].iter().zip(&params[pos + 1..])
                                .all(|(&a, &b)| self.ctx.same_type(a, b))
                    });
                    if let Some(other) = other {
                        other.evidence = self.merge_evidence(other.evidence, evidence);
                        self.ctx.rollback(mark);
                    } else {
                        self.ctx.commit(mark);
                        next.push(PartialCall { end: arg.end, known, params, result, evidence });
                    }
                }
            }
            states = next;
            if states.is_empty() {
                break;
            }
        }
        Ok(states)
    }

    /// 終端に空の行を置くことで、引数が不足した呼び出しも同じ手順で除外する。
    fn operand_chart(
        &mut self,
        terms: &[Term],
        query: Query,
    ) -> Result<Vec<Vec<Operand>>, ()> {
        let mut chart = vec![Vec::new(); terms.len() + 1];
        // 型の組合せ自体が増殖しても、試行数は項数と宣言数の積に比例する範囲で制限する。
        // 上限に達した場合、探索順によって一部の候補だけを採用してはならない。
        let forms = terms.iter().map(|t| t.forms.len()).sum::<usize>();
        let mut budget = terms.len().saturating_mul(forms).saturating_mul(2);
        for (i, term) in terms.iter().enumerate().rev() {
            let mut row = Vec::new();
            for form in &term.forms {
                if let Form::Value(ty) = form {
                    if let (Some(actual), Some(expected)) = (*ty, term.expected) {
                        let mark = self.ctx.checkpoint();
                        let valid = self.ctx.unify(actual, expected).is_ok();
                        self.ctx.rollback(mark);
                        if !valid {
                            continue;
                        }
                    }
                    self.insert_operand(&mut row, Operand {
                        end: i + 1,
                        ty: term.expected.or(*ty),
                        evidence: if query == Query::Name(i) {
                            Evidence::Name(NameRole::Value)
                        } else {
                            Evidence::None
                        },
                    });
                } else if let Some(signature) = form.signature(&term.explicit) {
                    let calls = self.call_operands(
                        signature, term, i, query, &chart, &mut budget,
                    )?;
                    for call in calls {
                        self.insert_operand(&mut row, Operand {
                            end: call.end,
                            ty: Some(self.ctx.resolve_id(call.result)),
                            evidence: if query == Query::Parameter(i) {
                                Evidence::Parameter(self.ctx.resolve_id(call.params[term.supplied]))
                            } else {
                                call.evidence
                            },
                        });
                    }
                }
            }
            chart[i] = row;
        }
        Ok(chart)
    }

    fn complete_evidence(&mut self, terms: &[Term], query: Query) -> Result<Evidence, ()> {
        let chart = self.operand_chart(terms, query)?;
        Ok(chart[0].iter()
            .filter(|expr| expr.end == terms.len())
            .fold(Evidence::None, |found, expr| self.merge_evidence(found, expr.evidence)))
    }

    pub(super) fn typed_role(&mut self, terms: &[Term], at: usize) -> NameRole {
        match self.complete_evidence(terms, Query::Name(at)) {
            Err(()) => NameRole::Limit,
            Ok(Evidence::Name(role)) => role,
            Ok(Evidence::Ambiguous) => NameRole::Ambiguous,
            _ => NameRole::Value,
        }
    }

    /// 対象は未完了の呼び出しである。先行する実引数の直後の仮引数型を、
    /// 式全体に適合するすべての区切りで照合する。
    pub(super) fn typed_parameter(&mut self, terms: &[Term], at: usize) -> Option<TypeId> {
        let Evidence::Parameter(ty) = self.complete_evidence(terms, Query::Parameter(at)).ok()?
        else {
            return None;
        };
        (!matches!(self.ctx.get_ref(ty), TypeKind::Var(_)) || self.ctx.is_rigid_parameter(ty))
            .then_some(ty)
    }

    /// 後続の全引数が過不足なく続く区切りだけを考慮する。終端が一致し、型だけが
    /// 未確定の場合は、次の引数からも型を得られるように式の長さを返す。
    pub(super) fn typed_operand(&mut self, terms: &[Term], remaining: usize) -> Option<Argument> {
        if remaining >= terms.len() {
            return None;
        }
        let chart = self.operand_chart(terms, Query::None).ok()?;
        let mut finish = vec![false; chart.len()];
        finish[terms.len()] = true;
        for _ in 0..remaining {
            finish = chart.iter().map(|row| row.iter().any(|expr| finish[expr.end])).collect();
        }
        let mut viable = chart[0].iter().filter(|expr| finish[expr.end]);
        let first = viable.next()?;
        let mut ty = first.ty;
        for other in viable {
            if first.end != other.end {
                return None;
            }
            if !self.same_operand_type(ty, other.ty) {
                ty = None;
            }
        }
        let ty = ty.filter(|&ty| {
            !matches!(self.ctx.get_ref(self.ctx.resolve_id(ty)), TypeKind::Var(_))
                || self.ctx.is_rigid_parameter(ty)
        });
        Some(Argument { len: terms[first.end - 1].end, ty })
    }
}
