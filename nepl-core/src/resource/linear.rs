//! Verify that every owned linear value leaves its scope exactly once.
//! Initialized-move checking already rules out a second use. This pass accounts
//! for values still live before implicit drop elaboration, including temporaries.
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::diagnostic::type_display::type_name;
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::{
    DiagnosticCode, ResourceDiagnosticCode, ResourceMoveDiagnosticCode as Code,
};
use crate::linear::LinearShape;
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::model::{
    Place, PlaceProjection, PlaceRoot, ResourceExprKind, ResourceMatchArm, ResourceMatchPattern,
    ResourceModule, ResourceOp, ResourceTerminator,
};
use super::variant_name::variant_names_match;

/// A field is identified by its position in the product. Offsets alone cannot
/// distinguish adjacent zero-sized fields. Dereferences never inherit ownership.
#[derive(Clone, PartialOrd, Ord, PartialEq, Eq)]
struct Path {
    root: PlaceRoot,
    fields: Vec<usize>,
}

impl Path {
    fn of(place: &Place) -> Option<Self> {
        let mut fields = Vec::new();
        for projection in &place.projections {
            match projection {
                PlaceProjection::Field { index, .. }
                | PlaceProjection::TupleField { index, .. } => {
                    fields.push(*index);
                }
                _ => return None,
            }
        }
        Some(Self {
            root: place.root.clone(),
            fields,
        })
    }

    fn contains(&self, other: &Self) -> bool {
        self.root == other.root && other.fields.starts_with(&self.fields)
    }
}

#[derive(Clone)]
struct Origin {
    ty: TypeId,
    name: Option<String>,
    span: Span,
}

type Pending = BTreeMap<Path, Origin>;

fn insert_fields(pending: &mut Pending, path: &mut Path, shape: &LinearShape, origin: &Origin) {
    match shape {
        LinearShape::Fields(fields) => {
            for (index, field) in fields {
                path.fields.push(*index);
                insert_fields(pending, path, field, origin);
                path.fields.pop();
            }
        }
        LinearShape::Enum { .. } | LinearShape::Boxed => {
            pending.insert(path.clone(), origin.clone());
        }
    }
}

fn take(pending: &mut Pending, place: &Place) {
    if pending.is_empty() {
        return;
    }
    if let Some(path) = Path::of(place) {
        pending.retain(|key, _| !path.contains(key));
    }
}

fn error(code: Code, span: Span, message: String) -> Diagnostic {
    Diagnostic::error_with_code(
        DiagnosticCode::Resource(ResourceDiagnosticCode::Move(code)),
        message,
        span,
    )
}

struct Checker<'a> {
    types: &'a TypeCtx,
    shapes: BTreeMap<TypeId, Option<LinearShape>>,
    errors: Vec<Diagnostic>,
}

/// Check obligations visible in definitions even when no call is reachable from
/// the entry point. Generic parameters can introduce more obligations later.
pub(crate) fn check_linear_definitions(
    module: &mut crate::hir::HirModule,
    types: &TypeCtx,
) -> Vec<Diagnostic> {
    let mut checker = Checker::new(types);
    for external in &module.externs {
        if external
            .params
            .iter()
            .chain([&external.result])
            .any(|&ty| checker.shape(ty).is_some())
        {
            checker.opaque(external.span);
        }
    }

    let functions = module.functions.iter_mut().chain(
        module
            .impls
            .iter_mut()
            .flat_map(|imp| imp.methods.iter_mut().map(|method| &mut method.func)),
    );
    let selected = functions
        .map(|function| {
            let mut needed = checker.shape(function.result).is_some()
                || function
                    .params
                    .iter()
                    .any(|param| checker.shape(param.ty).is_some());
            if !needed {
                crate::typecheck::visit_function_exprs(function, |expr| {
                    needed = needed || checker.shape(expr.ty).is_some();
                });
            }
            needed
        })
        .collect::<Vec<_>>();
    if selected.iter().any(|needed| *needed) {
        let definitions = super::HirDefinitionIndex::new(module, types);
        let env = super::lower::LoweringEnvironment::new(&definitions);
        let functions = module.functions.iter().chain(
            module
                .impls
                .iter()
                .flat_map(|imp| imp.methods.iter().map(|method| &method.func)),
        );
        for (function, needed) in functions.zip(selected) {
            if needed {
                checker.function(&super::lower::lower_hir_function_skeleton(function, &env));
            }
        }
    }
    checker.errors
}

pub(crate) fn check_linear_uses(module: &ResourceModule, types: &TypeCtx) -> Vec<Diagnostic> {
    let mut checker = Checker::new(types);
    for function in &module.functions {
        checker.function(function);
    }
    checker.errors
}

impl<'a> Checker<'a> {
    fn new(types: &'a TypeCtx) -> Self {
        Self {
            types,
            shapes: BTreeMap::new(),
            errors: Vec::new(),
        }
    }

    fn function(&mut self, function: &super::model::ResourceFunction) {
        for block in &function.blocks {
            let mut pending = Pending::new();
            for param in &function.params {
                self.begin(&mut pending, &param.place, Some(&param.name), function.span);
            }
            if !self.ops(&mut pending, &block.ops) {
                continue;
            }
            match &block.terminator {
                ResourceTerminator::Return { value, span } => {
                    if let Some(value) = value {
                        take(&mut pending, value);
                    }
                    for (key, origin) in pending {
                        self.report(&key, &origin, *span, Code::LinearUnconsumed);
                    }
                }
                ResourceTerminator::RawBody { span, .. } => {
                    if !pending.is_empty() || self.shape(function.result).is_some() {
                        self.opaque(*span);
                    }
                }
                ResourceTerminator::Unreachable { .. } => {}
            }
        }
    }

    fn shape(&mut self, ty: TypeId) -> Option<&LinearShape> {
        let ty = self.types.resolve_named_type_id(ty);
        self.shapes
            .entry(ty)
            .or_insert_with(|| LinearShape::of(self.types, ty))
            .as_ref()
    }

    fn begin(&mut self, pending: &mut Pending, place: &Place, name: Option<&str>, span: Span) {
        let Some(shape) = self.shape(place.ty) else {
            return;
        };
        if let Some(mut path) = Path::of(place) {
            let origin = Origin {
                ty: place.ty,
                name: name.map(String::from),
                span,
            };
            insert_fields(pending, &mut path, shape, &origin);
        } else {
            self.opaque(span);
        }
    }

    fn opaque(&mut self, span: Span) {
        self.errors.push(
            error(Code::LinearStorage, span, String::from("cannot establish ownership of a linear value through unchecked storage"))
                .with_help("Keep the value in a typed local and pass it by value. Use a reference for temporary access."),
        );
    }

    fn report(&mut self, key: &Path, origin: &Origin, span: Span, code: Code) {
        let ty = type_name(self.types, origin.ty);
        if let Some(discard) = origin.name.as_deref().and_then(crate::hir::discard_span) {
            self.errors.push(
                error(
                    code,
                    discard,
                    format!("`_` would discard a linear value of type `{}`", ty),
                )
                .with_help(
                    "Bind the value to a name and pass it to a consuming operation, or return it.",
                ),
            );
            return;
        }
        let label = match &origin.name {
            Some(name) => format!("`{}`", name),
            None => String::from("this expression's result"),
        };
        let reason = if code == Code::LinearOverwrite {
            "would be overwritten"
        } else {
            "is still owned on this path"
        };
        let (primary, secondary, note) = if code == Code::LinearOverwrite {
            (span, origin.span, "the previous value was bound here")
        } else {
            (
                origin.span,
                Span::empty(span.file_id, span.end),
                "ownership must be transferred before this scope ends",
            )
        };
        let mut diagnostic = error(
            code,
            primary,
            format!("{} of type `{}` {}", label, ty, reason),
        );
        if secondary != primary && span != origin.span {
            diagnostic = diagnostic.with_secondary_label(secondary, Some(String::from(note)));
        }
        if let Some(&index) = key.fields.first() {
            let base = self.types.resolve_named_type_id(origin.ty);
            let base = match self.types.get_ref(base) {
                TypeKind::Apply { base, .. } => self.types.resolve_named_type_id(*base),
                _ => base,
            };
            let name = match self.types.get_ref(base) {
                TypeKind::Struct { field_names, .. } => field_names.get(index),
                _ => None,
            };
            diagnostic = diagnostic.with_note(match name {
                Some(field) => format!("Field `{}` still contains a linear value.", field),
                None => format!("Field {} still contains a linear value.", index),
            });
        }
        self.errors.push(diagnostic.with_help(
            "Return the value, pass it to a consuming operation, or match its variants and handle each owned payload."
        ));
    }

    fn discard(&mut self, pending: &mut Pending, place: &Place, span: Span, code: Code) {
        if pending.is_empty() {
            return;
        }
        if let Some(path) = Path::of(place) {
            pending.retain(|key, origin| {
                if !path.contains(key) {
                    return true;
                }
                self.report(key, origin, span, code);
                false
            });
        }
    }

    fn match_arms(
        &mut self,
        pending: &mut Pending,
        scrutinee: &Place,
        borrowed: bool,
        arms: &[ResourceMatchArm],
    ) -> bool {
        let mut shape = None;
        if !borrowed {
            take(pending, scrutinee);
            shape = self.shape(scrutinee.ty).cloned();
        }
        let mut exits = None;
        for arm in arms {
            let mut path = pending.clone();
            if let Some(LinearShape::Enum { explicit, payloads }) = &mut shape {
                let discarded = match &arm.pattern {
                    ResourceMatchPattern::Variant(name) => {
                        let owned = payloads.iter().any(|item| variant_names_match(item, name));
                        payloads.retain(|item| !variant_names_match(item, name));
                        owned && arm.bind_local.is_none()
                    }
                    ResourceMatchPattern::Wildcard => *explicit || !payloads.is_empty(),
                    _ => false,
                };
                if discarded {
                    self.errors.push(
                        error(Code::LinearPattern, arm.span, format!(
                            "this pattern discards a linear value in `{}`", type_name(self.types, scrutinee.ty)))
                            .with_help("Name the variant and bind its owned payload. Match a reference when you only need to inspect the value."),
                    );
                }
            }
            if let Some(local) = &arm.bind_local {
                self.begin(&mut path, local, arm.bind_source_name.as_deref(), arm.span);
            }
            if self.ops(&mut path, &arm.ops) {
                take(&mut path, &arm.value);
                exits.get_or_insert_with(Pending::new).extend(path);
            }
        }
        if let Some(exits) = exits {
            *pending = exits;
            true
        } else {
            false
        }
    }

    /// A join keeps obligations present on *any* returning path. The move
    /// checker rejects subsequent uses of a value absent on another path.
    fn ops(&mut self, pending: &mut Pending, ops: &[ResourceOp]) -> bool {
        for op in ops {
            match op {
                ResourceOp::DeclareLocal {
                    place,
                    source_name,
                    initializer: Some(value),
                    span,
                    ..
                } => {
                    take(pending, value);
                    self.begin(pending, place, Some(source_name), *span);
                }
                ResourceOp::Read {
                    source,
                    output,
                    span,
                }
                | ResourceOp::Move {
                    source,
                    output,
                    span,
                } => {
                    if self.shape(output.ty).is_some() {
                        if Path::of(source).is_none() {
                            self.opaque(*span);
                        }
                        take(pending, source);
                        self.begin(pending, output, None, *span);
                    }
                }
                ResourceOp::Assign {
                    target,
                    value,
                    span,
                } => {
                    take(pending, value);
                    self.discard(pending, target, *span, Code::LinearOverwrite);
                    self.begin(pending, target, None, *span);
                }
                ResourceOp::EndScope { locals, span, .. } => {
                    for local in locals {
                        self.discard(pending, local, *span, Code::LinearUnconsumed);
                    }
                }
                ResourceOp::Drop { place, span } => {
                    self.discard(pending, place, *span, Code::LinearUnconsumed);
                }
                ResourceOp::Call {
                    output, args, span, ..
                }
                | ResourceOp::IndirectCall {
                    output, args, span, ..
                }
                | ResourceOp::Construct {
                    output,
                    inputs: args,
                    span,
                    ..
                } => {
                    for arg in args {
                        take(pending, arg);
                    }
                    if matches!(self.types.get_ref(output.ty), TypeKind::Never) {
                        return false;
                    }
                    self.begin(pending, output, None, *span);
                }
                ResourceOp::Branch {
                    output,
                    then_ops,
                    then_value,
                    else_ops,
                    else_value,
                    span,
                    ..
                } => {
                    let mut other = pending.clone();
                    let then_returns = self.ops(pending, then_ops);
                    let else_returns = self.ops(&mut other, else_ops);
                    if then_returns {
                        take(pending, then_value);
                    } else {
                        pending.clear();
                    }
                    if else_returns {
                        take(&mut other, else_value);
                        pending.extend(other);
                    }
                    if !then_returns && !else_returns {
                        return false;
                    }
                    self.begin(pending, output, None, *span);
                }
                ResourceOp::Match {
                    output,
                    scrutinee,
                    scrutinee_is_borrow_target,
                    arms,
                    span,
                } => {
                    if !self.match_arms(pending, scrutinee, *scrutinee_is_borrow_target, arms) {
                        return false;
                    }
                    self.begin(pending, output, None, *span);
                }
                ResourceOp::Loop {
                    condition_ops,
                    body_ops,
                    span,
                    ..
                } => {
                    let entry = pending.clone();
                    if !self.ops(pending, condition_ops) {
                        return false;
                    }
                    let mut iteration = pending.clone();
                    if self.ops(&mut iteration, body_ops) {
                        for (key, origin) in iteration {
                            if !entry.contains_key(&key) {
                                self.report(&key, &origin, *span, Code::LinearUnconsumed);
                            }
                        }
                    }
                }
                ResourceOp::RawMemory {
                    output, args, span, ..
                } => {
                    if self.shape(output.ty).is_some()
                        || args.iter().any(|p| self.shape(p.ty).is_some())
                    {
                        self.opaque(*span);
                    }
                }
                ResourceOp::Expr {
                    kind: ResourceExprKind::Intrinsic,
                    output,
                    span,
                    ..
                } => {
                    if matches!(self.types.get_ref(output.ty), TypeKind::Never) {
                        return false;
                    }
                    if self.shape(output.ty).is_some() {
                        self.opaque(*span);
                    }
                }
                _ => {}
            }
        }
        true
    }
}
