//! load、store、fill の使用位置と、単相化後に選択された定義の操作を照合する。
//! 同じ位置から生成された関数でも、型引数が異なる場合は個別に検査する。

use alloc::collections::{BTreeMap, BTreeSet};

use crate::effects::{MemoryOverload, RawMemoryOp};
use crate::hir::HirModule;
use crate::source_map::{SourceCapabilitySpan, SourceMap};
use crate::span::Span;
use crate::types::TypeCtx;

use super::effect_diagnostic::ResourceEffectBoundaryDiagnostic as Diagnostic;
use super::model::{visit_ops, EffectOp, ResourceCallTarget, ResourceModule, ResourceOp};

type CallSite<'a> = (&'a str, u32, SourceCapabilitySpan, RawMemoryOp);

#[derive(Default)]
pub(crate) struct VerifiedCalls<'a>(BTreeSet<CallSite<'a>>);

fn candidate(diagnostic: &Diagnostic) -> Option<(&str, Span, RawMemoryOp)> {
    match diagnostic {
        Diagnostic::UnsafeMemoryInPureFunction {
            function,
            operation,
            span,
        }
        | Diagnostic::RawMemoryOutsideBoundary {
            function,
            operation,
            span,
        }
        | Diagnostic::CheckedMemPtrOutsideBoundary {
            function,
            operation,
            span,
            ..
        } if MemoryOverload::from_operation(*operation).is_some() => {
            Some((function, *span, *operation))
        }
        _ => None,
    }
}

fn site(caller: &str, span: Span, operation: RawMemoryOp) -> CallSite<'_> {
    (
        caller,
        span.file_id.0,
        SourceCapabilitySpan::from_span(span),
        operation,
    )
}

impl<'a> VerifiedCalls<'a> {
    /// 診断の対象となった関数だけを走査する。関数値、間接呼び出し、外部関数には
    /// 直接呼び出しの検査結果を適用しない。
    pub(crate) fn collect(
        diagnostics: &[Diagnostic],
        hir: &HirModule,
        module: &'a ResourceModule,
        types: &TypeCtx,
        source_map: Option<&SourceMap>,
    ) -> Self {
        let mut verified = Self::default();
        let Some(map) = source_map else {
            return verified;
        };
        let callers: BTreeSet<_> = diagnostics
            .iter()
            .filter_map(candidate)
            .filter(|(_, span, operation)| map.is_memory_call_candidate(*span, *operation))
            .map(|(caller, _, _)| caller)
            .collect();
        if callers.is_empty() {
            return verified;
        }
        // 定義元の操作、引数と戻り型が一致する直接呼び出しだけを許可する。
        let definitions: BTreeMap<_, _> = hir
            .functions
            .iter()
            .filter(|f| {
                f.raw_memory_op.is_some_and(|op| {
                    MemoryOverload::from_operation(op).is_some_and(|kind| {
                        MemoryOverload::from_name(&f.origin_name) == Some(kind)
                            && map.raw_memory_operation_boundary_allowed_at(f.span, op)
                    })
                })
            })
            .map(|f| (f.name.as_str(), f))
            .collect();
        for caller in &module.functions {
            if !callers.contains(caller.name.as_str()) {
                continue;
            }
            for block in &caller.blocks {
                visit_ops(&block.ops, &mut |op| {
                    let ResourceOp::Call {
                        target: ResourceCallTarget::User { name, .. },
                        args,
                        output,
                        effect: EffectOp::UnsafeMemory { operation },
                        span,
                        ..
                    } = op
                    else {
                        return;
                    };
                    let Some(def) = definitions.get(name.as_str()) else {
                        return;
                    };
                    if def.raw_memory_op == Some(*operation)
                        && map.is_memory_call_candidate(*span, *operation)
                        && types.same_type(output.ty, def.result)
                        && args.len() == def.params.len()
                        && args
                            .iter()
                            .zip(&def.params)
                            .all(|(arg, param)| types.same_type(arg.ty, param.ty))
                    {
                        verified.0.insert(site(&caller.name, *span, *operation));
                    }
                });
            }
        }
        verified
    }

    pub(crate) fn allows(&self, diagnostic: &Diagnostic) -> bool {
        candidate(diagnostic).is_some_and(|(caller, span, operation)| {
            self.0.contains(&site(caller, span, operation))
        })
    }
}
