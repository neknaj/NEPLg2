//! 関数とその別名に対し、参照元から共通に確定する引数境界だけを求める。
//! 構文木への参照をキャッシュに残さず、有効な宣言列の添字を保持する。

use alloc::vec::Vec;

use crate::ast::{FnAlias, FnDef, Ident, Visibility};
use crate::resolve::ImportResolution;

use super::super::syntax_helpers::split_qualified_name;
use super::Function;

#[derive(Debug)]
pub(super) struct Index {
    order: Vec<usize>,
    pub(super) targets: Vec<Option<usize>>,
}

#[derive(Clone, Copy)]
pub(super) struct Declarations<'a, 'r> {
    pub(super) imports: &'r ImportResolution,
    pub(super) functions: &'r [&'a FnDef],
    pub(super) aliases: &'r [&'a FnAlias],
}

impl<'a> Declarations<'a, '_> {
    fn binding(self, index: usize) -> (&'a Ident, Visibility) {
        if let Some(&f) = self.functions.get(index) {
            (&f.name, f.vis)
        } else {
            let alias = self.aliases[index - self.functions.len()];
            (&alias.name, alias.vis)
        }
    }

    /// 関数の宣言を先に登録し、別名からの参照は登録済みの定義と別名に限定する。
    pub(super) fn build(self) -> Index {
        let mut order: Vec<_> = (0..self.functions.len() + self.aliases.len()).collect();
        order.sort_unstable_by_key(|&index| self.binding(index).0.name.as_str());
        let mut index = Index { order, targets: Vec::new() };
        let _ = super::super::function_alias::visit(self.aliases, self.imports, |i| {
            let target = self.lookup(&index, &self.aliases[i].target).flatten();
            if let Some(slot) = index.targets.get_mut(i) {
                *slot = target;
            } else {
                index.targets.push(target);
            }
            target.is_some()
        });
        index
    }

    pub(super) fn function(self, index: &Index, name: &Ident) -> Option<Option<Function<'a>>> {
        self.lookup(index, name).map(|target| {
            target.and_then(|i| Function::declared(&self.functions[i].signature))
        })
    }

    // 可視な候補の個数が一致しない場合も関数名は既に宣言されており、
    // 同名の変数の前方参照には該当しない。
    fn lookup(self, index: &Index, name: &Ident) -> Option<Option<usize>> {
        let file = name.span.file_id.0;
        let mut found: Option<usize> = None;
        let mut consider = |key: &str, qualified: Option<u32>| -> Option<()> {
            let first = index.order.partition_point(|&i| self.binding(i).0.name.as_str() < key);
            for &i in &index.order[first..] {
                let (binding, visibility) = self.binding(i);
                if binding.name != key {
                    break;
                }
                let origin = binding.span.file_id.0;
                let visible = match qualified {
                    Some(target) => origin == target && visibility == Visibility::Pub,
                    None => super::super::name_lookup::visible_name(
                        self.imports, name, &binding.name, binding.span, visibility,
                    ),
                };
                if !visible {
                    continue;
                }
                let candidate = if i < self.functions.len() {
                    i
                } else {
                    let Some(target) = index.targets.get(i - self.functions.len()) else {
                        continue;
                    };
                    (*target)?
                };
                if let Some(prior) = found {
                    let known = Function::declared(&self.functions[prior].signature)?;
                    let next = Function::declared(&self.functions[candidate].signature)?;
                    if prior != candidate && !known.same_fixed_shape(next) {
                        return None;
                    }
                }
                found = Some(candidate);
            }
            Some(())
        };
        if let Some((alias, member)) = split_qualified_name(&name.name) {
            for (target, original) in self.imports.qualified_lookup_names(file, alias, member)? {
                if consider(&original, Some(target)).is_none() { return Some(None); }
            }
        } else {
            for candidate in self.imports.iter_unqualified_lookup_names(file, &name.name) {
                if consider(candidate, None).is_none() { return Some(None); }
            }
        }
        found.map(Some)
    }
}
