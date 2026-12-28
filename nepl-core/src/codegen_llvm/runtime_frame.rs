//! 集成型の一時領域を関数の呼び出しごとに確保する。
//! 線形メモリ内のアドレスと LLVM のスタック上のポインタを混在させない。
//! 再帰呼び出しでは呼び出し元の領域を保持し、復帰前に返値をそこへ複写する。

use super::{emit_copy_linear_bytes_llvm, ll_symbol, LlTy, LlValue, LocalBinding, LowerCtx};
use crate::compiler::PreparedLlvmProgram;
use crate::hir::{HirBody, HirExpr, HirExprKind, HirFunction};
use crate::layout::{is_aggregate_storage_type, storage_size_bytes};
use crate::runtime_helpers::frame::{scalar, scalar_runtime_body, scalar_signature, visit_block};
use crate::runtime_helpers::frame_deallocator;
use crate::types::{TypeCtx, TypeId, TypeKind};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;

#[derive(Default)]
pub(super) struct Plan {
    dealloc: String,
    functions: BTreeSet<String>,
    outputs: BTreeMap<String, i64>,
}

/// 型引数と各フィールドを調べ、集成型に格納した借用も対象に含める。
fn contains_reference(types: &TypeCtx, ty: TypeId) -> bool {
    let mut pending = alloc::vec![ty];
    let mut seen = BTreeSet::new();
    while let Some(ty) = pending.pop() {
        let ty = types.resolve_named_type_id(ty);
        if !seen.insert(ty) {
            continue;
        }
        match types.get_ref(ty) {
            TypeKind::Reference(..) => return true,
            TypeKind::Apply { base, args } => {
                pending.push(*base);
                pending.extend(args);
            }
            TypeKind::Struct { fields, .. } | TypeKind::Tuple { items: fields } => {
                pending.extend(fields);
            }
            TypeKind::Enum { variants, .. } => {
                pending.extend(variants.iter().filter_map(|v| v.payload));
            }
            TypeKind::Box(inner) => pending.push(*inner),
            TypeKind::Var(var) => pending.extend(var.binding),
            _ => {}
        }
    }
    false
}

/// 集成型の値は変数専用の領域に保持できる。参照が反復をまたぐ場合は
/// 参照先の生存期間を保証するため、従来の独立した格納先を使用する。
fn reusable(types: &TypeCtx, f: &HirFunction) -> bool {
    let HirBody::Block(block) = &f.body else { return false };
    let can_keep = |ty| scalar(types, ty)
        || is_aggregate_storage_type(types, ty) && !contains_reference(types, ty);
    if contains_reference(types, f.result)
        || f.params.iter().any(|p| p.mutable && !can_keep(p.ty))
    {
        return false;
    }
    visit_block(block, |expr| match &expr.kind {
        HirExprKind::Let { mutable: true, value, .. } | HirExprKind::Set { value, .. } => {
            can_keep(value.ty)
        }
        HirExprKind::Intrinsic { name, args, .. } if name == "store" => {
            args.last().is_some_and(|arg| !contains_reference(types, arg.ty))
        }
        _ => true,
    })
}

fn scalar_runtime<'a>(
    types: &TypeCtx,
    functions: &BTreeMap<String, &'a HirFunction>,
    alloc: &'a str,
    dealloc: &'a str,
) -> bool {
    let mut pending = alloc::vec![String::from(alloc), String::from(dealloc)];
    let mut seen = BTreeSet::new();
    while let Some(name) = pending.pop() {
        if seen.contains(&name) {
            continue;
        }
        let Some(&f) = functions.get(&name) else { return false };
        seen.insert(name);
        if !scalar_runtime_body(types, f, |callee| {
            pending.push(String::from(callee));
            true
        }) {
            return false;
        }
        if let HirBody::LlvmIr(raw) = &f.body {
            if raw.lines.iter().filter_map(|line| crate::effects::llvm_direct_callee(line))
                .any(|callee| !callee.starts_with("llvm."))
            {
                return false;
            }
        }
    }
    true
}

impl Plan {
    pub(super) fn prepare(
        prepared: &PreparedLlvmProgram,
        functions: &BTreeMap<String, &HirFunction>,
        allocator: Option<&str>,
        raw_symbols: &BTreeSet<String>,
    ) -> Option<Self> {
        let types = &prepared.program.types;
        let module = &prepared.program.hir_module;
        let alloc = allocator?;
        let dealloc = frame_deallocator(types, module, alloc)?;
        let reachable = &prepared.reachable_set;
        if !reachable.contains(alloc) || !reachable.contains(dealloc)
            || !scalar_runtime(types, functions, alloc, dealloc)
        {
            return None;
        }
        // 公開 ABI と手書きの呼び出し規約には返値の格納先を追加しない。
        for entry in prepared.resolved_entries.values() {
            if !scalar_signature(types, functions.get(entry)?) {
                return None;
            }
        }
        if module.externs.iter().any(|f| {
            reachable.contains(&f.local_name) && (!scalar(types, f.result)
                || !f.params.iter().all(|ty| scalar(types, *ty)))
        }) {
            return None;
        }
        let mut external = raw_symbols.clone();
        for name in reachable {
            let Some(f) = functions.get(name) else { continue };
            if let HirBody::LlvmIr(raw) = &f.body {
                if !scalar_signature(types, f) {
                    return None;
                }
                for line in &raw.lines {
                    crate::llvm_ir::collect_global_names(line, &mut external);
                }
            }
        }

        let mut plan = Self { dealloc: ll_symbol(dealloc), ..Self::default() };
        for name in reachable {
            let Some(f) = functions.get(name) else { continue };
            if external.contains(name) || external.contains(&f.origin_name) || !reusable(types, f) {
                continue;
            }
            if is_aggregate_storage_type(types, f.result) {
                let size = i64::try_from(storage_size_bytes(types, f.result)).ok()?;
                plan.outputs.insert(name.clone(), size);
            }
            plan.functions.insert(name.clone());
        }
        Some(plan)
    }

    pub(super) fn enabled(&self, name: &str) -> bool {
        self.functions.contains(name)
    }

    pub(super) fn output(&self, name: &str) -> Option<i64> {
        self.outputs.get(name).copied()
    }
}

impl LowerCtx<'_> {
    pub(super) fn declare_value(
        &mut self,
        types: &TypeCtx,
        name: &str,
        source: TypeId,
        ty: LlTy,
        mutable: bool,
    ) -> LocalBinding {
        let stable_bytes = (mutable && self.frame_size.is_some()
            && is_aggregate_storage_type(types, source))
            .then(|| storage_size_bytes(types, source) as i64);
        let binding = LocalBinding { ptr: self.stack_slot(ty), ty, stable_bytes };
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(String::from(name), binding.clone());
        }
        binding
    }

    fn copy_value(&mut self, dst: &str, src: &str, size: i64) {
        let dst = self.linear_i8_ptr_from_i32(dst);
        let src = self.linear_i8_ptr_from_i32(src);
        emit_copy_linear_bytes_llvm(self, &dst, 0, &src, 0, size);
    }

    fn load_local(&mut self, binding: &LocalBinding) -> String {
        let reg = self.next_tmp();
        let ty = binding.ty.ir();
        self.push_line(&format!("  {reg} = load {ty}, {ty}* {}", binding.ptr));
        reg
    }

    fn store_local(&mut self, binding: &LocalBinding, value: &str) {
        let ty = binding.ty.ir();
        self.push_line(&format!("  store {ty} {value}, {ty}* {}", binding.ptr));
    }

    /// 変数の初期化だけが格納位置を決める。代入はその位置の内容を更新する。
    pub(super) fn initialize_value(&mut self, binding: &LocalBinding, value: &str) {
        if let Some(size) = binding.stable_bytes {
            let dst = self.aggregate_slot(size);
            self.copy_value(&dst, value, size);
            self.store_local(binding, &dst);
        } else {
            self.store_local(binding, value);
        }
    }

    pub(super) fn assign_value(&mut self, binding: &LocalBinding, value: &str) {
        if let Some(size) = binding.stable_bytes {
            let dst = self.load_local(binding);
            self.copy_value(&dst, value, size);
        } else {
            self.store_local(binding, value);
        }
    }

    /// 値の読み出しは後続の代入から独立し、借用は元の変数を参照する。
    pub(super) fn read_value(&mut self, binding: &LocalBinding) -> String {
        let value = self.load_local(binding);
        let Some(size) = binding.stable_bytes else { return value };
        let snapshot = self.aggregate_slot(size);
        self.copy_value(&snapshot, &value, size);
        snapshot
    }

    pub(super) fn stable_address(&mut self, expr: &HirExpr) -> Option<LlValue> {
        let HirExprKind::Var(name) = &expr.kind else { return None };
        let binding = self.lookup_local_fuzzy(name)?.clone();
        binding.stable_bytes?;
        Some(LlValue { ty: binding.ty, repr: self.load_local(&binding) })
    }

    /// 各構築式に専用位置を割り当てる。アロケータの管理領域と同じく
    /// 8 バイト境界にそろえ、サイズ 0 の値にも異なる位置を与える。
    pub(super) fn aggregate_slot(&mut self, size: i64) -> String {
        let Some(offset) = self.frame_size else { return self.emit_alloc_call(size) };
        let Some(end) = size.max(1).checked_add(offset + 7).map(|n| n & !7)
            .filter(|&n| n <= 67_108_864 && size >= 0)
        else {
            return self.emit_alloc_call(size);
        };
        self.frame_size = Some(end);
        if offset == 0 {
            return String::from("%nepl.frame");
        }
        let slot = self.next_tmp();
        self.push_line(&format!("  {slot} = add i32 %nepl.frame, {offset}"));
        slot
    }

    pub(super) fn result_argument(&mut self, name: &str) -> Option<String> {
        let size = self.module.frames.output(name)?;
        Some(format!("i32 {}", self.aggregate_slot(size)))
    }

    pub(super) fn return_value(&mut self, value: String) -> String {
        let Some(size) = self.module.frames.output(self.function_name) else { return value };
        if value == "%nepl.result" {
            return value;
        }
        self.copy_value("%nepl.result", &value, size);
        String::from("%nepl.result")
    }

    pub(super) fn release_frame(&mut self) {
        if let Some(size) = self.frame_size.filter(|&n| n > 0) {
            self.push_line(&format!(
                "  call void {}(i32 %nepl.frame, i32 {size})",
                self.module.frames.dealloc
            ));
        }
    }

    /// 本体の生成後に総量が確定する。確保を必要としない関数は
    /// アロケータを呼ばず、LLVM の局所変数だけを入口に配置する。
    pub(super) fn finish_entry(&mut self, entry_end: usize) {
        let mut entry = core::mem::take(&mut self.entry_slots);
        if let Some(size) = self.frame_size.filter(|&n| n > 0) {
            core::mem::swap(&mut self.out, &mut entry);
            self.emit_alloc_into("%nepl.frame", size);
            core::mem::swap(&mut self.out, &mut entry);
        }
        self.out.insert_str(entry_end, &entry);
    }
}
