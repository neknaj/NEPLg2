use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{
    Effect, IntrinsicExpr, Literal, PrefixExpr, PrefixItem, Symbol, Visibility,
};
use crate::backend_scalar_type::BackendScalarType;
use crate::diagnostic_codes::{EffectDiagnosticCode, ResolveDiagnosticCode, TypeDiagnosticCode};
use crate::effects::intrinsic_effect;
use crate::hir::{HirExpr, HirExprKind};
use crate::resource_primitives::{
    compiler_memory_value_type, CollectionSlotBorrowPrimitive, CollectionSlotLifecyclePrimitive,
};
use crate::source_map::CompilerMemoryType;
use crate::span::Span;
use crate::types::{TypeId, TypeKind};

use super::binding_rules::{check_shadow, Declaration};
use super::call_expectations::NameRole;
use super::control_special::ControlSpecialFunction;
use super::diagnostics::{effect_error, resolve_error, type_error};
use super::env::{Binding, BindingKind};
use super::model::EntryOrigin;
use super::syntax_helpers::split_qualified_name;
use super::trait_check::TraitSelfTypeInference;
use super::traits::TraitId;
use super::type_expectation::TypeExpectation;
use super::{
    AssignKind, BlockChecker, CoreIntrinsicKind, CoreIntrinsicResultKind, FieldAccessorKind,
    ScalarIntrinsicKind, ScalarIntrinsicType, StackEntry,
};

fn prefix_check_dump_enabled() -> bool {
    #[cfg(target_os = "none")]
    {
        false
    }
    #[cfg(not(target_os = "none"))]
    {
        std::env::var("NEPL_DUMP_HIR").is_ok()
    }
}

macro_rules! prefix_check_log {
    ($($arg:tt)*) => {{
        #[cfg(target_os = "none")]
        {
            let _ = core::format_args!($($arg)*);
        }
        #[cfg(not(target_os = "none"))]
        {
            std::eprintln!($($arg)*);
        }
    }};
}

macro_rules! prefix_check_dump {
    ($($arg:tt)*) => {
        if prefix_check_dump_enabled() {
            prefix_check_log!($($arg)*);
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CollectionSlotLifecycleAnchor {
    RawPointer {
        value_ty: TypeId,
    },
    OwnerToken {
        value_ty: TypeId,
        access: OwnerTokenAnchorAccess,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OwnerTokenAnchorAccess {
    Borrowed,
    ByValue,
}

impl CollectionSlotLifecycleAnchor {
    const fn value_ty(self) -> TypeId {
        match self {
            Self::RawPointer { value_ty } | Self::OwnerToken { value_ty, .. } => value_ty,
        }
    }

    const fn is_owner_token(self) -> bool {
        match self {
            Self::OwnerToken { .. } => true,
            Self::RawPointer { .. } => false,
        }
    }

    const fn is_borrowed_owner_token(self) -> bool {
        match self {
            Self::OwnerToken {
                access: OwnerTokenAnchorAccess::Borrowed,
                ..
            } => true,
            Self::OwnerToken {
                access: OwnerTokenAnchorAccess::ByValue,
                ..
            }
            | Self::RawPointer { .. } => false,
        }
    }
}

impl<'a> BlockChecker<'a> {
    fn core_intrinsic_type_id(
        &mut self,
        core_intrinsic: CoreIntrinsicKind,
        type_args: &[TypeId],
        intrinsic: &IntrinsicExpr,
    ) -> TypeId {
        match core_intrinsic.result_kind() {
            CoreIntrinsicResultKind::I32 => self.ctx.i32(),
            CoreIntrinsicResultKind::Unit => self.ctx.unit(),
            CoreIntrinsicResultKind::Never => self.ctx.never(),
            CoreIntrinsicResultKind::FirstTypeArgOrUnit => type_args
                .first()
                .copied()
                .unwrap_or_else(|| self.ctx.unit()),
            CoreIntrinsicResultKind::SourcePosition => {
                let arity_ok = self.validate_intrinsic_arity(intrinsic, 1, 0);
                let [ty] = type_args else { return self.ctx.unit() };
                if arity_ok && !crate::layout::aggregate_matches_fields(self.ctx, *ty, &[self.ctx.i32(); 3]) {
                    self.diagnostics.push(
                        type_error(
                            TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                            format!(
                                "`{}` needs three `i32` fields to store a source position, found `{}`",
                                intrinsic.name, self.ctx.type_to_string(*ty)
                            ),
                            intrinsic.type_args[0].span(),
                        )
                        .with_help("use a struct or tuple with a file ID, start byte offset and end byte offset in that order"),
                    );
                }
                *ty
            }
        }
    }

    fn scalar_intrinsic_type_id(&mut self, scalar_type: ScalarIntrinsicType) -> TypeId {
        match scalar_type {
            ScalarIntrinsicType::I32 => self.ctx.i32(),
            ScalarIntrinsicType::I64 => BackendScalarType::I64.type_id(self.ctx),
            ScalarIntrinsicType::U8 => self.ctx.u8(),
            ScalarIntrinsicType::U32 => BackendScalarType::U32.type_id(self.ctx),
            ScalarIntrinsicType::U64 => BackendScalarType::U64.type_id(self.ctx),
            ScalarIntrinsicType::F32 => self.ctx.f32(),
            ScalarIntrinsicType::Char => self.ctx.char(),
            ScalarIntrinsicType::Str => self.ctx.str(),
        }
    }

    fn validate_scalar_intrinsic_args(
        &mut self,
        scalar_intrinsic: ScalarIntrinsicKind,
        args: &[HirExpr],
        span: Span,
    ) {
        let expected_arg_count = scalar_intrinsic.argument_count();
        if args.len() != expected_arg_count {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgArityMismatch,
                format!(
                    "{} expects {} arguments",
                    scalar_intrinsic.intrinsic_name(),
                    expected_arg_count
                ),
                span,
            ));
            return;
        }

        let expected = self.scalar_intrinsic_type_id(scalar_intrinsic.input_type());
        if let Err(_) = self.ctx.unify(args[0].ty, expected) {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                format!(
                    "intrinsic argument type mismatch (expected {})",
                    self.ctx.type_to_string(expected)
                ),
                span,
            ));
        }
    }

    fn validate_intrinsic_arity(
        &mut self,
        intrinsic: &IntrinsicExpr,
        expected_types: usize,
        expected_args: usize,
    ) -> bool {
        let found_types = intrinsic.type_args.len();
        let found_args = intrinsic.args.len();
        if found_types != expected_types {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicTypeArgArityMismatch,
                format!(
                    "`{}` expects {} type argument{}, found {}",
                    intrinsic.name,
                    expected_types,
                    if expected_types == 1 { "" } else { "s" },
                    found_types
                ),
                intrinsic.name_span,
            ));
        }
        if found_args != expected_args {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgArityMismatch,
                format!(
                    "`{}` expects {} argument{}, found {}",
                    intrinsic.name,
                    expected_args,
                    if expected_args == 1 { "" } else { "s" },
                    found_args
                ),
                intrinsic.name_span,
            ));
        }
        found_types == expected_types && found_args == expected_args
    }

    fn validate_collection_slot_lifecycle_intrinsic(
        &mut self,
        primitive: CollectionSlotLifecyclePrimitive,
        type_args: &[TypeId],
        args: &[HirExpr],
        intrinsic: &IntrinsicExpr,
    ) {
        let capability_span = intrinsic.name_span;
        if !self.collection_slot_lifecycle_boundary_allowed(primitive, capability_span) {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::CollectionSlotLifecycleBoundaryRestricted,
                "collection slot lifecycle intrinsic requires compiler-proven source evidence",
                capability_span,
            ));
        }

        if !self.validate_intrinsic_arity(
            intrinsic,
            primitive.type_arg_count(),
            primitive.argument_count(),
        ) {
            return;
        }

        if let Some(anchor) = args.first() {
            match self.collection_slot_lifecycle_anchor(anchor.ty) {
                Some(anchor_kind) => {
                    if primitive.requires_storage_pair() {
                        self.validate_collection_storage_relocate_anchor_pair(
                            anchor_kind,
                            args,
                            intrinsic.span,
                        );
                        return;
                    }
                    if primitive.requires_storage_transform_range() {
                        self.validate_collection_slot_transform_range_anchors(
                            anchor_kind,
                            type_args,
                            args,
                            intrinsic,
                        );
                        return;
                    }
                    if !primitive.has_slot_offset() && !anchor_kind.is_owner_token() {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                            "collection slot storage lifecycle target must be a compiler owner token",
                            anchor.span,
                        ));
                    }
                    if anchor_kind.is_owner_token() && !anchor_kind.is_borrowed_owner_token() {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                            "collection slot owner token lifecycle target must be borrowed",
                            anchor.span,
                        ));
                    }
                    // Resource IR は解放時にも型引数で Copy を判定する。領域の要素型と一致する必要がある。
                    self.validate_collection_slot_lifecycle_anchor_value_type(
                        anchor_kind,
                        intrinsic,
                        type_args,
                        anchor.span,
                    );
                }
                None => {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                        "collection slot lifecycle target must be a compiler memory pointer or owner token with an element type",
                        anchor.span,
                    ));
                }
            }
        }

        if primitive.has_slot_offset() {
            let offset_ty = args[1].ty;
            let i32_ty = self.ctx.i32();
            if let Err(_) = self.ctx.unify(offset_ty, i32_ty) {
                self.diagnostics.push(type_error(
                    TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                    "collection slot lifecycle offset must be i32 byte offset",
                    args[1].span,
                ));
            }
        }
        if primitive.requires_storage_drop_traversal() {
            let initialized_count_ty = args[1].ty;
            let i32_ty = self.ctx.i32();
            if let Err(_) = self.ctx.unify(initialized_count_ty, i32_ty) {
                self.diagnostics.push(type_error(
                    TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                    "collection slot drop traversal initialized count must be i32",
                    args[1].span,
                ));
            }
        }
        if primitive.requires_storage_transform_range() {
            let i32_ty = self.ctx.i32();
            for index in [1, 3] {
                if let Some(arg) = args.get(index) {
                    if let Err(_) = self.ctx.unify(arg.ty, i32_ty) {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                            "collection slot transform range initialized count must be i32",
                            arg.span,
                        ));
                    }
                }
            }
        }
    }

    fn validate_collection_slot_borrow_intrinsic(
        &mut self,
        primitive: CollectionSlotBorrowPrimitive,
        type_args: &[TypeId],
        args: &[HirExpr],
        intrinsic: &IntrinsicExpr,
    ) {
        let capability_span = intrinsic.name_span;
        if !self.collection_slot_borrow_boundary_allowed(primitive, capability_span) {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::CollectionSlotLifecycleBoundaryRestricted,
                "collection slot borrow intrinsic requires compiler-proven source evidence",
                capability_span,
            ));
        }

        if !self.validate_intrinsic_arity(
            intrinsic,
            primitive.type_arg_count(),
            primitive.argument_count(),
        ) {
            return;
        }

        if let Some(anchor) = args.first() {
            match self.collection_slot_lifecycle_anchor(anchor.ty) {
                Some(anchor_kind) => {
                    if !anchor_kind.is_owner_token() {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                            "collection slot borrow target must be a compiler owner token",
                            anchor.span,
                        ));
                    } else if !anchor_kind.is_borrowed_owner_token() {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                            "collection slot borrow target must be borrowed",
                            anchor.span,
                        ));
                    }
                    self.validate_collection_slot_lifecycle_anchor_value_type(
                        anchor_kind,
                        intrinsic,
                        type_args,
                        anchor.span,
                    );
                }
                None => {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                        "collection slot borrow target must be a borrowed compiler owner token with an element type",
                        anchor.span,
                    ));
                }
            }
        }

        let offset_ty = args[1].ty;
        let i32_ty = self.ctx.i32();
        if let Err(_) = self.ctx.unify(offset_ty, i32_ty) {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                "collection slot borrow offset must be i32 byte offset",
                args[1].span,
            ));
        }
    }

    fn validate_collection_storage_relocate_anchor_pair(
        &mut self,
        old_anchor: CollectionSlotLifecycleAnchor,
        args: &[HirExpr],
        span: Span,
    ) {
        if !old_anchor.is_owner_token() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                "collection slot storage relocate old target must be a compiler owner token",
                args.first().map(|arg| arg.span).unwrap_or(span),
            ));
        } else if !old_anchor.is_borrowed_owner_token() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                "collection slot storage relocate old target must be borrowed",
                args.first().map(|arg| arg.span).unwrap_or(span),
            ));
        }
        let Some(new_arg) = args.get(1) else {
            return;
        };
        let Some(new_anchor) = self.collection_slot_lifecycle_anchor(new_arg.ty) else {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                "collection slot storage relocate new target must be a compiler owner token",
                new_arg.span,
            ));
            return;
        };
        if !new_anchor.is_owner_token() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                "collection slot storage relocate new target must be a compiler owner token",
                new_arg.span,
            ));
        } else if !new_anchor.is_borrowed_owner_token() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                "collection slot storage relocate new target must be borrowed",
                new_arg.span,
            ));
        }
        if self
            .ctx
            .unify(old_anchor.value_ty(), new_anchor.value_ty())
            .is_err()
        {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                "collection slot storage relocate owner token element types must match",
                new_arg.span,
            ));
        }
    }

    fn validate_collection_slot_transform_range_anchors(
        &mut self,
        source_anchor: CollectionSlotLifecycleAnchor,
        type_args: &[TypeId],
        args: &[HirExpr],
        intrinsic: &IntrinsicExpr,
    ) {
        self.validate_collection_slot_transform_range_anchor(
            source_anchor,
            intrinsic,
            type_args,
            args.first().map(|arg| arg.span).unwrap_or(intrinsic.span),
            "collection slot transform range source storage must be a borrowed compiler owner token",
        );
        let Some(output_arg) = args.get(2) else {
            return;
        };
        let Some(output_anchor) = self.collection_slot_lifecycle_anchor(output_arg.ty) else {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                "collection slot transform range output storage must be a borrowed compiler owner token",
                output_arg.span,
            ));
            return;
        };
        self.validate_collection_slot_transform_range_anchor(
            output_anchor,
            intrinsic,
            type_args,
            output_arg.span,
            "collection slot transform range output storage must be a borrowed compiler owner token",
        );
        let i32_ty = self.ctx.i32();
        for index in [1, 3] {
            if let Some(arg) = args.get(index) {
                if let Err(_) = self.ctx.unify(arg.ty, i32_ty) {
                    self.diagnostics.push(type_error(
                        TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                        "collection slot transform range initialized count must be i32",
                        arg.span,
                    ));
                }
            }
        }
        if self
            .ctx
            .unify(source_anchor.value_ty(), output_anchor.value_ty())
            .is_err()
        {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                "collection slot transform range source and output element types must match",
                output_arg.span,
            ));
        }
    }

    fn validate_collection_slot_transform_range_anchor(
        &mut self,
        anchor: CollectionSlotLifecycleAnchor,
        intrinsic: &IntrinsicExpr,
        type_args: &[TypeId],
        span: Span,
        message: &'static str,
    ) {
        if !anchor.is_owner_token() || !anchor.is_borrowed_owner_token() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                message,
                span,
            ));
            return;
        }
        self.validate_collection_slot_lifecycle_anchor_value_type(
            anchor, intrinsic, type_args, span,
        );
    }

    fn collection_slot_lifecycle_anchor(
        &self,
        ty: TypeId,
    ) -> Option<CollectionSlotLifecycleAnchor> {
        let resolved = self.ctx.resolve_named_type_id(self.ctx.resolve_id(ty));
        match self.ctx.get_ref(resolved) {
            TypeKind::Reference(target, _) => self
                .collection_slot_lifecycle_anchor_from_memory_type(
                    *target,
                    OwnerTokenAnchorAccess::Borrowed,
                ),
            _ => self.collection_slot_lifecycle_anchor_from_memory_type(
                ty,
                OwnerTokenAnchorAccess::ByValue,
            ),
        }
    }

    fn collection_slot_lifecycle_anchor_from_memory_type(
        &self,
        ty: TypeId,
        access: OwnerTokenAnchorAccess,
    ) -> Option<CollectionSlotLifecycleAnchor> {
        let (memory_type, value_ty) = compiler_memory_value_type(self.ctx, ty)?;
        match memory_type {
            CompilerMemoryType::RawPointer => {
                Some(CollectionSlotLifecycleAnchor::RawPointer { value_ty })
            }
            CompilerMemoryType::OwnerToken => {
                Some(CollectionSlotLifecycleAnchor::OwnerToken { value_ty, access })
            }
        }
    }

    fn validate_collection_slot_lifecycle_anchor_value_type(
        &mut self,
        anchor: CollectionSlotLifecycleAnchor,
        intrinsic: &IntrinsicExpr,
        type_args: &[TypeId],
        span: Span,
    ) {
        let element = anchor.value_ty();
        for (source, &declared) in intrinsic.type_args.iter().zip(type_args) {
            if self.ctx.unify(element, declared).is_err() {
                let expected = self.ctx.type_to_string(element);
                let found = self.ctx.type_to_string(declared);
                self.diagnostics.push(
                    type_error(
                        TypeDiagnosticCode::IntrinsicArgTypeMismatch,
                        format!(
                            "`{}` expects element type `{}`, found `{}`",
                            intrinsic.name, expected, found
                        ),
                        source.span(),
                    )
                    .with_secondary_label(span, Some(format!("this storage holds `{}`", expected)))
                    .with_help("use the element type of the storage as the type argument"),
                );
            }
        }
    }

    /// 組み込みの前置演算も、区切りの候補を調べるときと式を検査するときに
    /// 同じ仮引数型と結果型を使用する。型変数は出現ごとに生成する。
    pub(super) fn prefix_operator_type(&mut self, symbol: &Symbol) -> Option<TypeId> {
        let (params, result) = match symbol {
            Symbol::AddrOf { mutable, .. } => {
                let ty = self.ctx.fresh_var(None);
                (vec![ty], self.ctx.reference(ty, *mutable))
            }
            Symbol::Deref(_) => {
                let ty = self.ctx.fresh_var(None);
                (vec![self.ctx.reference(ty, false)], ty)
            }
            Symbol::If(_) => {
                let ty = self.ctx.fresh_var(None);
                (vec![self.ctx.bool(), ty, ty], ty)
            }
            Symbol::While(_) => (vec![self.ctx.bool(), self.ctx.unit()], self.ctx.unit()),
            _ => return None,
        };
        Some(self.ctx.function(Vec::new(), params, result, Effect::Pure))
    }

    pub(super) fn check_prefix(
        &mut self,
        expr: &PrefixExpr,
        base_depth: usize,
        stack: &mut Vec<StackEntry>,
        expected_last_ty: Option<TypeId>,
    ) -> Option<HirExpr> {
        // Track indices of functions on the stack to avoid linear scanning in reduce_calls.
        // This makes reduction O(1) amortized instead of O(N^2).
        let mut open_calls: Vec<usize> = Vec::new();
        // Initialize open_calls from existing stack (if any)
        for (i, entry) in stack.iter().enumerate() {
            let rty = self.ctx.resolve(entry.ty);
            if entry.auto_call && matches!(self.ctx.get(rty), TypeKind::Function { .. }) {
                open_calls.push(i);
            }
        }

        let diagnostics_start = self.diagnostics.len();
        let mut annotation_labels = Vec::new();
        let mut last_expr: Option<HirExpr> = None;
        let mut pipe_pending: Option<Vec<StackEntry>> = None;
        let mut pipe_inputs = None;
        let last_pipe = expr
            .items
            .iter()
            .rposition(|item| matches!(item, PrefixItem::Pipe(_)));
        // 内側の型注釈は、その式が値を一つ返すまで外側の期待型に優先する。
        let mut pending_ascription =
            expected_last_ty.map(|t| TypeExpectation::block_result(t, base_depth));
        let mut outer_ascriptions = Vec::new();

        fn apply_completed_ascriptions(
            this: &mut BlockChecker,
            stack: &mut [StackEntry],
            pending: &mut Option<TypeExpectation>,
            outer: &mut Vec<TypeExpectation>,
            before_pipe: bool,
        ) -> bool {
            let mut applied = false;
            while let Some(expectation) = *pending {
                if (before_pipe && !expectation.ends_before_pipe())
                    || !expectation.applies_at_stack_len(stack.len())
                {
                    break;
                }
                let top = stack.last().unwrap();
                // 関数参照は値だが、自動適用する関数と代入はまだ引数を待っている。
                if top.assign.is_some()
                    || (top.auto_call && matches!(this.ctx.get(top.ty), TypeKind::Function { .. }))
                {
                    break;
                }
                this.apply_ascription(stack, expectation);
                *pending = outer.pop();
                applied = true;
            }
            applied
        }

        // let と set はパイプ全体の結果を受け取る。& と * は左辺の式に含める。
        fn is_assignment(entry: &StackEntry) -> bool {
            matches!(entry.assign, Some(AssignKind::Let | AssignKind::Set))
        }

        fn pipe_base_depth(stack: &[StackEntry], base_depth: usize) -> usize {
            stack
                .iter()
                .rposition(is_assignment)
                .map_or(base_depth, |pos| base_depth.max(pos + 1))
        }

        let leading_let = matches!(
            expr.items.first(),
            Some(PrefixItem::Symbol(Symbol::Let { .. }))
        );
        for (idx, item) in expr.items.iter().enumerate() {
            // std::eprintln!("  Item: {:?}", item);
            let next_is_pipe = matches!(expr.items.get(idx + 1), Some(PrefixItem::Pipe(_)));
            // パイプの途中では、現在の段が返す値を次の段の第一引数として検査する。
            // 注入前は左辺の入力型も末尾に残る。式全体の型注釈は最後の段で照合する。
            let before_pipe = last_pipe.is_some_and(|pipe| idx < pipe);
            let stage_result = if before_pipe && !matches!(
                item,
                PrefixItem::Pipe(_) | PrefixItem::Symbol(Symbol::Let { .. } | Symbol::Set { .. })
            ) {
                let base = pipe_base_depth(stack, base_depth);
                if matches!(item, PrefixItem::TypeAnnotation(..))
                    && pipe_pending.is_none() && stack.len() == base
                {
                    None
                } else {
                    let expected = pending_ascription
                        .filter(|e| e.base_depth() == base)
                        .map(|e| e.target());
                    pipe_inputs
                        .get_or_insert_with(|| self.pipe_input_types(&expr.items[idx..], expected))
                        .iter().rev().nth(usize::from(pipe_pending.is_some()))
                        .and_then(Option::as_ref)
                        .and_then(|stage| stage.ty)
                        .map(|ty| TypeExpectation::outer_consumer_argument(ty, base))
                }
            } else {
                None
            };
            let segment_expectation = |pending: Option<TypeExpectation>| {
                if before_pipe && !pending.is_some_and(TypeExpectation::ends_before_pipe) {
                    stage_result
                } else {
                    pending
                }
            };
            // 文字と整数の型は、ブロックと同様に式全体の期待型と前後の引数から決まる。
            let nested_expected = if matches!(
                item,
                PrefixItem::Match(..) | PrefixItem::Block(..) | PrefixItem::Literal(Literal::Char(_) | Literal::Int(_), _)
            ) {
                self.nested_expression_expectation(
                    stack, base_depth, segment_expectation(pending_ascription), &expr.items[idx..],
                )
            } else {
                None
            };
            match item {
                PrefixItem::Literal(lit, span) => {
                    let (ty, hir) = match lit {
                        Literal::Int(text) => self.integer_atom(text, *span, nested_expected),
                        Literal::Float(text) => {
                            let v = text.parse::<f32>().unwrap_or(0.0);
                            (self.ctx.f32(), HirExprKind::LiteralF32(v))
                        }
                        Literal::Bool(b) => (self.ctx.bool(), HirExprKind::LiteralBool(*b)),
                        Literal::Char(c) => {
                            let value = if *c <= i32::MAX as u32 {
                                *c as i32
                            } else {
                                self.diagnostics.push(type_error(
                                    TypeDiagnosticCode::LiteralCharOutOfRange,
                                    "char literal is outside current i32-backed codegen range",
                                    *span,
                                ));
                                0
                            };
                            (self.ctx.char(), HirExprKind::LiteralI32(value))
                        }
                        Literal::Str(s) => {
                            let id = self.string_table.intern(s.clone());
                            (self.ctx.str(), HirExprKind::LiteralStr(id))
                        }
                        Literal::Unit => (self.ctx.unit(), HirExprKind::Unit),
                    };
                    let mut entry = StackEntry {
                        ty,
                        expr: HirExpr {
                            ty,
                            kind: hir,
                            span: *span,
                        },
                        type_args: Vec::new(),
                        assign: None,
                        origin: match lit {
                            Literal::Char(_) => EntryOrigin::CharLiteral,
                            Literal::Int(_) => EntryOrigin::IntegerLiteral,
                            _ => Default::default(),
                        },
                        auto_call: true,
                    };
                    if let Some(target) = nested_expected {
                        if matches!(entry.origin, EntryOrigin::IntegerLiteral) {
                            // 各候補の仮引数が異なるときは、実引数がそろうまで選択を保留する。
                            self.apply_literal_context(&mut entry, target);
                        }
                        match self.char_literal_context_type(&entry, target) {
                            Some(Ok(resolved)) => {
                                entry.ty = resolved;
                                entry.expr.ty = resolved;
                            }
                            Some(Err(_)) => {
                                // 式全体の注釈とパイプ入力は、式の完成時に照合する。
                                // 直接呼び出しでは候補ごとに文字の範囲を検査する。
                                // それ以外の引数は、式の簡約でリテラルの情報を失う前に検査する。
                                let at_boundary = segment_expectation(pending_ascription)
                                    .is_some_and(|e| e.base_depth() == stack.len());
                                if !at_boundary && self.pending_consumer(stack, stack.len(), base_depth)
                                    .is_some_and(|pos| stack[pos].call_candidates().is_empty())
                                {
                                    self.apply_char_literal_context(&mut entry, target);
                                }
                            }
                            None => {}
                        }
                    }
                    last_expr = Some(entry.expr.clone());
                    stack.push(entry);
                }
                PrefixItem::Symbol(sym) => match sym {
                    Symbol::Ident(id, type_args, forced_value) => {
                        let symbol_depth = stack.len();
                        let qualified_bindings = self.lookup_qualified_bindings(id);
                        let in_let_self_init = stack.iter().rev().any(|e| {
                            matches!(e.assign, Some(AssignKind::Let))
                                && matches!(&e.expr.kind, HirExprKind::Var(n) if n == &id.name)
                        });
                        // 段の末尾では、外側の結果型を共有する仮引数にも注釈が及ぶ。
                        // 後続の引数がある間は、関数を適用した結果を渡す可能性が残る。
                        let argument_result = segment_expectation(pending_ascription).filter(|e| {
                            e.base_depth() < stack.len()
                                && pipe_pending.is_none()
                                && (idx + 1 == expr.items.len() || next_is_pipe)
                        });
                        let expected_argument = self.infer_expected_from_outer_consumer(
                            stack, stack.len(), 0, argument_result,
                        );
                        let expected_value = pending_ascription
                            .filter(|e| {
                                stack.len() == e.base_depth()
                                    && pipe_pending.is_none()
                                    && (idx + 1 >= expr.items.len() || e.ends_before_pipe())
                            })
                            .map(|e| e.target())
                            .or(expected_argument);
                        let function_targets = self.function_argument_targets(stack, expected_value);
                        if let Some(mut entry) = self.resolve_dotted_field_symbol(id, *forced_value) {
                            entry.auto_call = !*forced_value
                                && !self.expects_function_value(core::iter::once(entry.ty), &function_targets);
                            entry.origin = (*forced_value).into();
                            stack.push(entry);
                            last_expr = Some(stack.last().unwrap().expr.clone());
                        } else {
                            let selected_from_qualified = qualified_bindings.is_some();
                            let mut deferred_callables = None;
                            let selected_binding = if let Some((_, qualified)) = &qualified_bindings
                            {
                                if qualified.len() == 1 {
                                    Some(qualified[0].clone())
                                } else {
                                    None
                                }
                            } else {
                                let value_candidate = self
                                    .lookup_unqualified_value_for_read(id, !in_let_self_init)
                                    .cloned();
                                // 関数型の局所変数は自身の署名で呼び出す。明示参照は
                                // 束縛した値の自動適用を抑止し、同名の関数へ読み替えない。
                                let local_fn = value_candidate.as_ref().is_some_and(|b| {
                                    matches!(self.ctx.get_ref(self.ctx.resolve_id(b.ty)), TypeKind::Function { .. })
                                });
                                let arguments_follow = !next_is_pipe && idx + 1 < expr.items.len();
                                let head = stack.len() == base_depth || stack.last().is_some_and(is_assignment);
                                let mut call_position = pipe_pending.is_some() || (head && arguments_follow);
                                if let Some(value) = value_candidate.as_ref().filter(|_| {
                                    !*forced_value && !local_fn && !call_position && type_args.is_empty()
                                        && (arguments_follow || !function_targets.is_empty())
                                        && self.lookup_unqualified_callable_any(id).is_some()
                                }) {
                                    if !function_targets.is_empty()
                                        && !matches!(self.ctx.get_ref(self.ctx.resolve_id(value.ty)), TypeKind::Var(_))
                                    {
                                        call_position = true;
                                    } else if arguments_follow {
                                        match self.nested_name_role(
                                            stack, base_depth, segment_expectation(pending_ascription),
                                            &expr.items[idx..],
                                        ) {
                                            NameRole::Value => {}
                                            NameRole::Call => call_position = true,
                                            role @ (NameRole::Ambiguous | NameRole::Limit) => {
                                                let error = if role == NameRole::Limit {
                                                    type_error(
                                                        TypeDiagnosticCode::CallReductionLimitExceeded,
                                                        "too many possible argument boundaries in this expression",
                                                        id.span,
                                                    )
                                                } else {
                                                    type_error(
                                                        TypeDiagnosticCode::OverloadAmbiguous,
                                                        format!("`{}` can be read as a value or a function call here", id.name),
                                                        id.span,
                                                    )
                                                    .with_secondary_label(
                                                        value.span,
                                                        Some("this binding supplies the value".into()),
                                                    )
                                                };
                                                self.diagnostics.push(error.with_help(
                                                    "use a qualified function name or bind the intended call result separately",
                                                ));
                                                stack.truncate(base_depth + usize::from(leading_let));
                                                stack.push(self.failed_call_result(id.span));
                                                pipe_pending = None;
                                                pending_ascription = None;
                                                outer_ascriptions.clear();
                                                break;
                                            }
                                        }
                                    }
                                }
                                // 局所関数値には仮引数や戻り値を含む型が既に定まっている。
                                // 型引数は参照先が関数宣言の場合にだけ、後段の候補選択で処理する。
                                let preferred_callable = if !*forced_value
                                    && !local_fn
                                    && (call_position || !type_args.is_empty())
                                {
                                    self.lookup_unqualified_callable_any(id).cloned()
                                } else {
                                    None
                                };
                                let selected = preferred_callable
                                    .or(value_candidate)
                                    .or_else(|| self.lookup_unqualified_callable_any(id).cloned())
                                    .and_then(|binding| {
                                        // 式末でも引数を取らない候補があり得る。取り込み順に依存せず候補を選ぶ。
                                        if binding.kind.is_callable() {
                                            let candidates = self.lookup_all_unqualified_callables(id);
                                            if candidates.len() > 1 {
                                                deferred_callables = Some(candidates.into_iter().cloned().collect());
                                                return None;
                                            }
                                        }
                                        Some(binding)
                                    });
                                selected
                            };
                            // 式末の関数名に渡す引数がなく、呼び出しに引数を要する場合は、
                            // 値の利用先が束縛でも破棄でも、定義を保持する関数値にする。
                            let standalone = idx + 1 == expr.items.len()
                                && pipe_pending.is_none()
                                && (stack.len() == base_depth
                                    || (stack.len() == base_depth + 1
                                        && stack.last().is_some_and(is_assignment)));
                            let takes_arguments = |ctx: &crate::types::TypeCtx, binding: &Binding| {
                                matches!(
                                    ctx.get_ref(ctx.resolve_id(binding.ty)),
                                    TypeKind::Function { params, .. } if !params.is_empty()
                                )
                            };
                            if let Some(binding) = selected_binding {
                                if !binding.defined {
                                    self.generated_functions.record_forward_read(binding.span, id.span, binding.ty);
                                }
                                let auto_call = !*forced_value
                                    && !(standalone && takes_arguments(self.ctx, &binding))
                                    && !self.expects_function_value(core::iter::once(binding.ty), &function_targets);
                                let explicit_args = match &binding.kind {
                                    BindingKind::Func { .. } => {
                                        self.explicit_type_arguments(&id.name, type_args, id.span)
                                    }
                                    _ => {
                                        if !type_args.is_empty() {
                                            self.diagnostics.push(type_error(
                                                TypeDiagnosticCode::VariableTypeArgsNotAllowed,
                                                "type arguments are not allowed for variables",
                                                id.span,
                                            ));
                                        }
                                        Vec::new()
                                    }
                                };
                                stack.push(self.selected_symbol_entry(
                                    &binding, id, explicit_args, *forced_value, auto_call, selected_from_qualified,
                                ));
                                last_expr = Some(stack.last().unwrap().expr.clone());
                            } else {
                                let mut lookup_name = id.name.clone();
                                let mut bindings =
                                    if let Some((member, qualified)) = &qualified_bindings {
                                        lookup_name = member.clone();
                                        qualified.clone()
                                    } else if let Some(callables) = deferred_callables {
                                        callables
                                    } else {
                                        self.lookup_all_unqualified_any_defined(id)
                                            .into_iter()
                                            .cloned()
                                            .collect()
                                    };
                                if !type_args.is_empty() {
                                    let matches_count = |binding: &Binding| {
                                        let ty = self.ctx.resolve_id(binding.ty);
                                        matches!(self.ctx.get_ref(ty), TypeKind::Function { type_params, .. }
                                            if type_params.len() == type_args.len())
                                    };
                                    // 該当する定義がなければ宣言を残し、呼び出しと関数値の
                                    // どちらでも型引数の個数と定義位置を診断できるようにする。
                                    if bindings.iter().any(matches_count) {
                                        bindings.retain(matches_count);
                                    }
                                }
                                if !bindings.is_empty()
                                    && bindings.iter().all(|b| b.kind.is_callable())
                                    && (*forced_value
                                        || (standalone && bindings.iter().all(|b| takes_arguments(self.ctx, b)))
                                        || self.expects_function_value(
                                            bindings.iter().map(|binding| binding.ty), &function_targets,
                                        ))
                                {
                                    let explicit = self.explicit_type_arguments(&id.name, type_args, id.span);
                                    let wait_for_call = next_is_pipe || open_calls.iter().rev()
                                        .any(|&i| stack.get(i).is_some_and(|entry| entry.assign.is_none()));
                                    let entry = self.overloaded_reference(
                                        id, bindings, explicit, *forced_value, expected_value, wait_for_call,
                                    );
                                    last_expr = Some(entry.expr.clone());
                                    stack.push(entry);
                                } else if qualified_bindings.is_some() && bindings.len() == 1 {
                                    let binding = bindings.remove(0);
                                    let mut explicit_args = Vec::new();
                                    if matches!(binding.kind, BindingKind::Func { .. }) {
                                        explicit_args = self.explicit_type_arguments(&id.name, type_args, id.span);
                                    } else if !type_args.is_empty() {
                                        self.diagnostics.push(type_error(
                                            TypeDiagnosticCode::VariableTypeArgsNotAllowed,
                                            "type arguments are not allowed for variables",
                                            id.span,
                                        ));
                                    }
                                    let auto_call = !*forced_value
                                        && !self.expects_function_value(core::iter::once(binding.ty), &function_targets);
                                    stack.push(self.selected_symbol_entry(
                                        &binding, id, explicit_args, *forced_value, auto_call, true,
                                    ));
                                    last_expr = Some(stack.last().unwrap().expr.clone());
                                } else if !bindings.is_empty() {
                                    let call_name = if qualified_bindings.is_some() {
                                        id.name.clone()
                                    } else {
                                        lookup_name.clone()
                                    };
                                    let callable_overload_count = bindings
                                        .iter()
                                        .filter(|b| matches!(b.kind, BindingKind::Func { .. }))
                                        .count();
                                    let overloaded_callable_only = callable_overload_count > 1
                                        && bindings
                                            .iter()
                                            .all(|b| matches!(b.kind, BindingKind::Func { .. }));
                                    if overloaded_callable_only && !*forced_value {
                                        let remaining_items =
                                            expr.items.len().saturating_sub(idx + 1);
                                        let mut arities: Vec<usize> = bindings
                                            .iter()
                                            .filter_map(|b| match b.kind {
                                                BindingKind::Func { arity, .. } => Some(arity),
                                                _ => None,
                                            })
                                            .collect();
                                        arities.sort_unstable();
                                        arities.dedup();
                                        let inferred_arity = if next_is_pipe && arities.contains(&0) {
                                            0
                                        } else {
                                            arities.iter().copied()
                                                .filter(|a| *a <= remaining_items)
                                                .max()
                                                .or_else(|| arities.first().copied())
                                                .unwrap_or(0)
                                        };
                                        let mut params = Vec::new();
                                        for _ in 0..inferred_arity {
                                            params.push(self.ctx.fresh_var(None));
                                        }
                                        let result = self.ctx.fresh_var(None);
                                        let ty = self.ctx.function(
                                            Vec::new(),
                                            params,
                                            result,
                                            Effect::Pure,
                                        );
                                        stack.push(StackEntry {
                                            ty,
                                            expr: HirExpr {
                                                ty,
                                                kind: HirExprKind::Var(call_name.clone()),
                                                span: id.span,
                                            },
                                            type_args: self.explicit_type_arguments(&id.name, type_args, id.span),
                                            assign: None,
                                            origin: EntryOrigin::CallCandidates(
                                                bindings.into_boxed_slice(),
                                            ),
                                            auto_call: true,
                                        });
                                        last_expr = Some(stack.last().unwrap().expr.clone());
                                    } else if let Some(binding) = bindings
                                        .iter()
                                        .cloned()
                                        .find(|b| b.kind.is_var())
                                    {
                                        let auto_call = !*forced_value
                                            && !self.expects_function_value(core::iter::once(binding.ty), &function_targets);
                                        if !type_args.is_empty() {
                                            self.diagnostics.push(type_error(
                                                TypeDiagnosticCode::VariableTypeArgsNotAllowed,
                                                "type arguments are not allowed for variables",
                                                id.span,
                                            ));
                                        }
                                        let ty = binding.ty;
                                        stack.push(StackEntry {
                                            ty,
                                            expr: HirExpr {
                                                ty,
                                                kind: HirExprKind::Var(binding.hir_name().into()),
                                                span: id.span,
                                            },
                                            type_args: Vec::new(),
                                            assign: None,
                                            origin: (*forced_value).into(),
                                            auto_call,
                                        });
                                        if crate::log::is_verbose() {
                                            prefix_check_log!(
                                                "push value {} ty={} auto_call={}",
                                                lookup_name,
                                                self.ctx.type_to_string(ty),
                                                auto_call
                                            );
                                        }
                                        last_expr = Some(stack.last().unwrap().expr.clone());
                                    } else {
                                        let mut has_pure = false;
                                        let mut has_impure = false;
                                        let mut arity = None;
                                        for b in &bindings {
                                            if let BindingKind::Func {
                                                effect: e,
                                                arity: a,
                                                ..
                                            } = b.kind
                                            {
                                                match e {
                                                    Effect::Pure => has_pure = true,
                                                    Effect::Impure => has_impure = true,
                                                }
                                                if arity.is_none() {
                                                    arity = Some(a);
                                                }
                                            }
                                        }
                                        let arity = arity.unwrap_or(0);
                                        let effect = if has_pure || !has_impure {
                                            Effect::Pure
                                        } else {
                                            Effect::Impure
                                        };
                                        let explicit_args = self.explicit_type_arguments(&id.name, type_args, id.span);
                                        let mut params = Vec::new();
                                        for _ in 0..arity {
                                            params.push(self.ctx.fresh_var(None));
                                        }
                                        let result = self.ctx.fresh_var(None);
                                        let ty =
                                            self.ctx.function(Vec::new(), params, result, effect);
                                        stack.push(StackEntry {
                                            ty,
                                            expr: HirExpr {
                                                ty,
                                                kind: HirExprKind::Var(call_name.clone()),
                                                span: id.span,
                                            },
                                            type_args: explicit_args,
                                            assign: None,
                                            origin: EntryOrigin::CallCandidates(
                                                bindings.into_boxed_slice(),
                                            ),
                                            auto_call: true,
                                        });
                                        if crate::log::is_verbose() {
                                            prefix_check_log!(
                                                "push callable {} ty={} auto_call=true",
                                                lookup_name,
                                                self.ctx.type_to_string(ty)
                                            );
                                        }
                                        last_expr = Some(stack.last().unwrap().expr.clone());
                                    }
                                } else if super::name_lookup::unavailable_callable(
                                    self.env, self.import_resolution, id,
                                ) {
                                    // 宣言に原因がある。式の残りの引数の個数は確定できない。
                                    stack.truncate(base_depth + usize::from(leading_let));
                                    stack.push(self.failed_call_result(id.span));
                                    pipe_pending = None;
                                    pending_ascription = None;
                                    outer_ascriptions.clear();
                                    break;
                                } else if let Some((trait_name, method_name)) =
                                    split_qualified_name(&id.name)
                                {
                                    if let Some(trait_info) = self.traits.get(trait_name) {
                                        if !type_args.is_empty() {
                                            self.diagnostics.push(type_error(
                                                TypeDiagnosticCode::TraitMethodTypeArgsUnsupported,
                                                "type arguments are not supported for trait methods yet",
                                                id.span,
                                            ));
                                            return None;
                                        }
                                        if let Some(sig) = trait_info.methods.get(method_name) {
                                            let applied_trait_args = self
                                                .resolve_trait_application_args(
                                                    trait_info,
                                                    *sig,
                                                    &[],
                                                    None,
                                                );
                                            if let Some(conflict) =
                                                applied_trait_args.conflicts.first().copied()
                                            {
                                                self.diagnostics.push(type_error(
                                                    TypeDiagnosticCode::TraitConstraintConflict,
                                                    conflict.diagnostic_message(self.ctx),
                                                    id.span,
                                                ));
                                                return None;
                                            }
                                            let trait_id = TraitId::from_name(trait_name);
                                            let method_self = match self
                                                .resolve_self_type_param_for_trait_ref(
                                                    &trait_id,
                                                    &applied_trait_args.resolved_args,
                                                ) {
                                                TraitSelfTypeInference::NoEvidence => {
                                                    self.ctx.fresh_var(Some(String::from("Self")))
                                                }
                                                TraitSelfTypeInference::Unique(self_ty) => self_ty,
                                                TraitSelfTypeInference::Ambiguous(ambiguity) => {
                                                    self.diagnostics.push(type_error(
                                                        TypeDiagnosticCode::TraitSelfTypeAmbiguous,
                                                        ambiguity.diagnostic_message(self),
                                                        id.span,
                                                    ));
                                                    return None;
                                                }
                                            };
                                            let mut mapping = BTreeMap::new();
                                            mapping.insert(
                                                self.ctx.resolve_id(trait_info.self_ty),
                                                method_self,
                                            );
                                            let inst_ty = self.ctx.substitute(*sig, &mapping);
                                            if *forced_value {
                                                self.diagnostics.push(type_error(
                                                    TypeDiagnosticCode::FunctionValueUnresolvedIdentity,
                                                    "function value requires a resolved named function identity",
                                                    id.span,
                                                ));
                                                return None;
                                            }
                                            stack.push(StackEntry {
                                                ty: inst_ty,
                                                expr: HirExpr {
                                                    ty: inst_ty,
                                                    kind: HirExprKind::Var(id.name.clone()),
                                                    span: id.span,
                                                },
                                                type_args: vec![method_self],
                                                assign: None,
                                                origin: (*forced_value).into(),
                                                auto_call: !*forced_value,
                                            });
                                            last_expr = Some(stack.last().unwrap().expr.clone());
                                        } else {
                                            self.diagnostics.push(type_error(
                                                TypeDiagnosticCode::TraitMethodNotFound,
                                                format!(
                                                    "unknown method '{}' for trait '{}'",
                                                    method_name, trait_name
                                                ),
                                                id.span,
                                            ));
                                            return None;
                                        }
                                    } else {
                                        let message = if self.enums.contains_key(trait_name) {
                                            format!("cannot find variant `{method_name}` in enum `{trait_name}`")
                                        } else {
                                            format!("cannot resolve `{}` in this scope", id.name)
                                        };
                                        self.diagnostics.push(
                                            resolve_error(
                                                ResolveDiagnosticCode::IdentifierUndefined,
                                                message,
                                                id.span,
                                            )
                                            .with_help("check the qualifier and the declaration or import of the member"),
                                        );
                                        // 修飾名の解決に失敗すると引数の個数も決定できない。
                                        // この式の途中結果を破棄し、let の束縛と後続の文を検査する。
                                        stack.truncate(base_depth + usize::from(leading_let));
                                        stack.push(self.failed_call_result(id.span));
                                        pipe_pending = None;
                                        pending_ascription = None;
                                        outer_ascriptions.clear();
                                        break;
                                    }
                                } else {
                                    self.diagnostics.push(resolve_error(
                                        ResolveDiagnosticCode::IdentifierUndefined,
                                        "undefined identifier",
                                        id.span,
                                    ));
                                }
                            }
                        }
                        if *forced_value {
                            if let Some(entry) = stack.get_mut(symbol_depth) {
                                self.validate_explicit_reference(id, entry);
                                last_expr = Some(entry.expr.clone());
                            }
                        }
                    }
                    Symbol::Let {
                        name,
                        mutable,
                        no_shadow,
                    } => {
                        // Use current-scope lookup so `let` always creates a local binding
                        // (shadowing outer bindings) rather than reusing an outer binding.
                        let ty = if name.name == "_" {
                            self.ctx.fresh_var(None)
                        } else if let Some(b) = self.env.lookup_current_value(&name.name)
                            .filter(|b| b.span == name.span)
                        {
                            b.ty
                        } else {
                            check_shadow(
                                &mut self.diagnostics,
                                self.env,
                                self.import_resolution,
                                name,
                                Declaration::Value(if *mutable { "mutable binding" } else { "binding" }),
                                *no_shadow,
                            );
                            let t = self.ctx.fresh_var(None);
                            let _ = self.env.insert_local(Binding {
                                name: name.name.clone(),
                                ty: t,
                                visibility: Visibility::Private,
                                mutable: *mutable,
                                no_shadow: *no_shadow,
                                defined: false,
                                span: name.span,
                                kind: BindingKind::Var(None),
                            });
                            prefix_check_dump!("typecheck: inserted local binding {}", name.name);
                            t
                        };
                        let func_ty =
                            self.ctx
                                .function(Vec::new(), vec![ty], self.ctx.unit(), Effect::Pure);
                        stack.push(StackEntry {
                            ty: func_ty,
                            expr: HirExpr {
                                ty: func_ty,
                                kind: HirExprKind::Var(name.name.clone()),
                                span: name.span,
                            },
                            type_args: Vec::new(),
                            assign: Some(AssignKind::Let),
                            origin: Default::default(),
                            auto_call: false,
                        });
                        // defer applying ascription until the expression is complete
                        last_expr = Some(stack.last().unwrap().expr.clone());
                    }
                    Symbol::Set { name } => {
                        if let Some((binding, scope_index)) =
                            self.env.lookup_value_with_scope(&name.name)
                        {
                            if !binding.mutable {
                                self.diagnostics.push(
                                    type_error(
                                        TypeDiagnosticCode::MutationImmutable,
                                        format!("cannot assign to immutable binding `{}`", name.name),
                                        name.span,
                                    )
                                    .with_secondary_label(
                                        binding.span,
                                        Some(format!("`{}` is declared here", name.name)),
                                    )
                                    .with_help("use `let mut` to declare a variable that can be reassigned"),
                                );
                            }
                            let effect = if scope_index == 0 {
                                Effect::Impure
                            } else {
                                Effect::Pure
                            };
                            let func_ty = self.ctx.function(
                                Vec::new(),
                                vec![binding.ty],
                                self.ctx.unit(),
                                effect,
                            );
                            stack.push(StackEntry {
                                ty: func_ty,
                                expr: HirExpr {
                                    ty: func_ty,
                                    kind: HirExprKind::Var(binding.hir_name().into()),
                                    span: name.span,
                                },
                                type_args: Vec::new(),
                                assign: Some(AssignKind::Set),
                                origin: Default::default(),
                                auto_call: true,
                            });
                            // defer applying ascription until the expression is complete
                            last_expr = Some(stack.last().unwrap().expr.clone());
                        } else {
                            self.diagnostics.push(type_error(
                                TypeDiagnosticCode::VariableUndefined,
                                "undefined variable",
                                name.span,
                            ));
                        }
                    }
                    Symbol::AddrOf { span, mutable } => {
                        if crate::log::is_verbose() {
                            prefix_check_log!("check_prefix: pushing AddrOf to stack");
                        }
                        let func_ty = self.prefix_operator_type(sym)?;
                        stack.push(StackEntry {
                            ty: func_ty,
                            expr: HirExpr {
                                ty: func_ty,
                                kind: HirExprKind::Var("&&addr_of".to_string()),
                                span: *span,
                            },
                            type_args: Vec::new(),
                            assign: Some(AssignKind::AddrOf(*mutable)),
                            origin: Default::default(),
                            auto_call: true,
                        });
                        last_expr = Some(stack.last().unwrap().expr.clone());
                    }
                    Symbol::Deref(span) => {
                        let func_ty = self.prefix_operator_type(sym)?;
                        stack.push(StackEntry {
                            ty: func_ty,
                            expr: HirExpr {
                                ty: func_ty,
                                kind: HirExprKind::Var("&&deref".to_string()),
                                span: *span,
                            },
                            type_args: Vec::new(),
                            assign: Some(AssignKind::Deref),
                            origin: Default::default(),
                            auto_call: true,
                        });
                        last_expr = Some(stack.last().unwrap().expr.clone());
                    }
                    Symbol::If(sp) => {
                        let func_ty = self.prefix_operator_type(sym)?;
                        stack.push(StackEntry {
                            ty: func_ty,
                            expr: HirExpr {
                                ty: func_ty,
                                kind: HirExprKind::Var(
                                    ControlSpecialFunction::If.name().to_string(),
                                ),
                                span: *sp,
                            },
                            type_args: Vec::new(),
                            assign: None,
                            origin: Default::default(),
                            auto_call: true,
                        });
                        // defer applying ascription until the expression is complete
                        last_expr = Some(stack.last().unwrap().expr.clone());
                    }
                    Symbol::While(sp) => {
                        let func_ty = self.prefix_operator_type(sym)?;
                        stack.push(StackEntry {
                            ty: func_ty,
                            expr: HirExpr {
                                ty: func_ty,
                                kind: HirExprKind::Var(
                                    ControlSpecialFunction::While.name().to_string(),
                                ),
                                span: *sp,
                            },
                            type_args: Vec::new(),
                            assign: None,
                            origin: Default::default(),
                            auto_call: true,
                        });
                        // defer applying ascription until the expression is complete
                        last_expr = Some(stack.last().unwrap().expr.clone());
                    }
                },
                PrefixItem::Intrinsic(intrin, sp) => {
                    let intrin_effect = intrinsic_effect(&intrin.name);
                    if matches!(intrin_effect, Effect::Impure)
                        && !self.raw_memory_intrinsic_allowed(&intrin.name, *sp)
                        && !self.permits_impure()
                    {
                        self.diagnostics.push(effect_error(
                            EffectDiagnosticCode::PureCallsImpure,
                            "pure context cannot call impure function",
                            *sp,
                        ));
                        return None;
                    }

                    let type_args = self.explicit_type_arguments(
                        &intrin.name, &intrin.type_args, intrin.name_span,
                    );

                    let mut args = Vec::new();
                    for arg in &intrin.args {
                        let mut arg_stack = Vec::new();
                        if let Some(hexpr) = self.check_prefix(arg, 0, &mut arg_stack, None) {
                            args.push(hexpr);
                        } else {
                            return None;
                        }
                    }

                    let core_intrinsic =
                        CoreIntrinsicKind::from_intrinsic_name(intrin.name.as_str());
                    let field_accessor_intrinsic =
                        FieldAccessorKind::from_intrinsic_name(intrin.name.as_str());
                    let scalar_intrinsic =
                        ScalarIntrinsicKind::from_intrinsic_name(intrin.name.as_str());
                    let collection_slot_lifecycle_intrinsic =
                        CollectionSlotLifecyclePrimitive::from_intrinsic_name(intrin.name.as_str());
                    let collection_slot_borrow_intrinsic =
                        CollectionSlotBorrowPrimitive::from_intrinsic_name(intrin.name.as_str());
                    let ty = if let Some(core_intrinsic) = core_intrinsic {
                        if matches!(core_intrinsic, CoreIntrinsicKind::SizeOf | CoreIntrinsicKind::AlignOf) {
                            self.validate_intrinsic_arity(intrin, 1, 0);
                        }
                        self.core_intrinsic_type_id(core_intrinsic, &type_args, intrin)
                    } else if let Some(field_accessor) = field_accessor_intrinsic {
                        match field_accessor {
                            FieldAccessorKind::Get | FieldAccessorKind::GetRef => {
                                self.ctx.fresh_var(None)
                            }
                            FieldAccessorKind::Put => self.ctx.unit(),
                        }
                    } else if let Some(scalar_intrinsic) = scalar_intrinsic {
                        self.scalar_intrinsic_type_id(scalar_intrinsic.output_type())
                    } else if collection_slot_lifecycle_intrinsic.is_some() {
                        self.ctx.unit()
                    } else if collection_slot_borrow_intrinsic.is_some() {
                        match type_args.as_slice() {
                            [item] => self.ctx.reference(*item, false),
                            _ => self.ctx.unit(),
                        }
                    } else {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::IntrinsicUnknown,
                            "unknown intrinsic",
                            *sp,
                        ));
                        self.ctx.unit()
                    };

                    if let Some(field_accessor) = field_accessor_intrinsic {
                        let expected_arg_count = field_accessor.argument_count();
                        if args.len() != expected_arg_count {
                            self.diagnostics.push(type_error(
                                TypeDiagnosticCode::IntrinsicArgArityMismatch,
                                format!(
                                    "{} expects {} arguments",
                                    field_accessor.intrinsic_name(),
                                    expected_arg_count
                                ),
                                *sp,
                            ));
                        } else if let Some(expr) = self.field_access_expr(
                            field_accessor,
                            &args[0],
                            &args[1],
                            args.get(2),
                            *sp,
                        ) {
                            last_expr = Some(expr.clone());
                            stack.push(StackEntry {
                                ty: expr.ty,
                                expr,
                                type_args: Vec::new(),
                                assign: None,
                                origin: Default::default(),
                                auto_call: true,
                            });
                            continue;
                        }
                    }

                    if let Some(scalar_intrinsic) = scalar_intrinsic {
                        self.validate_scalar_intrinsic_args(scalar_intrinsic, &args, *sp);
                    }

                    if let Some(primitive) = collection_slot_lifecycle_intrinsic {
                        self.validate_collection_slot_lifecycle_intrinsic(
                            primitive,
                            &type_args,
                            &args,
                            intrin,
                        );
                    }

                    if let Some(primitive) = collection_slot_borrow_intrinsic {
                        self.validate_collection_slot_borrow_intrinsic(
                            primitive,
                            &type_args,
                            &args,
                            intrin,
                        );
                    }

                    stack.push(StackEntry {
                        ty,
                        expr: HirExpr {
                            ty,
                            kind: HirExprKind::Intrinsic {
                                name: intrin.name.clone(),
                                type_args,
                                args,
                            },
                            span: *sp,
                        },
                        type_args: Vec::new(),
                        assign: None,
                        origin: Default::default(),
                        auto_call: true,
                    });
                    last_expr = Some(stack.last().unwrap().expr.clone());
                }
                PrefixItem::TypeAnnotation(ty_expr, span) => {
                    let ty = super::type_expr::type_from_annotation(
                        self.ctx,
                        self.labels,
                        ty_expr,
                        &mut |ty, span| annotation_labels.push((ty, span)),
                    );
                    // 先頭と代入先の注釈はパイプ全体を、引数と各段の注釈は
                    // それぞれの前置式を検査する。両者が同じ深さになる場合もある。
                    let ends_before_pipe = pipe_pending.is_some()
                        || (stack.len() > base_depth && stack.last().is_some_and(|e| !is_assignment(e)));
                    // 同じ式に対する外側の制約を、注釈に残る型変数にも伝える。
                    // 不一致の場合は本来の式の検査で各注釈の位置を診断する。
                    if super::hir_finalize::type_contains_unbound_var_outside(self.ctx, ty, &[]) {
                        let expected = if ends_before_pipe {
                            segment_expectation(pending_ascription)
                        } else {
                            pending_ascription
                        };
                        let inherited = self.nested_expression_expectation(
                            stack, base_depth, expected, &expr.items[idx + 1..],
                        );
                        if let Some(expected) = inherited {
                            self.constrain_from_known_argument(ty, expected);
                        }
                    }
                    let anonymous = matches!(ty_expr.as_unspanned(), crate::ast::TypeExpr::Label(None));
                    let annotation = TypeExpectation::explicit_ascription(
                        ty, stack.len(), *span, ends_before_pipe, anonymous,
                    );
                    if let Some(outer) = pending_ascription.replace(annotation) {
                        outer_ascriptions.push(outer);
                    }
                }
                PrefixItem::Match(mexpr, _sp) => {
                    if let Some((hexpr, ty)) = self.check_match_expr(mexpr, nested_expected) {
                        stack.push(StackEntry {
                            ty,
                            expr: hexpr,
                            type_args: Vec::new(),
                            assign: None,
                            origin: Default::default(),
                            auto_call: true,
                        });
                        last_expr = Some(stack.last().unwrap().expr.clone());
                    }
                }
                PrefixItem::Tuple(items, sp) => {
                    let mut elems = Vec::new();
                    let mut elem_tys = Vec::new();
                    for elem in items {
                        let mut elem_stack = Vec::new();
                        if let Some(hexpr) = self.check_prefix(elem, 0, &mut elem_stack, None)
                        {
                            elem_tys.push(hexpr.ty);
                            elems.push(hexpr);
                        } else {
                            return None;
                        }
                    }
                    let ty = self.ctx.tuple(elem_tys);
                    stack.push(StackEntry {
                        ty,
                        expr: HirExpr {
                            ty,
                            kind: HirExprKind::TupleConstruct { items: elems },
                            span: *sp,
                        },
                        type_args: Vec::new(),
                        assign: None,
                        origin: Default::default(),
                        auto_call: true,
                    });
                    last_expr = Some(stack.last().unwrap().expr.clone());
                }
                PrefixItem::Block(b, sp) => {
                    let inferred = match b.items.as_slice() {
                        [crate::ast::Stmt::FnDef(f), crate::ast::Stmt::Expr(_)]
                            if f.is_lambda && nested_expected.is_none_or(|ty| {
                                matches!(self.ctx.get_ref(self.ctx.resolve_id(ty)), TypeKind::Var(_))
                                    && !self.ctx.is_rigid_parameter(self.ctx.resolve_id(ty))
                            }) =>
                        {
                            let expected = pending_ascription.into_iter()
                                .chain(outer_ascriptions.iter().rev().copied())
                                .find(|e| e.base_depth() < stack.len());
                            self.lambda_effect_target(
                                stack, base_depth, segment_expectation(expected),
                                &expr.items[idx + 1..], f.params.len(),
                            )
                        }
                        _ => None,
                    };
                    let (blk, val_ty) = self.check_block_with_lambda(
                        b, 0, true, inferred.or(nested_expected), inferred.is_some(),
                    )?;
                    // 末尾の値を捨てるブロックでは、unit を生じた記号を診断位置とする。
                    let result_span = match (b.items.last(), blk.lines.last()) {
                        (Some(crate::ast::Stmt::ExprSemi(expr, Some(semi))), Some(line))
                            if line.drop_result && expr.span.file_id == line.expr.span.file_id
                                && expr.span.start <= line.expr.span.start && line.expr.span.end <= expr.span.end => *semi,
                        _ => *sp,
                    };
                    // ブロック内で候補を絞り込んだ後も、式全体の型注釈を検査する。
                    if let Some(ty) = val_ty {
                        stack.push(StackEntry {
                            ty,
                            expr: HirExpr {
                                ty,
                                kind: HirExprKind::Block(blk),
                                span: result_span,
                            },
                            type_args: Vec::new(),
                            assign: None,
                            origin: Default::default(),
                            auto_call: false,
                        });
                        // defer applying ascription until the expression is complete
                        last_expr = Some(stack.last().unwrap().expr.clone());
                    } else {
                        last_expr = Some(HirExpr {
                            ty: self.ctx.unit(),
                            kind: HirExprKind::Block(blk),
                            span: result_span,
                        });
                    }
                }
                PrefixItem::Pipe(sp) => {
                    if pipe_pending.is_some() {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::PipeInvalid,
                            "pipe already pending; consecutive |> not allowed",
                            *sp,
                        ));
                        continue;
                    }
                    let default_pipe_base = pipe_base_depth(stack, base_depth);
                    // A block or expression result expectation belongs to the
                    // whole pipe chain. Before the pipe target is known, the
                    // left segment may be underconstrained, so keep the full
                    // segment intact and let pipe injection reduce it with the
                    // target input or final expected type.
                    let pipe_base = if pending_ascription.is_some()
                        && !self.pipe_source_needs_more_args(stack, default_pipe_base)
                        && !pending_ascription.is_some_and(TypeExpectation::ends_before_pipe) {
                        default_pipe_base
                    } else {
                        self.pipe_pending_base(stack.as_slice(), &open_calls, default_pipe_base)
                    };
                    if stack.len() == pipe_base {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::PipeInvalid,
                            "pipe requires a value on the stack",
                            *sp,
                        ));
                        continue;
                    }
                    let pending = stack.drain(pipe_base..).collect::<Vec<_>>();
                    if pipe_inputs.is_none() {
                        let expected = pending_ascription
                            .filter(|expectation| expectation.base_depth() == pipe_base)
                            .map(|expectation| expectation.target());
                        pipe_inputs = Some(self.pipe_input_types(&expr.items[idx..], expected));
                    }
                    last_expr = pending.last().map(|se| se.expr.clone());
                    pipe_pending = Some(pending);
                }
            }

            if !matches!(item, PrefixItem::Pipe(_) | PrefixItem::TypeAnnotation(_, _)) {
                if let Some(pending) = pipe_pending.take() {
                    // The last pushed element should be a callable (function type)
                    if let Some(top) = stack.last() {
                        if top.auto_call
                            && matches!(self.ctx.get(top.ty), TypeKind::Function { .. })
                        {
                            let Some(lowered_val) = self.reduce_pipe_pending_segment_with_target(
                                pending,
                                top,
                                pending_ascription
                                    .filter(|expectation| {
                                        expectation.applies_at_stack_len(stack.len())
                                    })
                                    .map(|expectation| expectation.target()),
                                last_pipe.is_some_and(|pipe| pipe < idx)
                                    || pending_ascription.is_some_and(TypeExpectation::ends_before_pipe),
                                pipe_inputs.as_mut().and_then(Vec::pop).flatten(),
                            ) else {
                                self.diagnostics.push(type_error(
                                    TypeDiagnosticCode::PipeInvalid,
                                    "pipe left-hand side did not reduce to a single value",
                                    expr.span,
                                ));
                                continue;
                            };
                            // pipe では「関数を積んだ直後に引数を注入」するため、
                            // 通常の末尾関数追跡だけでは open_calls に載らない。
                            let func_idx = stack.len() - 1;
                            if !open_calls.iter().any(|&i| i == func_idx) {
                                open_calls.push(func_idx);
                            }
                            stack.push(lowered_val);
                            last_expr = Some(stack.last().unwrap().expr.clone());
                        } else {
                            self.diagnostics.push(type_error(
                                TypeDiagnosticCode::PipeInvalid,
                                "pipe target must be a callable expression",
                                expr.span,
                            ));
                            stack.extend(pending);
                        }
                    } else {
                        self.diagnostics.push(type_error(
                            TypeDiagnosticCode::PipeInvalid,
                            "pipe target missing",
                            expr.span,
                        ));
                        stack.extend(pending);
                    }
                }
            }

            // Maintain open_calls stack
            open_calls.retain(|&i| i < stack.len());
            if let Some(top) = stack.last() {
                let idx = stack.len() - 1;
                let rty = self.ctx.resolve(top.ty);
                if top.auto_call && matches!(self.ctx.get(rty), TypeKind::Function { .. }) {
                    if open_calls.last() != Some(&idx) {
                        open_calls.push(idx);
                    }
                }
            }

            // Try applying pending ascription before call reduction.
            // If the next token is `|>`, defer ascription until pipe injection
            // and subsequent call reduction are completed.
            apply_completed_ascriptions(
                self, stack, &mut pending_ascription, &mut outer_ascriptions, next_is_pipe,
            );

            let has_more_items = idx + 1 < expr.items.len();
            let following = if next_is_pipe { &[][..] } else { &expr.items[idx + 1..] };
            let delay_overloaded_nullary = pipe_pending.is_none()
                && stack.len() == base_depth + 1
                && stack
                    .last()
                    .map(|entry| {
                        if !self.is_unresolved_overloaded_callable_entry(entry) {
                            return false;
                        }
                        let rty = self.ctx.resolve_id(entry.ty);
                        let TypeKind::Function { params, .. } = self.ctx.get(rty) else {
                            return false;
                        };
                        params.is_empty()
                            && (next_is_pipe || has_more_items)
                    })
                    .unwrap_or(false);
            // Non-local expectations describe the final value of the pipe
            // chain, not necessarily the current left segment. Deferring keeps
            // generic constructor selection from failing before the pipe target
            // can provide the correct input type.
            let defer_for_pipe_expected = next_is_pipe
                && !pending_ascription.is_some_and(TypeExpectation::ends_before_pipe)
                && (pending_ascription.is_some()
                    || self.complete_overloaded_pipe_source(
                        stack,
                        pipe_base_depth(stack, base_depth),
                    ));
            if !delay_overloaded_nullary && !defer_for_pipe_expected {
                let pipe_guard = if next_is_pipe {
                    stack.iter().rposition(is_assignment).map(|pos| pos + 1)
                } else {
                    None
                };
                // 一つの引数が完成すると外側の呼び出しも続けて完成し得る。
                // 各段で期待型を復帰し、最後の引数の注釈を外側の呼び出しへ渡さない。
                loop {
                    let local = pending_ascription.is_some_and(TypeExpectation::ends_before_pipe);
                    let min_pos = pending_ascription
                        .map_or(0, |e| e.base_depth())
                        .max(pipe_guard.unwrap_or(0));
                    let alternatives = if before_pipe && pipe_pending.is_none() && !local {
                        pipe_inputs.as_ref().and_then(|stages| stages.last())
                            .and_then(Option::as_ref)
                            .map_or(&[][..], |stage| stage.alternatives.as_slice())
                    } else {
                        &[]
                    };
                    self.reduce_calls_from(
                        stack,
                        &mut open_calls,
                        min_pos,
                        // パイプ直前も、この段の期待型は右辺の第 1 引数から決まる。
                        segment_expectation(pending_ascription),
                        following,
                        alternatives,
                    );
                    if (next_is_pipe && !local)
                        || !apply_completed_ascriptions(
                            self, stack, &mut pending_ascription, &mut outer_ascriptions, next_is_pipe,
                        )
                    {
                        break;
                    }
                    if next_is_pipe
                        && (pipe_guard.is_some() || pending_ascription.is_some())
                        && !pending_ascription.is_some_and(TypeExpectation::ends_before_pipe)
                    {
                        break;
                    }
                }
            }
        }

        if pipe_pending.is_some() {
            self.diagnostics.push(type_error(
                TypeDiagnosticCode::PipeInvalid,
                "pipe has no target",
                expr.span,
            ));
        }

        if leading_let {
            let mut open_calls = Vec::new();
            loop {
                self.reduce_calls_guarded(
                    stack,
                    &mut open_calls,
                    pending_ascription.map_or(0, |e| e.base_depth()),
                    pending_ascription,
                );
                if !apply_completed_ascriptions(
                    self, stack, &mut pending_ascription, &mut outer_ascriptions, false,
                ) {
                    break;
                }
            }
        }
        self.check_annotation_labels(&annotation_labels, diagnostics_start);
        // `let` は束縛と初期値をスタックに残してから HIR に変換する。
        // タプルの要素、match の対象、組込み関数の引数にも同じ規則を適用する。
        let expected_depth = base_depth + if leading_let { 2 } else { 1 };
        if let Some(extra) = stack.get(expected_depth) {
            if !self.diagnostics[diagnostics_start..]
                .iter()
                .any(|d| d.severity == crate::diagnostic::Severity::Error)
            {
                if let Some(failed) = self.diagnose_incomplete_argument_call(stack, expected_depth - 1) {
                    stack[expected_depth - 1] = failed;
                } else {
                    let help = if matches!(extra.expr.kind, HirExprKind::Block(_)) {
                        "bind each block result with `let` and pass the names as arguments"
                    } else {
                        "remove this value or start a new statement before it"
                    };
                    self.diagnostics.push(
                        type_error(
                            TypeDiagnosticCode::StackExtraValues,
                            "this expression already has a value",
                            extra.expr.span,
                        )
                        .with_help(help),
                    );
                }
            }
            stack.truncate(expected_depth);
        }

        let result_expr = if leading_let && stack.len() >= base_depth + 2 {
            stack[base_depth + 1].expr.clone()
        } else if stack.len() == base_depth + 1 {
            if leading_let {
                stack.last().unwrap().expr.clone()
            } else {
                let top = stack.last_mut().unwrap();
                let placeholder = HirExpr {
                    ty: top.expr.ty,
                    kind: HirExprKind::Unit,
                    span: top.expr.span,
                };
                core::mem::replace(&mut top.expr, placeholder)
            }
        } else if let Some(ref e) = last_expr {
            e.clone()
        } else {
            HirExpr {
                ty: self.ctx.unit(),
                kind: HirExprKind::Unit,
                span: expr.span,
            }
        };

        // If this prefix began with a `let` symbol but reduction did not
        // produce a `Let` HIR node (e.g. for layout/colon forms), lower it
        // here: update the hoisted binding, mark it defined, and return a
        // `Let` expression so downstream codegen sees a stable binding.
        if let Some(PrefixItem::Symbol(Symbol::Let { name, mutable, .. })) = expr.items.first() {
            if !matches!(result_expr.kind, HirExprKind::Let { .. }) {
                // If RHS remains on stack (auto_call disabled for `let`), use it as
                // the binding value directly.
                let value_expr = if stack.len() >= base_depth + 2 {
                    stack[base_depth + 1].expr.clone()
                } else {
                    match &result_expr.kind {
                        HirExprKind::Var(n) if n == &name.name => {
                            if let Some(le) = last_expr.clone() {
                                le
                            } else {
                                result_expr.clone()
                            }
                        }
                        HirExprKind::Block(blk) => {
                            // Detect `if:` layout: block with exactly 3 lines and the
                            // original prefix contained an `if` symbol. In that case
                            // synthesize an `If` node from the three lines.
                            if blk.lines.len() == 3
                                && expr
                                    .items
                                    .iter()
                                    .any(|it| matches!(it, PrefixItem::Symbol(Symbol::If(_))))
                            {
                                let cond = blk.lines[0].expr.clone();
                                let then_branch = blk.lines[1].expr.clone();
                                let else_branch = blk.lines[2].expr.clone();
                                HirExpr {
                                    ty: then_branch.ty,
                                    kind: HirExprKind::If {
                                        cond: Box::new(cond),
                                        then_branch: Box::new(then_branch),
                                        else_branch: Box::new(else_branch),
                                    },
                                    span: result_expr.span,
                                }
                            } else {
                                result_expr.clone()
                            }
                        }
                        _ => result_expr.clone(),
                    }
                };

                if let Some(b) = self.env.lookup_mut(&name.name) {
                    b.defined = true;
                    b.ty = value_expr.ty;
                }
                let let_expr = HirExpr {
                    ty: self.ctx.unit(),
                    kind: HirExprKind::Let {
                        name: self.env.local_name(&name.name, name.span),
                        mutable: *mutable,
                        value: Box::new(value_expr),
                    },
                    span: expr.span,
                };
                while stack.len() > base_depth {
                    let _ = stack.pop();
                }
                stack.push(StackEntry {
                    ty: self.ctx.unit(),
                    expr: let_expr.clone(),
                    type_args: Vec::new(),
                    assign: None,
                    origin: Default::default(),
                    auto_call: true,
                });
                return Some(let_expr);
            }
        }

        Some(result_expr)
    }
}
