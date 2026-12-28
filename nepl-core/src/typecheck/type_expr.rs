use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::ast::{TypeExpr, Visibility};
use crate::backend_scalar_type::BackendScalarType;
use crate::diagnostic::Diagnostic;
use crate::diagnostic_codes::ResolveDiagnosticCode;
use crate::resolve::{ImportResolution, ImportedTypeNames, LocalTypeNames};
use crate::span::Span;
use crate::types::{TypeCtx, TypeId, TypeKind};

use super::diagnostics::resolve_error;
use super::driver_span::span_key;

#[derive(Clone)]
struct LabelBinding {
    name: String,
    ty: TypeId,
    parameter: Option<Span>,
}

/// シグネチャの先読みと式の検査で同じ注釈を読むため、診断は参照位置ごとに一度だけ保持する。
#[derive(Default)]
struct ImportedTypes {
    names: ImportedTypeNames,
    local_names: LocalTypeNames,
    declarations: BTreeMap<String, (Span, Visibility)>,
    resolution: Rc<ImportResolution>,
    diagnostics: RefCell<BTreeMap<(u32, u32, u32), Diagnostic>>,
}

/// A label is visible from its declaration (or its first use) to the end of
/// the enclosing scope. A scope inherits the identity of each outer variable.
#[derive(Clone, Default)]
pub(super) struct LabelEnv {
    bindings: Vec<LabelBinding>,
    imported_types: Rc<ImportedTypes>,
    function_boundaries: Option<alloc::sync::Arc<super::function_boundaries::Boundaries>>,
}

impl LabelEnv {
    pub(super) fn with_imports(
        names: ImportedTypeNames,
        local_names: LocalTypeNames,
        declarations: BTreeMap<String, (Span, Visibility)>,
        resolution: Rc<ImportResolution>,
    ) -> Self {
        Self {
            bindings: Vec::new(),
            function_boundaries: None,
            imported_types: Rc::new(ImportedTypes {
                names,
                local_names,
                declarations,
                resolution,
                diagnostics: RefCell::default(),
            }),
        }
    }

    pub(super) fn with_function_boundaries(mut self, plan: &super::function_boundaries::Plan) -> Self {
        self.function_boundaries = plan.resolved.clone();
        self
    }

    pub(super) fn local_type_key<'a>(&'a self, name: &'a String, span: Span) -> &'a String {
        let types = &self.imported_types;
        types.local_names.get(&types.resolution, span.file_id.0, name).unwrap_or(name)
    }

    pub(super) fn import_entry(&self, name: &str, span: Span) -> Option<Option<&String>> {
        let types = &self.imported_types;
        let file = span.file_id.0;
        if let Some(key) = types.local_names.get(&types.resolution, file, name) {
            return Some(Some(key));
        }
        types.names.get(&file)?.get(name).map(Option::as_ref)
    }

    pub(super) fn imported_type(&self, name: &str, span: Span) -> Option<&String> {
        self.import_entry(name, span).flatten()
    }

    /// 型注釈とパターンの型名には、値と同じ import と @merge の可視範囲を適用する。
    /// 前方参照用の未解決名は、宣言が見つかった段階で別途検査する。
    pub(super) fn check_unqualified_type(&self, name: &str, span: Span) -> Result<(), Diagnostic> {
        let Some(&(definition, visibility)) = self.imported_types.declarations.get(name) else {
            return Ok(());
        };
        let imports = &self.imported_types.resolution;
        let file = span.file_id.0;
        let owner = definition.file_id.0;
        if imports.same_module(file, owner)
            || (visibility == Visibility::Pub
                && imports.binding_is_visible_unqualified(file, name, owner, name))
        {
            return Ok(());
        }
        let mut error = if visibility == Visibility::Pub {
            resolve_error(
                ResolveDiagnosticCode::IdentifierUndefined,
                alloc::format!("type `{name}` is not imported into this scope"),
                span,
            )
            .with_help("import the type by name or qualify it with the module alias")
        } else {
            resolve_error(
                ResolveDiagnosticCode::IdentifierUndefined,
                alloc::format!("type `{name}` is private to its defining module"),
                span,
            )
            .with_help("use a public type exposed by the module")
        };
        if !definition.is_empty() {
            error = error.with_secondary_label(definition, Some(alloc::format!("`{name}` is declared here")));
        }
        Err(error)
    }

    fn declared_type_name<'a>(&'a self, name: &'a String, span: Span) -> Option<&'a String> {
        let error = match self.import_entry(name, span) {
            Some(Some(original)) => return Some(original),
            Some(None) => resolve_error(
                ResolveDiagnosticCode::ImportAmbiguous,
                alloc::format!("more than one imported type is named `{name}`"),
                span,
            )
            .with_help("use distinct import aliases for the two types"),
            None if name.contains("::") => resolve_error(
                ResolveDiagnosticCode::IdentifierUndefined,
                alloc::format!("cannot find a public type named `{name}`"),
                span,
            )
            .with_help("check the module alias and the public type names exported by that module"),
            None => match self.check_unqualified_type(name, span) {
                Ok(()) => return Some(name),
                Err(error) => error,
            },
        };
        self.imported_types
            .diagnostics
            .borrow_mut()
            .entry(span_key(span))
            .or_insert(error);
        None
    }

    pub(super) fn take_import_diagnostics(&self) -> Vec<Diagnostic> {
        self.imported_types.diagnostics.take().into_values().collect()
    }

    pub(super) fn has_import_diagnostics(&self) -> bool {
        !self.imported_types.diagnostics.borrow().is_empty()
    }

    fn binding(&self, name: &str) -> Option<&LabelBinding> {
        self.bindings.iter().rev().find(|b| b.name == name)
    }

    pub(super) fn get(&self, name: &str) -> Option<&TypeId> {
        self.binding(name).map(|b| &b.ty)
    }

    pub(super) fn insert(&mut self, name: String, ty: TypeId) {
        self.bindings.push(LabelBinding { name, ty, parameter: None });
    }

    pub(super) fn insert_parameter(&mut self, name: String, ty: TypeId, span: Span) {
        self.bindings.push(LabelBinding { name, ty, parameter: Some(span) });
    }

    pub(super) fn parameter_span(&self, ty: TypeId) -> Option<Span> {
        self.bindings.iter().rev().find(|b| b.ty == ty)?.parameter
    }

    /// Hoisted signatures can already be constrained by a forward call.
    /// Join their implicit labels with those in scope at the definition.
    /// An explicit parameter always introduces its own binding.
    pub(super) fn inherit_locals<'a>(
        &mut self,
        parent: &'a Self,
        mark: usize,
        ctx: &mut TypeCtx,
    ) -> Result<(), (&'a str, TypeId, TypeId)> {
        for local in &parent.bindings[mark..] {
            match self.binding(&local.name) {
                None => self.bindings.push(local.clone()),
                Some(b) if b.parameter.is_some() => {}
                Some(b) => {
                    ctx.unify(local.ty, b.ty)
                        .map_err(|_| (local.name.as_str(), local.ty, b.ty))?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn mark(&self) -> usize {
        self.bindings.len()
    }

    pub(super) fn restore(&mut self, mark: usize) {
        self.bindings.truncate(mark);
    }
}

#[derive(Debug, Clone)]
pub(super) struct StringTable {
    map: BTreeMap<String, u32>,
    items: Vec<String>,
}

impl StringTable {
    pub(super) fn new() -> Self {
        Self {
            map: BTreeMap::new(),
            items: Vec::new(),
        }
    }

    pub(super) fn intern(&mut self, s: String) -> u32 {
        if let Some(id) = self.map.get(&s) {
            *id
        } else {
            let id = self.items.len() as u32;
            self.items.push(s.clone());
            self.map.insert(s, id);
            id
        }
    }

    pub(super) fn get(&self, id: u32) -> Option<&String> {
        self.items.get(id as usize)
    }

    pub(super) fn into_vec(self) -> Vec<String> {
        self.items
    }
}

pub(super) fn type_from_expr(ctx: &mut TypeCtx, labels: &mut LabelEnv, t: &TypeExpr) -> TypeId {
    type_from_annotation(ctx, labels, t, &mut |_, _| {})
}

/// 前方参照用の仮の名前は、定義の収集後に実体をたどって判定する。
/// i64 など、名前で表現する組み込みスカラーには名義型の宣言がない。
pub(super) fn undeclared_type_name(ctx: &TypeCtx, ty: TypeId) -> Option<&str> {
    match ctx.get_ref(ctx.resolve_named_type_id(ty)) {
        TypeKind::Named(name) if BackendScalarType::from_name(name).is_none() => Some(name),
        _ => None,
    }
}

pub(super) fn type_from_annotation(
    ctx: &mut TypeCtx,
    labels: &mut LabelEnv,
    t: &TypeExpr,
    label_used: &mut impl FnMut(TypeId, crate::span::Span),
) -> TypeId {
    match t.as_unspanned() {
        TypeExpr::Unit => ctx.unit(),
        TypeExpr::I32 => ctx.i32(),
        TypeExpr::U8 => ctx.u8(),
        TypeExpr::F32 => ctx.f32(),
        TypeExpr::Bool => ctx.bool(),
        TypeExpr::Char => ctx.char(),
        TypeExpr::Str => ctx.str(),
        TypeExpr::Never => ctx.never(),
        TypeExpr::Named(name) => match intrinsic_type_from_name(ctx, name) {
            Some(ty) => ty,
            None => {
                // Only the implicit trait receiver uses an unprefixed label.
                // A declaration of `.Item` must not hide a type named `Item`.
                if name == "Self" {
                    if let Some(id) = labels.get(name) {
                        return *id;
                    }
                }
                let Some(name) = labels.declared_type_name(name, t.span()) else {
                    // 解決に失敗した名前を名義型として登録すると、後続の式で型不一致が連鎖する。
                    return ctx.fresh_var(None);
                };
                if let Some(id) = ctx.lookup_named(name) {
                    id
                } else {
                    ctx.register_named(name.clone(), TypeKind::Named(name.clone()))
                }
            }
        },
        TypeExpr::Apply(base, args) => {
            let b = type_from_annotation(ctx, labels, base, label_used);
            let mut arg_tys = Vec::new();
            for a in args {
                arg_tys.push(type_from_annotation(ctx, labels, a, label_used));
            }
            ctx.apply(b, arg_tys)
        }
        TypeExpr::Label(label) => {
            let id = if let Some(name) = label {
                if let Some(existing) = labels.get(name) {
                    *existing
                } else {
                    let id = ctx.fresh_var(None);
                    labels.insert(name.clone(), id);
                    id
                }
            } else {
                ctx.fresh_var(None)
            };
            label_used(id, t.span());
            id
        }
        TypeExpr::Function {
            params,
            result,
            effect,
        } => {
            let mut p = Vec::new();
            for ty in params {
                p.push(type_from_annotation(ctx, labels, ty, label_used));
            }
            let mut r = type_from_annotation(ctx, labels, result, label_used);
            if let Some(boundaries) = &labels.function_boundaries {
                for i in (1..params.len()).rev() {
                    if boundaries.before(&params[i]) {
                        r = ctx.function(Vec::new(), p.split_off(i), r, *effect);
                    }
                }
            }
            ctx.function(Vec::new(), p, r, *effect)
        }
        TypeExpr::Tuple(items) => {
            let mut elems = Vec::new();
            for ty in items {
                elems.push(type_from_annotation(ctx, labels, ty, label_used));
            }
            ctx.tuple(elems)
        }
        TypeExpr::Boxed(inner) => {
            let i = type_from_annotation(ctx, labels, inner, label_used);
            ctx.box_ty(i)
        }
        TypeExpr::Reference(inner, is_mut) => {
            let i = type_from_annotation(ctx, labels, inner, label_used);
            ctx.reference(i, *is_mut)
        }
        TypeExpr::Spanned(inner, _) => type_from_annotation(ctx, labels, inner, label_used),
    }
}

fn intrinsic_type_from_name(ctx: &mut TypeCtx, name: &str) -> Option<TypeId> {
    match name {
        "unit" => Some(ctx.unit()),
        "i32" => Some(ctx.i32()),
        "u8" => Some(ctx.u8()),
        "f32" => Some(ctx.f32()),
        "bool" => Some(ctx.bool()),
        "char" => Some(ctx.char()),
        "str" => Some(ctx.str()),
        "never" => Some(ctx.never()),
        _ => None,
    }
}
