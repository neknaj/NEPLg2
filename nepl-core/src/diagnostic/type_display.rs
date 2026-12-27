//! Diagnostic type names use source syntax. ABI signatures and symbol keys have a separate format.

use crate::ast::Effect;
use crate::types::{TypeCtx, TypeId, TypeKind};
use alloc::string::String;

pub(crate) fn type_name(ctx: &TypeCtx, ty: TypeId) -> String {
    signature(ctx, ty, 0)
}

/// A closure's leading environment parameters are invisible at the call site.
pub(crate) fn signature(ctx: &TypeCtx, ty: TypeId, captures: usize) -> String {
    let mut out = String::new();
    let mut budget = 96;
    write_type(ctx, ty, captures, &mut out, &mut budget);
    out
}

fn write_type(ctx: &TypeCtx, ty: TypeId, captures: usize, out: &mut String, budget: &mut usize) {
    if *budget == 0 {
        out.push('…');
        return;
    }
    *budget -= 1;
    match ctx.get(ctx.resolve_id(ty)) {
        TypeKind::Unit => out.push_str("unit"),
        TypeKind::I32 => out.push_str("i32"),
        TypeKind::U8 => out.push_str("u8"),
        TypeKind::F32 => out.push_str("f32"),
        TypeKind::Bool => out.push_str("bool"),
        TypeKind::Char => out.push_str("char"),
        TypeKind::Str => out.push_str("str"),
        TypeKind::Never => out.push_str("never"),
        TypeKind::Named(name) | TypeKind::Struct { name, .. } | TypeKind::Enum { name, .. } => {
            if let Some((source_name, _)) = name.rsplit_once("$m") {
                if let Some(identity) = ctx.nominal_stable_identity(ty) {
                    out.push_str(identity.defining_module());
                    out.push_str("::");
                }
                out.push_str(source_name);
            } else {
                out.push_str(&name);
            }
        }
        TypeKind::Var(var) => match var.label {
            Some(label) if !label.is_empty() => {
                if !label.starts_with('.') {
                    out.push('.');
                }
                out.push_str(&label);
            }
            _ => out.push('.'),
        },
        TypeKind::Apply { base, args } => {
            write_type(ctx, base, 0, out, budget);
            for arg in args {
                out.push(' ');
                write_type(ctx, arg, 0, out, budget);
                if *budget == 0 {
                    break;
                }
            }
        }
        TypeKind::Tuple { items } => {
            out.push('(');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_type(ctx, *item, 0, out, budget);
                if *budget == 0 {
                    break;
                }
            }
            out.push(')');
        }
        TypeKind::Reference(inner, mutable) => {
            out.push_str(if mutable { "&mut " } else { "&" });
            write_type(ctx, inner, 0, out, budget);
        }
        TypeKind::Box(inner) => {
            out.push_str("Box ");
            write_type(ctx, inner, 0, out, budget);
        }
        TypeKind::Function {
            params,
            result,
            effect,
            ..
        } => {
            let prefix = if effect == Effect::Impure {
                "impure fn "
            } else {
                "fn "
            };
            if params.len() <= captures {
                out.push_str(prefix);
                out.push_str("void ");
            }
            for param in params.into_iter().skip(captures) {
                out.push_str(prefix);
                write_type(ctx, param, 0, out, budget);
                out.push(' ');
                if *budget == 0 {
                    break;
                }
            }
            write_type(ctx, result, 0, out, budget);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn user_signatures_hide_captures_and_preserve_type_arguments_and_effects() {
        let mut ctx = TypeCtx::new();
        let t = ctx.fresh_var(Some("T".into()));
        let def = ctx.register_named("Vec".into(), TypeKind::Named("Vec".into()));
        let applied = ctx.apply(def, vec![t]);
        let borrowed = ctx.reference(applied, true);
        let function = ctx.function(
            vec![t],
            vec![ctx.bool(), borrowed, t],
            ctx.unit(),
            Effect::Impure,
        );
        assert_eq!(
            signature(&ctx, function, 1),
            "impure fn &mut Vec .T impure fn .T unit"
        );
        let unknown = ctx.fresh_var(None);
        assert_eq!(type_name(&ctx, unknown), ".");
        let function = ctx.function(vec![], vec![], ctx.i32(), Effect::Pure);
        assert_eq!(type_name(&ctx, function), "fn void i32");
    }

    #[test]
    fn deeply_nested_types_are_bounded() {
        let mut ctx = TypeCtx::new();
        let mut ty = ctx.i32();
        for _ in 0..512 {
            ty = ctx.box_ty(ty);
        }
        assert!(type_name(&ctx, ty).ends_with('…'));
    }
}
