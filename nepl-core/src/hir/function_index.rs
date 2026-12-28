//! 型検査後の Resource IR と Wasm で到達可能な関数を特定する。

use super::{HirFunction, HirModule};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use core::ops::Bound::{Included, Unbounded};

pub(crate) struct FunctionIndex<'a> {
    functions: BTreeMap<&'a str, &'a HirFunction>,
    imports: BTreeSet<&'a str>,
}

pub(crate) enum FunctionRef<'a> {
    Local(&'a HirFunction),
    Import,
    Missing,
    Ambiguous,
}

impl<'a> FunctionIndex<'a> {
    pub(crate) fn new(module: &'a HirModule) -> Self {
        Self {
            functions: module.functions.iter().map(|f| (f.name.as_str(), f)).collect(),
            imports: module.externs.iter().map(|e| e.local_name.as_str()).collect(),
        }
    }

    pub(crate) fn names(&self) -> BTreeSet<String> {
        self.functions.keys().map(|name| String::from(*name)).collect()
    }

    pub(crate) fn get(&self, name: &str) -> Option<&'a HirFunction> {
        self.functions.get(name).copied()
    }

    /// #extern のローカル名は確定済みである。別モジュールの同名関数を到達集合に加えない。
    /// 特殊化前の名前しか得られない場合は、該当する範囲の先頭 2 件で一意性を判定する。
    pub(crate) fn resolve(&self, name: &str) -> FunctionRef<'a> {
        if let Some(function) = self.get(name) {
            return FunctionRef::Local(function);
        }
        if self.imports.contains(name) {
            return FunctionRef::Import;
        }
        let mut prefix = String::from(name);
        prefix.push_str("__");
        let mut candidates = self
            .functions
            .range::<str, _>((Included(prefix.as_str()), Unbounded))
            .take_while(|(symbol, _)| symbol.starts_with(&prefix));
        match (candidates.next(), candidates.next()) {
            (None, _) => FunctionRef::Missing,
            (Some((_, function)), None) => FunctionRef::Local(function),
            _ => FunctionRef::Ambiguous,
        }
    }
}
