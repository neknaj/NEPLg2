use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::ast::{MatchArm, MatchExpr, MatchPattern, Visibility};
use crate::diagnostic::type_display::type_name;
use crate::diagnostic_codes::TypeDiagnosticCode;
use crate::hir::{HirExpr, HirExprKind, HirMatchArm, HirMatchBindMode, HirMatchPattern};
use crate::span::Span;
use crate::types::{EnumVariantInfo, TypeId, TypeKind};

use super::binding_rules::{check_shadow, Declaration};
use super::diagnostics::type_error;
use super::env::{Binding, BindingKind};
use super::syntax_helpers::{checked_integer, variant_member_tail};
use super::{BlockChecker, ScalarMatchKind};

impl<'a> BlockChecker<'a> {
    pub(super) fn check_match_expr(
        &mut self,
        m: &MatchExpr,
        expected_result: Option<TypeId>,
    ) -> Option<(HirExpr, TypeId)> {
        // パターンが制約するのは照合対象の型である。match 全体の期待型は
        // 各分岐の末尾の式にだけ伝え、照合対象の候補選択には使わない。
        let expected_scrut_ty = self.infer_expected_type_from_match_arms(&m.arms);
        let checkpoint = self.ctx.checkpoint();
        let diagnostics_len = self.diagnostics.len();
        let failed_calls_len = self.failed_call_results.len();
        let label_mark = self.labels.mark();
        let pending_trait_bound_checks_len = self.pending_trait_bound_checks.len();
        let pending_struct_values_len = self.pending_struct_values.len();
        let mut tmp_stack = Vec::new();
        if let Some((scrut_expr, _)) = self.check_prefix(&m.scrutinee, 0, &mut tmp_stack, None) {
            // 呼び出しが失敗しても、パターンから型を推論できるときは再試行する。
            if expected_scrut_ty.is_none() || !self.failed_call_results.contains(&scrut_expr.ty) {
                if let Some(result) =
                    self.check_match_expr_from_scrutinee(m, scrut_expr, expected_result)
                {
                    self.ctx.commit(checkpoint);
                    return Some(result);
                }
            }
        }

        if expected_scrut_ty.is_some() {
            self.diagnostics.truncate(diagnostics_len);
            self.failed_call_results.truncate(failed_calls_len);
            self.labels.restore(label_mark);
            self.pending_trait_bound_checks
                .truncate(pending_trait_bound_checks_len);
            self.pending_struct_values
                .truncate(pending_struct_values_len);
            self.ctx.rollback(checkpoint);
            let mut tmp_stack = Vec::new();
            if let Some((scrut_expr, _)) =
                self.check_prefix(&m.scrutinee, 0, &mut tmp_stack, expected_scrut_ty)
            {
                return self.check_match_expr_from_scrutinee(m, scrut_expr, expected_result);
            }
        } else {
            self.ctx.commit(checkpoint);
        }
        None
    }

    fn check_match_expr_from_scrutinee(
        &mut self,
        m: &MatchExpr,
        scrut_expr: HirExpr,
        expected_result: Option<TypeId>,
    ) -> Option<(HirExpr, TypeId)> {
        let scrut_ty = scrut_expr.ty;
        if self.failed_call_results.contains(&scrut_ty) {
            return Some((scrut_expr, scrut_ty));
        }
        let resolved_ty = self.ctx.resolve(scrut_ty);
        if let Some((owner, variants, bind_mode)) = self.match_enum_subject_for_type(resolved_ty) {
            return self.check_enum_match_expr(
                m,
                scrut_expr,
                &owner,
                variants,
                bind_mode,
                expected_result,
            );
        }
        let scalar = match self.ctx.get(resolved_ty) {
            TypeKind::I32 => Some(ScalarMatchKind::I32),
            TypeKind::U8 => Some(ScalarMatchKind::U8),
            TypeKind::Bool => Some(ScalarMatchKind::Bool),
            TypeKind::Char => Some(ScalarMatchKind::Char),
            _ => None,
        };
        if let Some(kind) = scalar {
            return self.check_scalar_match_expr(m, scrut_expr, kind, expected_result);
        }
        self.diagnostics.push(type_error(
            TypeDiagnosticCode::MatchScrutineeNotEnum,
            "match scrutinee must be an enum, bool, char, i32, or u8",
            m.span,
        ));
        None
    }

    fn match_enum_subject_for_type(
        &mut self,
        resolved_ty: TypeId,
    ) -> Option<(String, Vec<EnumVariantInfo>, HirMatchBindMode)> {
        let (target, mode) = match self.ctx.get_ref(resolved_ty) {
            TypeKind::Reference(target, is_mut) => {
                (*target, HirMatchBindMode::Borrowed { is_mut: *is_mut })
            }
            _ => (resolved_ty, HirMatchBindMode::Owned),
        };
        let target = self.ctx.resolve(target);
        match self.ctx.get(target) {
            TypeKind::Enum { name, variants, .. } => Some((name, variants, mode)),
            TypeKind::Apply { base, args } => {
                let base = self.ctx.resolve(base);
                let TypeKind::Enum {
                    name,
                    type_params,
                    mut variants,
                    ..
                } = self.ctx.get(base)
                else {
                    return None;
                };
                if type_params.len() != args.len() {
                    return None;
                }
                let mapping = type_params.into_iter().zip(args).collect();
                for variant in &mut variants {
                    variant.payload = variant.payload.map(|p| self.ctx.substitute(p, &mapping));
                }
                Some((name, variants, mode))
            }
            _ => None,
        }
    }

    fn check_enum_match_expr(
        &mut self,
        m: &MatchExpr,
        scrut_expr: HirExpr,
        subject: &str,
        variants: Vec<EnumVariantInfo>,
        subject_bind_mode: HirMatchBindMode,
        expected_result: Option<TypeId>,
    ) -> Option<(HirExpr, TypeId)> {
        let mut invalid_variant = false;
        let mut seen = alloc::collections::BTreeSet::new();
        let mut saw_wildcard = false;
        let mut arms_hir = Vec::new();
        let mut result_ty = None;
        for (idx, arm) in m.arms.iter().enumerate() {
            let (variant, bind) = match &arm.pattern {
                MatchPattern::Variant { name, bind } => (name, bind),
                MatchPattern::Wildcard { span } => {
                    if idx + 1 != m.arms.len() {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::MatchWildcardNotLast,
                            "wildcard match arm must be last",
                            *span,
                        ));
                    }
                    if saw_wildcard {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::MatchDuplicateArm,
                            "duplicate match arm",
                            *span,
                        ));
                        continue;
                    }
                    saw_wildcard = true;
                    self.env.push_scope();
                    let checked = self.check_block(&arm.body, 0, false, expected_result);
                    self.env.pop_scope();
                    let (blk, val_ty) = checked?;
                    let body_ty = val_ty.unwrap_or(self.ctx.unit());
                    self.check_match_arm_result_type(&mut result_ty, body_ty, &blk);
                    arms_hir.push(HirMatchArm {
                        pattern: HirMatchPattern::Wildcard,
                        bind_local: None,
                        bind_ty: None,
                        bind_mode: None,
                        body: HirExpr {
                            ty: body_ty,
                            kind: HirExprKind::Block(blk),
                            span: arm.span,
                        },
                    });
                    continue;
                }
                _ => {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPatternUnsupported,
                        "unsupported match pattern for enum scrutinee",
                        arm.span,
                    ));
                    continue;
                }
            };
            let member = variant_member_tail(&variant.name);
            let owner_error = match self.match_variant_owner(variant, Some(subject)) {
                Ok(Some(owner)) if owner != subject => {
                    let prefix = crate::qualified_name::split_member_tail(&variant.name)?.0;
                    Some(type_error(
                        TypeDiagnosticCode::MatchVariantUnknown,
                        alloc::format!("this pattern names `{owner}`, but the matched value has type `{subject}`"),
                        self.pattern_qualifier_span(variant, prefix),
                    ).with_help(alloc::format!("use a variant declared by `{subject}`")))
                }
                Err(error) => Some(error),
                _ => None,
            };
            if let Some(error) = owner_error {
                self.diagnostics.push(error);
                invalid_variant = true;
                continue;
            }
            let Some(var_info) = variants.iter().find(|v| v.name == member) else {
                let span = Self::pattern_member_span(variant, member);
                self.diagnostics.push(type_error(
                    TypeDiagnosticCode::MatchVariantUnknown,
                    alloc::format!("enum `{subject}` has no variant named `{member}`"),
                    span,
                ));
                invalid_variant = true;
                continue;
            };
            if !seen.insert(member.to_string()) {
                self.diagnostics.push(type_error(
                    TypeDiagnosticCode::MatchDuplicateArm,
                    "duplicate match arm",
                    variant.span,
                ));
                continue;
            }
            let bind_ty = bind.as_ref().and_then(|_| {
                var_info.payload.map(|payload| match subject_bind_mode {
                    HirMatchBindMode::Owned => payload,
                    HirMatchBindMode::Borrowed { is_mut } => self.ctx.reference(payload, is_mut),
                })
            });
            let bind_mode = bind
                .as_ref()
                .and_then(|_| var_info.payload.map(|_| subject_bind_mode));
            self.env.push_scope();
            if let Some(bind) = bind {
                if let Some(pty) = bind_ty {
                    if bind.name != "_" {
                        check_shadow(
                            &mut self.diagnostics,
                            self.env,
                            self.import_resolution,
                            bind,
                            Declaration::Value("match binding"),
                            false,
                        );
                        let _ = self.env.insert_local(Binding {
                            name: bind.name.clone(),
                            ty: pty,
                            visibility: Visibility::Private,
                            mutable: false,
                            no_shadow: false,
                            defined: true,
                            span: bind.span,
                            kind: BindingKind::Var(None),
                        });
                    }
                } else {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPayloadBindingInvalid,
                        "variant has no payload to bind",
                        bind.span,
                    ));
                }
            }
            let bind_local = bind.as_ref().map(|b| self.env.local_name(&b.name, b.span));
            let checked = self.check_block(&arm.body, 0, false, expected_result);
            self.env.pop_scope();
            let (blk, val_ty) = checked?;
            let body_ty = val_ty.unwrap_or(self.ctx.unit());
            self.check_match_arm_result_type(&mut result_ty, body_ty, &blk);
            arms_hir.push(HirMatchArm {
                pattern: HirMatchPattern::Variant(variant.name.clone()),
                bind_local,
                bind_ty,
                bind_mode,
                body: HirExpr {
                    ty: body_ty,
                    kind: HirExprKind::Block(blk),
                    span: arm.span,
                },
            });
        }
        if !saw_wildcard && !invalid_variant {
            for v in variants {
                if !seen.contains(&v.name) {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchNonExhaustive,
                        "non-exhaustive match",
                        m.span,
                    ));
                    break;
                }
            }
        }
        let rty = result_ty.map_or_else(
            || {
                if invalid_variant {
                    self.ctx.fresh_var(None)
                } else {
                    self.ctx.unit()
                }
            },
            |(ty, _)| ty,
        );
        Some((
            HirExpr {
                ty: rty,
                kind: HirExprKind::Match {
                    scrutinee: Box::new(scrut_expr),
                    arms: arms_hir,
                },
                span: m.span,
            },
            rty,
        ))
    }

    pub(super) fn check_scalar_match_expr(
        &mut self,
        m: &MatchExpr,
        scrut_expr: HirExpr,
        kind: ScalarMatchKind,
        expected_result: Option<TypeId>,
    ) -> Option<(HirExpr, TypeId)> {
        let mut seen_i32 = alloc::collections::BTreeSet::new();
        let mut seen_true = false;
        let mut seen_false = false;
        let mut saw_wildcard = false;
        let mut arms_hir = Vec::new();
        let mut result_ty = None;

        for (idx, arm) in m.arms.iter().enumerate() {
            let hir_pattern = match self.scalar_match_pattern(kind, arm, idx + 1 == m.arms.len()) {
                Some(p) => p,
                None => continue,
            };
            match &hir_pattern {
                HirMatchPattern::IntLiteral(v) => {
                    if !seen_i32.insert(*v) {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::MatchDuplicateArm,
                            "duplicate match arm",
                            arm.span,
                        ));
                        continue;
                    }
                }
                HirMatchPattern::BoolLiteral(true) => {
                    if seen_true {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::MatchDuplicateArm,
                            "duplicate match arm",
                            arm.span,
                        ));
                        continue;
                    }
                    seen_true = true;
                }
                HirMatchPattern::BoolLiteral(false) => {
                    if seen_false {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::MatchDuplicateArm,
                            "duplicate match arm",
                            arm.span,
                        ));
                        continue;
                    }
                    seen_false = true;
                }
                HirMatchPattern::Wildcard => {
                    if saw_wildcard {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::MatchDuplicateArm,
                            "duplicate match arm",
                            arm.span,
                        ));
                        continue;
                    }
                    saw_wildcard = true;
                }
                HirMatchPattern::Variant(_) => {}
            }

            let (blk, val_ty) = self.check_block(&arm.body, 0, false, expected_result)?;
            let body_ty = val_ty.unwrap_or(self.ctx.unit());
            self.check_match_arm_result_type(&mut result_ty, body_ty, &blk);
            arms_hir.push(HirMatchArm {
                pattern: hir_pattern,
                bind_local: None,
                bind_ty: None,
                bind_mode: None,
                body: HirExpr {
                    ty: body_ty,
                    kind: HirExprKind::Block(blk),
                    span: arm.span,
                },
            });
        }

        let exhaustive = match kind {
            ScalarMatchKind::Bool => saw_wildcard || (seen_true && seen_false),
            ScalarMatchKind::I32 | ScalarMatchKind::U8 | ScalarMatchKind::Char => saw_wildcard,
        };
        if !exhaustive {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::MatchNonExhaustive,
                "non-exhaustive match",
                m.span,
            ));
        }
        let rty = result_ty.map_or(self.ctx.unit(), |(ty, _)| ty);
        Some((
            HirExpr {
                ty: rty,
                kind: HirExprKind::Match {
                    scrutinee: Box::new(scrut_expr),
                    arms: arms_hir,
                },
                span: m.span,
            },
            rty,
        ))
    }

    pub(super) fn scalar_match_pattern(
        &mut self,
        kind: ScalarMatchKind,
        arm: &MatchArm,
        is_last: bool,
    ) -> Option<HirMatchPattern> {
        match &arm.pattern {
            MatchPattern::IntLiteral { text, span } => {
                if kind == ScalarMatchKind::Bool {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPatternUnsupported,
                        "integer literal match arm cannot match bool",
                        *span,
                    ));
                    return None;
                }
                if kind == ScalarMatchKind::Char {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPatternUnsupported,
                        "integer literal match arm cannot match char",
                        *span,
                    ));
                    return None;
                }
                let value = checked_integer(text, *span)
                    .map_err(|diagnostic| self.diagnostics.push(diagnostic))
                    .ok()?;
                if kind == ScalarMatchKind::U8 && !(0..=255).contains(&value) {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPatternUnsupported,
                        "u8 match literal must be in 0..=255",
                        *span,
                    ));
                    return None;
                }
                Some(HirMatchPattern::IntLiteral(value))
            }
            MatchPattern::BoolLiteral { value, span } => {
                if kind != ScalarMatchKind::Bool {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPatternUnsupported,
                        "bool literal match arm cannot match this scrutinee type",
                        *span,
                    ));
                    return None;
                }
                Some(HirMatchPattern::BoolLiteral(*value))
            }
            MatchPattern::CharLiteral { value, span } => {
                if kind == ScalarMatchKind::Bool {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPatternUnsupported,
                        "char literal match arm cannot match this scrutinee type",
                        *span,
                    ));
                    return None;
                }
                if *value > i32::MAX as u32 {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPatternUnsupported,
                        "char literal is outside current i32-backed codegen range",
                        *span,
                    ));
                    return None;
                }
                if kind == ScalarMatchKind::U8 && *value > 255 {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPatternUnsupported,
                        "char literal match arm does not fit in u8",
                        *span,
                    ));
                    return None;
                }
                Some(HirMatchPattern::IntLiteral(*value as i32))
            }
            MatchPattern::Wildcard { span } => {
                if !is_last {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchWildcardNotLast,
                        "wildcard match arm must be last",
                        *span,
                    ));
                }
                Some(HirMatchPattern::Wildcard)
            }
            MatchPattern::Variant { name, bind } => {
                if bind.is_some() {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPayloadBindingInvalid,
                        "literal match arms cannot bind payloads",
                        name.span,
                    ));
                    return None;
                }
                if kind == ScalarMatchKind::Bool {
                    match name.name.as_str() {
                        "true" => Some(HirMatchPattern::BoolLiteral(true)),
                        "false" => Some(HirMatchPattern::BoolLiteral(false)),
                        _ => {
                            self.diagnostics.push(type_error(
                                TypeDiagnosticCode::MatchPatternUnsupported,
                                "bool match arms must be true, false, or _",
                                name.span,
                            ));
                            None
                        }
                    }
                } else if kind == ScalarMatchKind::Char {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPatternUnsupported,
                        "char match arms must be char literals or _",
                        name.span,
                    ));
                    None
                } else {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::MatchPatternUnsupported,
                        "integer match arms must be integer literals or _",
                        name.span,
                    ));
                    None
                }
            }
        }
    }

    fn check_match_arm_result_type(
        &mut self,
        result: &mut Option<(TypeId, Span)>,
        ty: TypeId,
        body: &crate::hir::HirBlock,
    ) {
        let span = body
            .lines
            .last()
            .filter(|line| !line.drop_result)
            .map_or(body.span, |line| line.expr.span);
        // 全分岐が終了すれば match 自身も never になる。値を返す分岐が
        // 存在すれば、そのうち先頭の式を後続の分岐との比較に用いる。
        let Some((first, first_span)) = *result else {
            *result = Some((ty, span));
            return;
        };
        if matches!(
            self.ctx.get_ref(self.ctx.resolve_id(first)),
            TypeKind::Never
        ) {
            *result = Some((ty, span));
            return;
        }
        if self.ctx.unify(first, ty).is_err() {
            let expected = type_name(self.ctx, first);
            let actual = type_name(self.ctx, ty);
            self.diagnostics.push(
                type_error(
                    TypeDiagnosticCode::MatchArmsMismatch,
                    alloc::format!("this match arm returns `{actual}`, expected `{expected}`"),
                    span,
                )
                .with_secondary_label(
                    first_span,
                    Some(alloc::format!("this arm returns `{expected}`")),
                )
                .with_help("make the last expression of each returning arm produce the same type"),
            );
        }
    }
}
