//! 型検査で選択した定義の本体と、そこから確定した演算を参照する。

use alloc::collections::BTreeMap;
use alloc::string::String;

use super::{FuncRef, HirBlock, HirBody, HirExpr, HirExprKind, HirExtern, HirFunction, HirModule};
use crate::resolve::DefId;

/// 完全なシンボルが重複する定義と外部関数は、通常関数の本体を要する判定から除く。
pub(crate) struct SelectedDefinitions<'a, T = ()>(BTreeMap<&'a str, (&'a HirFunction, T)>);

impl<'a> SelectedDefinitions<'a> {
    pub(crate) fn new(module: &'a HirModule) -> Self {
        Self::candidates(&module.functions, &module.externs, |_| Some(()))
    }

    pub(crate) fn function(&self, callee: &FuncRef) -> Option<&'a HirFunction> {
        self.lookup(callee).map(|(function, ())| function)
    }
}

impl<'a, T: Copy> SelectedDefinitions<'a, T> {
    pub(crate) fn candidates(
        functions: &'a [HirFunction],
        externs: &[HirExtern],
        mut classify: impl FnMut(&'a HirFunction) -> Option<T>,
    ) -> Self {
        let mut entries = BTreeMap::new();
        for function in functions {
            if let Some(fact) = classify(function) {
                entries.insert(function.name.as_str(), (function, fact));
            }
        }
        if !entries.is_empty() {
            // 分類に該当しない同名定義も衝突の判定に含める。
            for function in functions {
                let name = function.name.as_str();
                if entries.get(name).is_some_and(|(found, _)| !core::ptr::eq(*found, function)) {
                    entries.remove(name);
                }
            }
            for external in externs {
                entries.remove(external.local_name.as_str());
            }
        }
        Self(entries)
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = &'a HirFunction> + '_ {
        self.0.values().map(|(function, _)| *function)
    }

    /// 一意性を確認済みの集合から、必要な定義の情報だけを保持する。
    pub(crate) fn classify<U: Copy>(
        &self,
        mut classify: impl FnMut(&'a HirFunction) -> Option<U>,
    ) -> SelectedDefinitions<'a, U> {
        let mut entries = BTreeMap::new();
        for function in self.values() {
            if let Some(fact) = classify(function) {
                entries.insert(function.name.as_str(), (function, fact));
            }
        }
        SelectedDefinitions(entries)
    }

    pub(crate) fn insert(&mut self, function: &'a HirFunction, fact: T) {
        self.0.insert(function.name.as_str(), (function, fact));
    }

    /// 単相化した trait の呼び出しなどでは定義位置が残らない場合がある。
    /// 位置がある場合は、選択された宣言と本体の一致も確認する。
    pub(crate) fn lookup(&self, callee: &FuncRef) -> Option<(&'a HirFunction, T)> {
        let FuncRef::User(symbol, _, selected) = callee else { return None };
        let &(function, fact) = self.0.get(symbol.as_str())?;
        matches_definition(*selected, DefId::from_span(function.span)).then_some((function, fact))
    }

    /// 本体への可変アクセスが必要な処理では、参照を定義位置に置き換える。
    pub(crate) fn into_owned(self) -> SelectedFacts<T> {
        SelectedFacts(self.0.into_iter().map(|(_, (function, fact))| {
            (function.name.clone(), (DefId::from_span(function.span), fact))
        }).collect())
    }
}

pub(crate) struct SelectedFacts<T>(BTreeMap<String, (Option<DefId>, T)>);

impl<T: Copy> SelectedFacts<T> {
    pub(crate) fn lookup(&self, callee: &FuncRef) -> Option<T> {
        let FuncRef::User(symbol, _, selected) = callee else { return None };
        let &(id, fact) = self.0.get(symbol)?;
        matches_definition(*selected, id).then_some(fact)
    }
}

fn matches_definition(selected: Option<DefId>, definition: Option<DefId>) -> bool {
    selected.is_none() || selected == definition
}

pub(crate) fn single_return(function: &HirFunction) -> Option<&HirExpr> {
    let HirBody::Block(block) = &function.body else {
        return None;
    };
    ungroup(only_value(block)?)
}

pub(crate) fn ungroup(mut expr: &HirExpr) -> Option<&HirExpr> {
    while let HirExprKind::Block(block) = &expr.kind {
        expr = only_value(block)?;
    }
    Some(expr)
}

/// 先行する式があれば、結果だけでそのブロックの処理を判定できない。
fn only_value(block: &HirBlock) -> Option<&HirExpr> {
    let [line] = block.lines.as_slice() else {
        return None;
    };
    (!line.drop_result).then_some(&line.expr)
}
