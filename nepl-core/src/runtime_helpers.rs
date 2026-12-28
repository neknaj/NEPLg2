#![allow(dead_code)]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::String;

use crate::compiler::CompileTarget;
use crate::hir::{HirExpr, HirExprKind, HirMatchBindMode, HirModule};
use crate::layout::{intrinsic_storage_type, is_aggregate_storage_type};
use crate::types::TypeCtx;

pub(crate) mod frame;

pub const ALLOC_RUNTIME_ABI: &str = "__nepl_rt_alloc";
pub const DEALLOC_RUNTIME_ABI: &str = "__nepl_rt_dealloc";
pub const REALLOC_RUNTIME_ABI: &str = "__nepl_rt_realloc";

pub const ALLOC_CANDIDATES: &[&str] = &[ALLOC_RUNTIME_ABI, "alloc_raw", "alloc"];
pub const DEALLOC_CANDIDATES: &[&str] = &[DEALLOC_RUNTIME_ABI, "dealloc_raw", "dealloc"];
pub const REALLOC_CANDIDATES: &[&str] = &[REALLOC_RUNTIME_ABI, "realloc_raw", "realloc"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeHelperKind {
    Alloc,
    Dealloc,
    Realloc,
}

pub fn helper_candidates(kind: RuntimeHelperKind) -> &'static [&'static str] {
    match kind {
        RuntimeHelperKind::Alloc => ALLOC_CANDIDATES,
        RuntimeHelperKind::Dealloc => DEALLOC_CANDIDATES,
        RuntimeHelperKind::Realloc => REALLOC_CANDIDATES,
    }
}

pub fn runtime_abi_name(kind: RuntimeHelperKind) -> &'static str {
    match kind {
        RuntimeHelperKind::Alloc => ALLOC_RUNTIME_ABI,
        RuntimeHelperKind::Dealloc => DEALLOC_RUNTIME_ABI,
        RuntimeHelperKind::Realloc => REALLOC_RUNTIME_ABI,
    }
}

pub fn helper_base_name(name: &str) -> &str {
    let tail = crate::qualified_name::member_tail(name);
    let suffix_pos = [ALLOC_RUNTIME_ABI, DEALLOC_RUNTIME_ABI, REALLOC_RUNTIME_ABI]
        .iter()
        .find_map(|abi| {
            let rest = tail.strip_prefix(*abi)?;
            if rest.starts_with("__") {
                Some(abi.len())
            } else {
                None
            }
        })
        .or_else(|| tail.find("__").filter(|pos| *pos > 0));
    if let Some(pos) = suffix_pos {
        &tail[..pos]
    } else {
        tail
    }
}

/// アドレスと集成型の表現がともに i32 になる前に、確保関数の型を検査する。
pub(crate) fn allocator_symbol<'a>(types: &TypeCtx, module: &'a HirModule) -> Option<&'a str> {
    let functions = module.functions.iter().filter_map(|f| {
        let [param] = f.params.as_slice() else {
            return None;
        };
        Some((f.name.as_str(), param.ty, f.result))
    });
    let externs = module.externs.iter().filter_map(|f| {
        let [param] = f.params.as_slice() else {
            return None;
        };
        Some((f.local_name.as_str(), *param, f.result))
    });
    functions
        .chain(externs)
        .filter_map(|(name, param, result)| {
            let base = helper_base_name(name);
            let priority = ALLOC_CANDIDATES.iter().position(|candidate| *candidate == base)?;
            if types.resolve_id(param) != types.i32() || types.resolve_id(result) != types.i32() {
                return None;
            }
            Some((priority, name != base, name))
        })
        .min()
        .map(|(_, _, name)| name)
}

/// 標準アロケータと対になる、定義位置で検証された解放関数を選ぶ。
/// 外部関数や同名の利用者定義を暗黙に呼び出さない。
pub(crate) fn frame_deallocator<'a>(
    types: &TypeCtx,
    module: &'a HirModule,
    allocator: &str,
) -> Option<&'a str> {
    use crate::effects::RawMemoryOp;
    let alloc = module.functions.iter().find(|f| f.name == allocator)?;
    if alloc.raw_memory_op != Some(RawMemoryOp::Alloc) {
        return None;
    }
    module.functions.iter().filter_map(|f| {
        if f.raw_memory_op != Some(RawMemoryOp::Dealloc)
            || f.params.len() != 2
            || !f.params.iter().all(|p| types.resolve_id(p.ty) == types.i32())
            || types.resolve_id(f.result) != types.unit()
        {
            return None;
        }
        let name = f.name.as_str();
        let base = helper_base_name(name);
        let rank = DEALLOC_CANDIDATES.iter().position(|candidate| *candidate == base)?;
        Some((rank, name != base, name))
    }).min().map(|(_, _, name)| name)
}

/// Copy の集成型は読み出し時にアドレスを共有するため、可変借用の開始時に格納領域を分離する。
pub(crate) fn mutable_copy_local<'a>(types: &TypeCtx, expr: &'a HirExpr) -> Option<&'a str> {
    let HirExprKind::AddrOf(inner) = &expr.kind else {
        return None;
    };
    let HirExprKind::Var(name) = &inner.kind else {
        return None;
    };
    (matches!(types.get_ref(types.resolve_id(expr.ty)), crate::types::TypeKind::Reference(_, true))
        && is_aggregate_storage_type(types, inner.ty)
        && types.is_copy(inner.ty))
        .then_some(name)
}

/// コード生成時に挿入する確保と解放の呼び出しを、最初の到達可能な確保式で記録する。
pub(crate) struct ImplicitAllocation<'a> {
    types: &'a TypeCtx,
    target: CompileTarget,
    symbol: Option<&'a str>,
    deallocator: Option<&'a str>,
}

impl<'a> ImplicitAllocation<'a> {
    pub(crate) fn new(types: &'a TypeCtx, module: &'a HirModule, target: CompileTarget) -> Self {
        let symbol = allocator_symbol(types, module);
        let deallocator = symbol.and_then(|alloc| frame_deallocator(types, module, alloc));
        Self {
            types,
            target,
            symbol,
            deallocator,
        }
    }

    pub(crate) fn take_for(&mut self, expr: &HirExpr) -> impl Iterator<Item = &'a str> {
        let alloc = self.take_allocator(expr);
        alloc.into_iter().chain(alloc.and(self.deallocator))
    }

    fn take_allocator(&mut self, expr: &HirExpr) -> Option<&'a str> {
        self.symbol?;
        let aggregate = |ty| is_aggregate_storage_type(self.types, ty);
        let requires_alloc = match &expr.kind {
            HirExprKind::StructConstruct { .. }
            | HirExprKind::EnumConstruct { .. }
            | HirExprKind::TupleConstruct { .. } => true,
            // Wasm は文字列リテラルをデータセグメントに配置する。
            HirExprKind::LiteralStr(_) => self.target.is_llvm(),
            HirExprKind::AddrOf(inner) => {
                mutable_copy_local(self.types, expr).is_some()
                    || (!matches!(inner.kind, HirExprKind::Deref(_))
                        && !aggregate(inner.ty)
                        && self.types.resolve_id(inner.ty) != self.types.unit())
            }
            HirExprKind::Deref(_) => aggregate(expr.ty),
            HirExprKind::Match { arms, .. } => arms.iter().any(|arm| {
                arm.bind_local.is_some()
                    && !matches!(arm.bind_mode, Some(HirMatchBindMode::Borrowed { .. }))
                    && arm.bind_ty.is_some_and(aggregate)
            }),
            HirExprKind::Intrinsic { name, type_args, .. } => match name.as_str() {
                "callsite_span" => !self.target.is_llvm(),
                "get_field" => aggregate(expr.ty),
                "load" => type_args.first().is_some_and(|ty| {
                    aggregate(intrinsic_storage_type(self.types, *ty, expr.ty))
                }),
                _ => false,
            },
            _ => false,
        };
        if requires_alloc {
            self.symbol.take()
        } else {
            None
        }
    }
}

pub fn find_runtime_helper_key<'a, T>(
    map: &'a BTreeMap<String, T>,
    kind: RuntimeHelperKind,
) -> Option<&'a str> {
    for base in helper_candidates(kind) {
        if let Some((name, _)) = map.get_key_value(*base) {
            return Some(name.as_str());
        }
        for (name, _) in map {
            if helper_base_name(name.as_str()) == *base {
                return Some(name.as_str());
            }
        }
    }
    None
}

pub fn find_runtime_helper_index(
    name_map: &BTreeMap<String, u32>,
    kind: RuntimeHelperKind,
    current_func: Option<&str>,
) -> Option<u32> {
    let skip_idx = current_func.and_then(|n| name_map.get(n)).copied();
    for base in helper_candidates(kind) {
        if let Some(idx) = name_map.get(*base) {
            if Some(*idx) != skip_idx {
                return Some(*idx);
            }
        }
        for (name, idx) in name_map {
            if Some(*idx) == skip_idx {
                continue;
            }
            if helper_base_name(name.as_str()) == *base {
                return Some(*idx);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_base_name_handles_namespaced_and_mangled_symbols() {
        assert_eq!(helper_base_name("alloc"), "alloc");
        assert_eq!(helper_base_name("alloc__i32"), "alloc");
        assert_eq!(helper_base_name("::core/mem::alloc"), "alloc");
        assert_eq!(helper_base_name("::core/mem::alloc__i32"), "alloc");
        assert_eq!(helper_base_name("__nepl_rt_alloc"), "__nepl_rt_alloc");
        assert_eq!(
            helper_base_name("::core/mem::__nepl_rt_alloc__i32"),
            "__nepl_rt_alloc"
        );
        assert_eq!(
            helper_base_name("::core/mem::__nepl_rt_alloc__i32__i32__pure"),
            "__nepl_rt_alloc"
        );
    }

    #[test]
    fn find_runtime_helper_key_prefers_compiler_runtime_abi() {
        let mut map = BTreeMap::new();
        map.insert(String::from("alloc_raw"), 1u32);
        map.insert(String::from("alloc"), 2u32);
        map.insert(String::from("__nepl_rt_alloc"), 3u32);
        let found = find_runtime_helper_key(&map, RuntimeHelperKind::Alloc);
        assert_eq!(found, Some("__nepl_rt_alloc"));

        let mut namespaced = BTreeMap::new();
        namespaced.insert(String::from("::core/mem::alloc_raw"), 1u32);
        namespaced.insert(String::from("::core/mem::__nepl_rt_alloc"), 2u32);
        let found_namespaced = find_runtime_helper_key(&namespaced, RuntimeHelperKind::Alloc);
        assert_eq!(found_namespaced, Some("::core/mem::__nepl_rt_alloc"));

        let mut raw_only = BTreeMap::new();
        raw_only.insert(String::from("::core/mem::alloc_raw__i32"), 10u32);
        let found_raw = find_runtime_helper_key(&raw_only, RuntimeHelperKind::Alloc);
        assert_eq!(found_raw, Some("::core/mem::alloc_raw__i32"));
    }

    #[test]
    fn find_runtime_helper_index_skips_current_function_index() {
        let mut map = BTreeMap::new();
        map.insert(String::from("alloc"), 4u32);
        map.insert(String::from("::core/mem::alloc_raw__i32"), 5u32);
        map.insert(String::from("__nepl_rt_alloc"), 6u32);
        map.insert(String::from("current"), 4u32);
        let idx = find_runtime_helper_index(&map, RuntimeHelperKind::Alloc, Some("current"));
        assert_eq!(idx, Some(6u32));
    }

    #[test]
    fn find_runtime_helper_index_falls_back_when_current_is_abi_helper() {
        let mut map = BTreeMap::new();
        map.insert(String::from("__nepl_rt_alloc"), 4u32);
        map.insert(String::from("::core/mem::alloc_raw__i32"), 5u32);
        let idx =
            find_runtime_helper_index(&map, RuntimeHelperKind::Alloc, Some("__nepl_rt_alloc"));
        assert_eq!(idx, Some(5u32));
    }

    #[test]
    fn runtime_abi_name_is_stable_for_each_helper_kind() {
        assert_eq!(
            runtime_abi_name(RuntimeHelperKind::Alloc),
            "__nepl_rt_alloc"
        );
        assert_eq!(
            runtime_abi_name(RuntimeHelperKind::Dealloc),
            "__nepl_rt_dealloc"
        );
        assert_eq!(
            runtime_abi_name(RuntimeHelperKind::Realloc),
            "__nepl_rt_realloc"
        );
    }
}
