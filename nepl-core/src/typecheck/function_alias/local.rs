//! 局所の別名を静的な関数定義の参照と関数値の束縛に分類する。
//! 宣言済みの変数が関数と同名なら、通常の式と同じく変数の値を使用する。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{FnAlias, Ident, PrefixExpr, PrefixItem, Stmt, Symbol, TypeExpr};

/// 型検査の仮束縛で関数型を決められる初期化式を識別する。
/// 値が未確定の変数からは呼び出しの個数や型引数を推測しない。
pub(in crate::typecheck) enum Initial<'a> {
    Annotation(&'a TypeExpr),
    Name { target: &'a Ident, forced: bool },
}

pub(in crate::typecheck) fn initial(items: &[PrefixItem]) -> Option<Initial<'_>> {
    let [PrefixItem::Symbol(Symbol::Let { mutable: false, .. }), rest @ ..] = items else {
        return None;
    };
    match rest {
        [PrefixItem::TypeAnnotation(ty, _), ..]
            if matches!(ty.as_unspanned(), TypeExpr::Function { .. }) =>
        {
            Some(Initial::Annotation(ty))
        }
        [PrefixItem::Symbol(Symbol::Ident(target, args, forced))] if args.is_empty() => {
            Some(Initial::Name { target, forced: *forced })
        }
        _ => None,
    }
}

pub(in crate::typecheck) type Declarations<'a> = BTreeMap<&'a str, &'a PrefixExpr>;

#[derive(Default)]
pub(in crate::typecheck) struct Aliases<'a> {
    pub(in crate::typecheck) declarations: Declarations<'a>,
    pub(in crate::typecheck) functions: Vec<&'a FnAlias>,
    pub(in crate::typecheck) values: Vec<(usize, &'a FnAlias)>,
}

pub(in crate::typecheck) fn classify<'a>(
    items: impl Iterator<Item = &'a Stmt> + Clone,
    visible_value: impl Fn(&Ident) -> bool,
    visible_function: impl Fn(&Ident) -> bool,
) -> Aliases<'a> {
    let mut aliases = Aliases::default();
    let mut functions = BTreeSet::new();
    let mut has_alias = false;
    for item in items.clone() {
        match item {
            Stmt::Expr(expr) | Stmt::ExprSemi(expr, _) => {
                if let Some(PrefixItem::Symbol(Symbol::Let { name, .. })) = expr.items.first() {
                    if name.name != "_" {
                        aliases.declarations.entry(name.name.as_str()).or_insert(expr);
                    }
                }
            }
            Stmt::FnDef(f) => {
                functions.insert(f.name.name.as_str());
            }
            Stmt::FnAlias(alias) => {
                has_alias = true;
                functions.insert(alias.name.name.as_str());
            }
            _ => {}
        }
    }
    if !has_alias {
        return aliases;
    }
    let mut names = BTreeSet::new();
    for (index, item) in items.enumerate() {
        match item {
            Stmt::Expr(expr) | Stmt::ExprSemi(expr, _) => {
                if let Some(PrefixItem::Symbol(Symbol::Let { name, .. })) = expr.items.first() {
                    if name.name != "_" {
                        names.insert(name.name.as_str());
                    }
                }
            }
            Stmt::FnAlias(alias) => {
                let target = alias.target.name.as_str();
                let forward = aliases.declarations.get(target).is_some_and(|expr| {
                    matches!(expr.items.first(), Some(PrefixItem::Symbol(Symbol::Let { mutable: false, .. })))
                }) && !functions.contains(target) && !visible_function(&alias.target);
                if names.contains(target) || visible_value(&alias.target) || forward {
                    aliases.values.push((index, alias));
                    names.insert(alias.name.name.as_str());
                } else {
                    aliases.functions.push(alias);
                }
            }
            _ => {}
        }
    }
    aliases
}

/// 関数値は一度だけ移動する。引数なしの関数をここで自動適用しない。
pub(in crate::typecheck) fn value_binding(alias: &FnAlias) -> Stmt {
    let span = alias.name.span.join(alias.target.span).unwrap_or(alias.name.span);
    Stmt::ExprSemi(
        PrefixExpr {
            items: vec![
                PrefixItem::Symbol(Symbol::Let {
                    name: alias.name.clone(),
                    mutable: false,
                    no_shadow: alias.no_shadow,
                }),
                PrefixItem::Symbol(Symbol::Ident(alias.target.clone(), Vec::new(), true)),
            ],
            trailing_semis: 1,
            trailing_semi_span: None,
            span,
        },
        None,
    )
}
