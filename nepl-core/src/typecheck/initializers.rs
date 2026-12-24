//! Schedule an immutable binding once, immediately before the first statement
//! that needs it. Binding names in HIR already distinguish shadowed locals.
//! A nested call's capture arguments are dependencies just like explicit ones.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::ResolveDiagnosticCode;
use crate::hir::{HirBlock, HirBody, HirExprKind, HirFunction};
use crate::span::Span;

use super::diagnostics::resolve_error;
use super::hir_visit::{visit, visit_exprs};

pub(super) fn order_initializers(function: &mut HirFunction, diagnostics: &mut Vec<Diagnostic>) {
    if let HirBody::Block(block) = &mut function.body {
        order_block(block, diagnostics);
    }
    visit(function, |expr| {
        if let HirExprKind::Block(block) = &mut expr.kind {
            order_block(block, diagnostics);
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Pending,
    Evaluating,
    Ready,
}

#[derive(Clone, Copy)]
struct Dependency {
    line: usize,
    use_span: Span,
}

fn order_block(block: &mut HirBlock, diagnostics: &mut Vec<Diagnostic>) {
    let mut bindings = BTreeMap::new();
    for (index, line) in block.lines.iter().enumerate() {
        if let HirExprKind::Let { name, .. } = &line.expr.kind {
            bindings.insert(name.clone(), index);
        }
    }
    if bindings.is_empty() {
        return;
    }
    let mut edges = vec![Vec::new(); block.lines.len()];
    let mut forward = false;
    for (index, line) in block.lines.iter_mut().enumerate() {
        visit_exprs([&mut line.expr], |expr| {
            if let HirExprKind::Var(name)
            | HirExprKind::Set { name, .. }
            | HirExprKind::Drop { name } = &expr.kind
            {
                if let Some(&line) = bindings.get(name) {
                    forward |= line >= index;
                    edges[index].push(Dependency {
                        line,
                        use_span: expr.span,
                    });
                }
            }
        });
        // Visit uses a stack, so restore source order for independent reads.
        edges[index].reverse();
    }
    if !forward {
        return;
    }
    let order = match initialization_order(block, &edges) {
        Ok(order) => order,
        Err(diagnostic) => {
            diagnostics.push(diagnostic);
            return;
        }
    };

    let mut lines: Vec<_> = block.lines.drain(..).map(Some).collect();
    for index in order {
        let mut line = lines[index].take().unwrap();
        // A final let has unit type even when moved. No preceding expression
        // becomes the value of the block as a result of reordering.
        if index + 1 == lines.len() && block.lines.len() + 1 < lines.len() {
            line.drop_result = true;
        }
        block.lines.push(line);
    }
}

/// Iterative depth-first traversal keeps long chains off the compiler stack.
fn initialization_order(
    block: &HirBlock,
    edges: &[Vec<Dependency>],
) -> Result<Vec<usize>, Diagnostic> {
    let mut state = vec![State::Pending; edges.len()];
    let mut pending = Vec::new();
    let mut order = Vec::with_capacity(edges.len());
    for start in 0..edges.len() {
        if state[start] == State::Ready {
            continue;
        }
        state[start] = State::Evaluating;
        pending.push((start, 0));
        while let Some(&mut (line, ref mut next)) = pending.last_mut() {
            let Some(&Dependency {
                line: target,
                use_span,
            }) = edges[line].get(*next)
            else {
                pending.pop();
                state[line] = State::Ready;
                order.push(line);
                continue;
            };
            *next += 1;
            if state[target] == State::Ready {
                continue;
            }
            let declaration = &block.lines[target].expr;
            let HirExprKind::Let { name, mutable, .. } = &declaration.kind else {
                unreachable!("only let bindings are dependency targets")
            };
            let name = name.split('#').next().unwrap_or(name);
            if *mutable {
                return Err(resolve_error(
                    ResolveDiagnosticCode::InitializerMutableDependency,
                    format!("this initializer needs the mutable binding `{name}` before it is available"),
                    use_span,
                )
                .with_secondary_label(declaration.span, Some(format!("`{name}` is initialized here")))
                .with_secondary_label(block.lines[start].expr.span, Some("this statement needs the value first".into()))
                .with_help(format!("declare `{name}` before this statement or move the first use after its declaration")));
            }
            if state[target] == State::Evaluating {
                let mut diagnostic = resolve_error(
                    ResolveDiagnosticCode::InitializerCycle,
                    format!("cannot initialize `{name}` because its dependencies form a cycle"),
                    use_span,
                )
                .with_secondary_label(
                    declaration.span,
                    Some(format!("initializing `{name}` starts here")),
                );
                for &(step, offset) in pending.iter().skip_while(|(i, _)| *i != target) {
                    let edge = edges[step][offset - 1];
                    if step != line {
                        diagnostic = diagnostic.with_secondary_label(
                            edge.use_span,
                            Some(String::from("this initializer needs the next value")),
                        );
                    }
                }
                return Err(diagnostic.with_help(
                    "give one of the bindings an initial value that does not depend on the others",
                ));
            }
            state[target] = State::Evaluating;
            pending.push((target, 0));
        }
    }
    Ok(order)
}
