extern crate alloc;
#[cfg(not(target_os = "none"))]
extern crate std;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

use crate::ast::Effect;
use crate::backend_scalar_type::BackendScalarType;
use crate::source_map::CompilerMemoryType;

macro_rules! type_log {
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

/// Identifier for a type stored in the arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TypeId(pub usize);

/// 長寿命 cache で名義型定義を区別するための型種別。
///
/// `TypeKind` の arena slot は compile session ごとに変わるため、Resource summary などの
/// cache key には直接入れない。この enum は stable identity に含める公開境界であり、
/// `Struct` と `Enum` を同名でも別の定義として扱う。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NominalStableTypeKind {
    Enum,
    Struct,
}

/// compile session をまたいで名義型定義を対応付ける identity。
///
/// `source_path` は loader / `SourceMap` から得た正規化済み path 文字列、`definition_hash`
/// は field / variant / type parameter の型境界から作る fingerprint である。`TypeId` や
/// `Span` を保存せず、同じ path/name でも定義形状が変わった場合は別 identity にする。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NominalStableTypeIdentity {
    kind: NominalStableTypeKind,
    source_path: String,
    name: String,
    arity: usize,
    definition_hash: u64,
}

impl NominalStableTypeIdentity {
    pub fn new(
        kind: NominalStableTypeKind,
        source_path: String,
        name: String,
        arity: usize,
        definition_hash: u64,
    ) -> Self {
        Self {
            kind,
            source_path,
            name,
            arity,
            definition_hash,
        }
    }

    pub(crate) fn defining_module(&self) -> &str {
        let file = self.source_path.rsplit(['/', '\\']).next().unwrap_or(&self.source_path);
        file.strip_suffix(".nepl").unwrap_or(file)
    }

    pub fn stable_key_component(&self) -> String {
        format!(
            "nominal(kind={},path={},name={},arity={},hash={:016x})",
            self.kind.tag(),
            stable_text_component(&self.source_path),
            stable_text_component(&self.name),
            self.arity,
            self.definition_hash
        )
    }

    pub fn kind(&self) -> NominalStableTypeKind {
        self.kind
    }

    pub fn source_path(&self) -> &str {
        self.source_path.as_str()
    }

    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    pub fn arity(&self) -> usize {
        self.arity
    }

    pub fn definition_hash(&self) -> u64 {
        self.definition_hash
    }
}

impl NominalStableTypeKind {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Enum => "enum",
            Self::Struct => "struct",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeKind {
    Unit,
    I32,
    U8,
    F32,
    Bool,
    Char,
    Str,
    Never,
    Named(String),
    Enum {
        is_linear: bool,
        name: String,
        type_params: Vec<TypeId>, // TypeId(Var)
        variants: Vec<EnumVariantInfo>,
    },
    Struct {
        name: String,
        type_params: Vec<TypeId>, // TypeId(Var)
        fields: Vec<TypeId>,
        field_names: Vec<String>,
    },
    Tuple {
        items: Vec<TypeId>,
    },
    Function {
        type_params: Vec<TypeId>, // new
        params: Vec<TypeId>,
        result: TypeId,
        effect: Effect,
    },
    Var(TypeVar),
    Apply {
        base: TypeId,
        args: Vec<TypeId>,
    },
    Box(TypeId),
    Reference(TypeId, bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NominalApplyKind {
    Enum,
    Struct,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeVarScope {
    Definition,
    CodegenSignature,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeVar {
    pub label: Option<alloc::string::String>,
    pub binding: Option<TypeId>,
    pub copy_cap: bool,
    pub clone_cap: bool,
    pub drop_cap: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumVariantInfo {
    pub name: alloc::string::String,
    pub payload: Option<TypeId>,
}

/// Arena-based type context with simple unification.
#[derive(Debug)]
pub struct TypeCtx {
    arena: Vec<TypeKind>,
    /// Parameters chosen by the caller cannot be specialized while checking
    /// their definition. An instantiation always has its own inference variables.
    rigid_parameters: Vec<TypeId>,
    unit: TypeId,
    i32_ty: TypeId,
    u8_ty: TypeId,
    f32_ty: TypeId,
    bool_ty: TypeId,
    char_ty: TypeId,
    str_ty: TypeId,
    never_ty: TypeId,
    named: alloc::collections::BTreeMap<alloc::string::String, TypeId>,
    nominal_identities: BTreeMap<TypeId, NominalStableTypeIdentity>,
    copy_impl_targets: Vec<TypeId>,
    copy_cache: Vec<AtomicU8>,
    storage_size_cache: Vec<AtomicUsize>,
    clone_impl_targets: Vec<TypeId>,
    copy_trait_enabled: bool,
    drop_impl_targets: Vec<TypeId>,
    compiler_memory_types: Vec<(TypeId, CompilerMemoryType)>,
    undo_log: Vec<TypeCtxUndo>,
    active_snapshots: usize,
}

#[derive(Debug, Clone)]
enum TypeCtxUndo {
    Arena {
        id: TypeId,
        previous: TypeKind,
    },
    Named {
        name: String,
        previous: Option<TypeId>,
    },
    NominalIdentity {
        id: TypeId,
        previous: Option<NominalStableTypeIdentity>,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct TypeCtxCheckpoint {
    arena_len: usize,
    undo_len: usize,
    copy_impl_targets_len: usize,
    clone_impl_targets_len: usize,
    drop_impl_targets_len: usize,
    compiler_memory_types_len: usize,
    copy_trait_enabled: bool,
    active_snapshots: usize,
}

#[derive(Default)]
struct CapabilityQueryStack {
    copy: BTreeSet<TypeId>,
    clone: BTreeSet<TypeId>,
    drop: BTreeSet<TypeId>,
}

impl Clone for TypeCtx {
    fn clone(&self) -> Self {
        Self {
            arena: self.arena.clone(),
            rigid_parameters: self.rigid_parameters.clone(),
            unit: self.unit,
            i32_ty: self.i32_ty,
            u8_ty: self.u8_ty,
            f32_ty: self.f32_ty,
            bool_ty: self.bool_ty,
            char_ty: self.char_ty,
            str_ty: self.str_ty,
            never_ty: self.never_ty,
            named: self.named.clone(),
            nominal_identities: self.nominal_identities.clone(),
            copy_impl_targets: self.copy_impl_targets.clone(),
            copy_cache: Vec::new(),
            storage_size_cache: Vec::new(),
            clone_impl_targets: self.clone_impl_targets.clone(),
            copy_trait_enabled: self.copy_trait_enabled,
            drop_impl_targets: self.drop_impl_targets.clone(),
            compiler_memory_types: self.compiler_memory_types.clone(),
            undo_log: Vec::new(),
            active_snapshots: 0,
        }
    }
}

static GLOBAL_UNIFY_DEPTH: AtomicUsize = AtomicUsize::new(0);

struct UnifyDepthGuard;
impl Drop for UnifyDepthGuard {
    fn drop(&mut self) {
        GLOBAL_UNIFY_DEPTH.fetch_sub(1, Ordering::SeqCst);
    }
}

impl TypeCtx {
    pub fn new() -> Self {
        let mut arena = Vec::new();
        let unit = TypeId(arena.len());
        arena.push(TypeKind::Unit);
        let i32_ty = TypeId(arena.len());
        arena.push(TypeKind::I32);
        let u8_ty = TypeId(arena.len());
        arena.push(TypeKind::U8);
        let f32_ty = TypeId(arena.len());
        arena.push(TypeKind::F32);
        let bool_ty = TypeId(arena.len());
        arena.push(TypeKind::Bool);
        let char_ty = TypeId(arena.len());
        arena.push(TypeKind::Char);
        let str_ty = TypeId(arena.len());
        arena.push(TypeKind::Str);
        let never_ty = TypeId(arena.len());
        arena.push(TypeKind::Never);

        Self {
            arena,
            rigid_parameters: Vec::new(),
            unit,
            i32_ty,
            u8_ty,
            f32_ty,
            bool_ty,
            char_ty,
            str_ty,
            never_ty,
            named: alloc::collections::BTreeMap::new(),
            nominal_identities: BTreeMap::new(),
            copy_impl_targets: Vec::new(),
            copy_cache: Vec::new(),
            storage_size_cache: Vec::new(),
            clone_impl_targets: Vec::new(),
            copy_trait_enabled: false,
            drop_impl_targets: Vec::new(),
            compiler_memory_types: Vec::new(),
            undo_log: Vec::new(),
            active_snapshots: 0,
        }
    }

    /// Wasm の関数本体が参照する各 `TypeId` と型定義の対応を、格納順も含めて比較する。
    /// Copy 判定と格納サイズは現在の型から再計算できる。巻き戻し用の履歴は現在の型に影響しない。
    /// 全フィールドを列挙し、型情報の追加時に比較の要否を明示する。
    #[deny(unused_variables)]
    pub(crate) fn same_codegen_types(&self, previous: &Self) -> bool {
        let Self {
            arena,
            rigid_parameters,
            unit,
            i32_ty,
            u8_ty,
            f32_ty,
            bool_ty,
            char_ty,
            str_ty,
            never_ty,
            named,
            nominal_identities,
            copy_impl_targets,
            copy_cache: _,
            storage_size_cache: _,
            clone_impl_targets,
            copy_trait_enabled,
            drop_impl_targets,
            compiler_memory_types,
            undo_log: _,
            active_snapshots: _,
        } = self;
        arena == &previous.arena
            && rigid_parameters == &previous.rigid_parameters
            && unit == &previous.unit
            && i32_ty == &previous.i32_ty
            && u8_ty == &previous.u8_ty
            && f32_ty == &previous.f32_ty
            && bool_ty == &previous.bool_ty
            && char_ty == &previous.char_ty
            && str_ty == &previous.str_ty
            && never_ty == &previous.never_ty
            && named == &previous.named
            && nominal_identities == &previous.nominal_identities
            && copy_impl_targets == &previous.copy_impl_targets
            && clone_impl_targets == &previous.clone_impl_targets
            && copy_trait_enabled == &previous.copy_trait_enabled
            && drop_impl_targets == &previous.drop_impl_targets
            && compiler_memory_types == &previous.compiler_memory_types
    }

    /// 推論中の試行を閉じた位置だけを、次回の型検査の開始点にできる。
    pub(crate) fn at_snapshot_boundary(&self) -> bool {
        self.active_snapshots == 0 && self.undo_log.is_empty()
    }

    pub fn checkpoint(&mut self) -> TypeCtxCheckpoint {
        let checkpoint = TypeCtxCheckpoint {
            arena_len: self.arena.len(),
            undo_len: self.undo_log.len(),
            copy_impl_targets_len: self.copy_impl_targets.len(),
            clone_impl_targets_len: self.clone_impl_targets.len(),
            drop_impl_targets_len: self.drop_impl_targets.len(),
            compiler_memory_types_len: self.compiler_memory_types.len(),
            copy_trait_enabled: self.copy_trait_enabled,
            active_snapshots: self.active_snapshots,
        };
        self.active_snapshots += 1;
        checkpoint
    }

    pub fn rollback(&mut self, checkpoint: TypeCtxCheckpoint) {
        while self.undo_log.len() > checkpoint.undo_len {
            match self.undo_log.pop().unwrap() {
                TypeCtxUndo::Arena { id, previous } => {
                    if id.0 < self.arena.len() {
                        self.arena[id.0] = previous;
                    }
                }
                TypeCtxUndo::Named { name, previous } => {
                    if let Some(previous) = previous {
                        self.named.insert(name, previous);
                    } else {
                        self.named.remove(&name);
                    }
                }
                TypeCtxUndo::NominalIdentity { id, previous } => {
                    if let Some(previous) = previous {
                        self.nominal_identities.insert(id, previous);
                    } else {
                        self.nominal_identities.remove(&id);
                    }
                }
            }
        }
        self.arena.truncate(checkpoint.arena_len);
        // 名義型の追加と上書きはともに履歴から復元し、再利用する ID に定義を残さない。
        debug_assert!(self
            .nominal_identities
            .last_key_value()
            .map_or(true, |(id, _)| id.0 < self.arena.len()));
        self.copy_impl_targets
            .truncate(checkpoint.copy_impl_targets_len);
        self.clone_impl_targets
            .truncate(checkpoint.clone_impl_targets_len);
        self.drop_impl_targets
            .truncate(checkpoint.drop_impl_targets_len);
        self.compiler_memory_types
            .truncate(checkpoint.compiler_memory_types_len);
        self.copy_trait_enabled = checkpoint.copy_trait_enabled;
        self.active_snapshots = checkpoint.active_snapshots;
    }

    /// Keep the changes made after a checkpoint and close that checkpoint.
    ///
    /// The undo log is still retained when an outer checkpoint exists, because
    /// the outer rollback must be able to undo the committed inner changes. If
    /// there is no outer checkpoint, the speculative undo entries can be
    /// discarded while the arena and binding changes remain committed.
    pub fn commit(&mut self, checkpoint: TypeCtxCheckpoint) {
        if checkpoint.active_snapshots == 0 {
            self.undo_log.truncate(checkpoint.undo_len);
        }
        self.active_snapshots = checkpoint.active_snapshots;
    }

    fn record_arena_update(&mut self, id: TypeId) {
        if self.active_snapshots == 0 || id.0 >= self.arena.len() {
            return;
        }
        self.undo_log.push(TypeCtxUndo::Arena {
            id,
            previous: self.arena[id.0].clone(),
        });
    }

    fn record_named_update(&mut self, name: &String) {
        if self.active_snapshots == 0 {
            return;
        }
        self.undo_log.push(TypeCtxUndo::Named {
            name: name.clone(),
            previous: self.named.get(name).copied(),
        });
    }

    pub fn unit(&self) -> TypeId {
        self.unit
    }
    pub fn i32(&self) -> TypeId {
        self.i32_ty
    }
    pub fn u8(&self) -> TypeId {
        self.u8_ty
    }
    pub fn f32(&self) -> TypeId {
        self.f32_ty
    }
    pub fn bool(&self) -> TypeId {
        self.bool_ty
    }
    pub fn char(&self) -> TypeId {
        self.char_ty
    }
    pub fn str(&self) -> TypeId {
        self.str_ty
    }
    pub fn never(&self) -> TypeId {
        self.never_ty
    }

    /// 現在の `TypeCtx` に存在する型 arena slot を決定的な順序で走査する。
    ///
    /// Resource summary cache のように stable key から現在 session の `TypeId` を探す処理は、
    /// `TypeId` そのものを cache key に入れず、arena 内の型を stable 表現へ変換して照合する。
    pub(crate) fn type_ids(&self) -> impl Iterator<Item = TypeId> + '_ {
        (0..self.arena.len()).map(TypeId)
    }

    pub(crate) fn with_rigid_parameters<R>(
        &mut self,
        params: &[TypeId],
        check: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let mark = self.rigid_parameters.len();
        self.rigid_parameters.extend_from_slice(params);
        let result = check(self);
        self.rigid_parameters.truncate(mark);
        result
    }

    pub(crate) fn rigid_parameters(&self) -> &[TypeId] {
        &self.rigid_parameters
    }

    pub(crate) fn is_rigid_parameter(&self, ty: TypeId) -> bool {
        self.rigid_parameters.contains(&self.resolve_id(ty))
    }

    pub fn fresh_var(&mut self, label: Option<alloc::string::String>) -> TypeId {
        let id = TypeId(self.arena.len());
        self.arena.push(TypeKind::Var(TypeVar {
            label,
            binding: None,
            copy_cap: false,
            clone_cap: false,
            drop_cap: false,
        }));
        id
    }

    pub fn set_var_capabilities(
        &mut self,
        var: TypeId,
        copy_cap: bool,
        clone_cap: bool,
        drop_cap: bool,
    ) {
        self.record_arena_update(var);
        if let TypeKind::Var(tv) = &mut self.arena[var.0] {
            tv.copy_cap = copy_cap;
            tv.clone_cap = clone_cap;
            tv.drop_cap = drop_cap;
        }
    }

    pub fn snapshot_type_var_bindings(
        &self,
        ty: TypeId,
    ) -> alloc::collections::BTreeMap<TypeId, Option<TypeId>> {
        let mut out = alloc::collections::BTreeMap::new();
        self.any_type_var_binding(ty, TypeVarScope::Definition, |id, binding| {
            out.insert(id, binding);
            false
        });
        out
    }

    pub fn restore_type_var_bindings(
        &mut self,
        snapshot: &alloc::collections::BTreeMap<TypeId, Option<TypeId>>,
    ) {
        for (var, binding) in snapshot {
            self.record_arena_update(*var);
            if let TypeKind::Var(tv) = &mut self.arena[var.0] {
                tv.binding = *binding;
            }
        }
    }

    /// 単相化では定義本体のフィールドや variant の payload も検査する。
    pub(crate) fn type_has_unbound_var(&self, ty: TypeId) -> bool {
        self.any_type_var_binding(ty, TypeVarScope::Definition, |_, binding| binding.is_none())
    }

    /// コード生成時の署名では、型適用済みの構造体と列挙型は実型引数を調べる。
    /// 列挙型の payload は定義側で検査済みであり、署名には型引数だけが現れる。
    pub(crate) fn codegen_type_has_unbound_var(&self, ty: TypeId) -> bool {
        self.any_type_var_binding(ty, TypeVarScope::CodegenSignature, |_, binding| {
            binding.is_none()
        })
    }

    /// 型グラフの各変数を一度だけ調べ、条件を満たした時点で走査を終了する。
    /// 束縛済みの変数も保存できるよう、解決前の ID から参照先をたどる。
    fn any_type_var_binding(
        &self,
        root: TypeId,
        scope: TypeVarScope,
        mut visit: impl FnMut(TypeId, Option<TypeId>) -> bool,
    ) -> bool {
        let mut seen = BTreeSet::new();
        let mut pending = Vec::new();
        let mut current = Some(root);
        while let Some(id) = current.take().or_else(|| pending.pop()) {
            match &self.arena[id.0] {
                TypeKind::Unit
                | TypeKind::I32
                | TypeKind::U8
                | TypeKind::F32
                | TypeKind::Bool
                | TypeKind::Char
                | TypeKind::Str
                | TypeKind::Never
                | TypeKind::Named(_) => {}
                _ if !seen.insert(id) => {}
                TypeKind::Var(v) => {
                    if visit(id, v.binding) {
                        return true;
                    }
                    current = v.binding;
                }
                TypeKind::Enum {
                    type_params,
                    variants,
                    ..
                } => {
                    if scope == TypeVarScope::Definition {
                        pending.extend(variants.iter().rev().filter_map(|v| v.payload));
                    }
                    pending.extend(type_params.iter().rev().copied());
                }
                TypeKind::Struct {
                    type_params,
                    fields,
                    ..
                } => {
                    pending.extend(fields.iter().rev().copied());
                    pending.extend(type_params.iter().rev().copied());
                }
                TypeKind::Function {
                    type_params,
                    params,
                    result,
                    ..
                } => {
                    pending.push(*result);
                    pending.extend(params.iter().rev().copied());
                    pending.extend(type_params.iter().rev().copied());
                }
                TypeKind::Tuple { items } => pending.extend(items.iter().rev().copied()),
                TypeKind::Apply { base, args } => {
                    pending.extend(args.iter().rev().copied());
                    if scope == TypeVarScope::Definition
                        || !matches!(
                            self.get_ref(self.resolve_id(*base)),
                            TypeKind::Struct { .. } | TypeKind::Enum { .. }
                        )
                    {
                        current = Some(*base);
                    }
                }
                TypeKind::Box(inner) | TypeKind::Reference(inner, _) => current = Some(*inner),
            }
        }
        false
    }

    pub fn register_named(&mut self, name: alloc::string::String, kind: TypeKind) -> TypeId {
        if let Some(existing) = self.named.get(&name) {
            // upgrade placeholder Named to concrete kind
            let eid = *existing;
            match &self.arena[eid.0] {
                TypeKind::Named(_) => {
                    self.record_arena_update(eid);
                    self.arena[eid.0] = kind;
                }
                _ => {}
            }
            eid
        } else {
            let id = TypeId(self.arena.len());
            self.arena.push(kind);
            self.record_named_update(&name);
            self.named.insert(name, id);
            id
        }
    }

    pub fn register_named_with_stable_identity(
        &mut self,
        name: alloc::string::String,
        kind: TypeKind,
        identity: NominalStableTypeIdentity,
    ) -> TypeId {
        let id = self.register_named(name, kind);
        let previous = self.nominal_identities.insert(id, identity);
        if self.active_snapshots != 0 {
            self.undo_log
                .push(TypeCtxUndo::NominalIdentity { id, previous });
        }
        id
    }

    pub fn nominal_stable_identity(&self, id: TypeId) -> Option<&NominalStableTypeIdentity> {
        let resolved = self.resolve_named_type_id(id);
        if let Some(identity) = self.nominal_identities.get(&resolved) {
            return Some(identity);
        }
        let name = match self.get_ref(resolved) {
            TypeKind::Enum { name, .. } | TypeKind::Struct { name, .. } => name,
            _ => return None,
        };
        let named_id = self.named.get(name).copied()?;
        let named_id = self.resolve_named_type_id(named_id);
        self.nominal_identities.get(&named_id)
    }

    pub fn nominal_definition_hash(&self, kind: &TypeKind) -> Option<u64> {
        let mut hash = NominalDefinitionHasher::new("neplg2-nominal-definition-surface-v1");
        match kind {
            TypeKind::Enum {
                is_linear,
                type_params,
                variants,
                ..
            } => {
                hash.write_str(if *is_linear { "linear enum" } else { "enum" });
                self.hash_nominal_type_list(&mut hash, type_params)?;
                hash.write_usize(variants.len());
                for variant in variants {
                    hash.write_str(&variant.name);
                    match variant.payload {
                        Some(payload) => {
                            hash.write_bool(true);
                            self.hash_nominal_type_surface(
                                &mut hash,
                                payload,
                                &mut BTreeSet::new(),
                            )?;
                        }
                        None => hash.write_bool(false),
                    }
                }
            }
            TypeKind::Struct {
                type_params,
                fields,
                field_names,
                ..
            } => {
                if fields.len() != field_names.len() {
                    return None;
                }
                hash.write_str("struct");
                self.hash_nominal_type_list(&mut hash, type_params)?;
                hash.write_usize(fields.len());
                for (field_name, field_ty) in field_names.iter().zip(fields.iter()) {
                    hash.write_str(field_name);
                    self.hash_nominal_type_surface(&mut hash, *field_ty, &mut BTreeSet::new())?;
                }
            }
            _ => return None,
        }
        Some(hash.finish())
    }

    fn hash_nominal_type_list(
        &self,
        hash: &mut NominalDefinitionHasher,
        items: &[TypeId],
    ) -> Option<()> {
        hash.write_usize(items.len());
        for item in items {
            self.hash_nominal_type_surface(hash, *item, &mut BTreeSet::new())?;
        }
        Some(())
    }

    fn hash_nominal_type_surface(
        &self,
        hash: &mut NominalDefinitionHasher,
        ty: TypeId,
        seen: &mut BTreeSet<TypeId>,
    ) -> Option<()> {
        let resolved = self.resolve_named_type_id(ty);
        if !seen.insert(resolved) {
            return None;
        }
        let result = match self.get_ref(resolved) {
            TypeKind::Unit => {
                hash.write_str("unit");
                Some(())
            }
            TypeKind::I32 => {
                hash.write_str("i32");
                Some(())
            }
            TypeKind::U8 => {
                hash.write_str("u8");
                Some(())
            }
            TypeKind::F32 => {
                hash.write_str("f32");
                Some(())
            }
            TypeKind::Bool => {
                hash.write_str("bool");
                Some(())
            }
            TypeKind::Char => {
                hash.write_str("char");
                Some(())
            }
            TypeKind::Str => {
                hash.write_str("str");
                Some(())
            }
            TypeKind::Never => {
                hash.write_str("never");
                Some(())
            }
            TypeKind::Named(name) => {
                if let Some(identity) = self.nominal_stable_identity(resolved) {
                    hash.write_str(identity.stable_key_component().as_str());
                    Some(())
                } else {
                    let scalar = BackendScalarType::from_name(name.as_str())?;
                    hash.write_str("backend-scalar");
                    hash.write_str(scalar.source_name());
                    Some(())
                }
            }
            TypeKind::Enum { .. } | TypeKind::Struct { .. } => {
                let identity = self.nominal_stable_identity(resolved)?;
                hash.write_str(identity.stable_key_component().as_str());
                Some(())
            }
            TypeKind::Tuple { items } => {
                hash.write_str("tuple");
                self.hash_nominal_type_list(hash, items)
            }
            TypeKind::Function {
                type_params,
                params,
                result,
                effect,
            } => {
                hash.write_str("fn");
                hash.write_str(match effect {
                    Effect::Pure => "pure",
                    Effect::Impure => "impure",
                });
                self.hash_nominal_type_list(hash, type_params)?;
                self.hash_nominal_type_list(hash, params)?;
                self.hash_nominal_type_surface(hash, *result, seen)
            }
            TypeKind::Var(var) => match var.binding {
                Some(binding) => self.hash_nominal_type_surface(hash, binding, seen),
                None => {
                    hash.write_str("var");
                    hash.write_str(var.label.as_deref()?);
                    hash.write_bool(var.copy_cap);
                    hash.write_bool(var.clone_cap);
                    hash.write_bool(var.drop_cap);
                    Some(())
                }
            },
            TypeKind::Apply { base, args } => {
                hash.write_str("apply");
                self.hash_nominal_type_surface(hash, *base, seen)?;
                self.hash_nominal_type_list(hash, args)
            }
            TypeKind::Box(inner) => {
                hash.write_str("box");
                self.hash_nominal_type_surface(hash, *inner, seen)
            }
            TypeKind::Reference(inner, is_mut) => {
                hash.write_str("ref");
                hash.write_bool(*is_mut);
                self.hash_nominal_type_surface(hash, *inner, seen)
            }
        };
        seen.remove(&resolved);
        result
    }

    pub fn lookup_named(&self, name: &str) -> Option<TypeId> {
        self.named.get(name).copied()
    }

    pub fn function(
        &mut self,
        type_params: Vec<TypeId>,
        params: Vec<TypeId>,
        result: TypeId,
        effect: Effect,
    ) -> TypeId {
        let id = TypeId(self.arena.len());
        self.arena.push(TypeKind::Function {
            type_params,
            params,
            result,
            effect,
        });
        id
    }

    pub fn tuple(&mut self, items: Vec<TypeId>) -> TypeId {
        let id = TypeId(self.arena.len());
        self.arena.push(TypeKind::Tuple { items });
        id
    }

    pub fn resolve_id(&self, id: TypeId) -> TypeId {
        let mut cur = id;
        let mut i = 0;
        loop {
            if i > 5000 {
                return cur;
            }
            match &self.arena[cur.0] {
                TypeKind::Var(tv) => {
                    if let Some(next) = tv.binding {
                        cur = next;
                    } else {
                        return cur;
                    }
                }
                _ => return cur,
            }
            i += 1;
        }
    }

    /// 型変数の束縛と名前付き型の実体をたどり、名義型判定やレイアウト計算で使う ID を返す。
    pub fn resolve_named_type_id(&self, id: TypeId) -> TypeId {
        let mut cur = self.resolve_id(id);
        let mut i = 0;
        loop {
            if i > 5000 {
                return cur;
            }
            match &self.arena[cur.0] {
                TypeKind::Named(name) => {
                    let Some(next) = self.named.get(name).copied() else {
                        return cur;
                    };
                    let next = self.resolve_id(next);
                    if next == cur {
                        return cur;
                    }
                    cur = next;
                }
                _ => return cur,
            }
            i += 1;
        }
    }

    fn nominal_apply_base(&self, base: TypeId) -> Option<(NominalApplyKind, &str, usize, TypeId)> {
        let base = self.resolve_named_type_id(base);
        match &self.arena[base.0] {
            TypeKind::Enum {
                name, type_params, ..
            } => Some((NominalApplyKind::Enum, name, type_params.len(), base)),
            TypeKind::Struct {
                name, type_params, ..
            } => Some((NominalApplyKind::Struct, name, type_params.len(), base)),
            _ => None,
        }
    }

    /// 双方が構造的に照合すべき型の場合に限り、呼出側に比較を委ねる。
    fn nominal_apply_bases_match(&self, left: TypeId, right: TypeId) -> Option<bool> {
        match (
            self.nominal_apply_base(left),
            self.nominal_apply_base(right),
        ) {
            (
                Some((left_kind, left_name, left_arity, _)),
                Some((right_kind, right_name, right_arity, _)),
            ) => Some(
                left_kind == right_kind && left_name == right_name && left_arity == right_arity,
            ),
            (None, None) => None,
            _ => Some(false),
        }
    }

    fn is_nominal_definition_id(&self, id: TypeId, kind: NominalApplyKind, name: &str) -> bool {
        let Some(named_id) = self.named.get(name).copied() else {
            return false;
        };
        let id = self.resolve_named_type_id(id);
        let named_id = self.resolve_named_type_id(named_id);
        if id != named_id {
            return false;
        }
        matches!(
            (kind, self.arena.get(id.0)),
            (NominalApplyKind::Enum, Some(TypeKind::Enum { .. }))
                | (NominalApplyKind::Struct, Some(TypeKind::Struct { .. }))
        )
    }

    fn unify_apply_bases(&mut self, left: TypeId, right: TypeId) -> Result<(), UnifyError> {
        match (
            self.nominal_apply_base(left),
            self.nominal_apply_base(right),
        ) {
            (
                Some((left_kind, left_name, left_arity, _)),
                Some((right_kind, right_name, right_arity, _)),
            ) if left_kind == right_kind
                && left_name == right_name
                && left_arity == right_arity =>
            {
                Ok(())
            }
            (Some(_), Some(_)) => Err(UnifyError::Mismatch),
            _ => self.unify(left, right).map(|_| ()),
        }
    }

    pub fn register_copy_impl_target(&mut self, id: TypeId) {
        let resolved = self.resolve_id(id);
        if self
            .copy_impl_targets
            .iter()
            .any(|t| self.same_type(*t, resolved))
        {
            return;
        }
        self.copy_impl_targets.push(resolved);
    }

    pub fn has_copy_impl_target(&self, id: TypeId) -> bool {
        let mut stack = CapabilityQueryStack::default();
        self.has_copy_impl_target_inner(id, &mut stack)
    }

    fn has_copy_impl_target_inner(&self, id: TypeId, stack: &mut CapabilityQueryStack) -> bool {
        let resolved = self.resolve_id(id);
        self.copy_impl_targets
            .iter()
            .any(|t| self.type_pattern_matches_with_capability_stack(*t, resolved, stack))
    }

    pub fn register_clone_impl_target(&mut self, id: TypeId) {
        let resolved = self.resolve_id(id);
        if self
            .clone_impl_targets
            .iter()
            .any(|t| self.same_type(*t, resolved))
        {
            return;
        }
        self.clone_impl_targets.push(resolved);
    }

    pub fn has_clone_impl_target(&self, id: TypeId) -> bool {
        let mut stack = CapabilityQueryStack::default();
        self.has_clone_impl_target_inner(id, &mut stack)
    }

    fn has_clone_impl_target_inner(&self, id: TypeId, stack: &mut CapabilityQueryStack) -> bool {
        let resolved = self.resolve_id(id);
        self.clone_impl_targets
            .iter()
            .any(|t| self.type_pattern_matches_with_capability_stack(*t, resolved, stack))
    }

    pub fn register_drop_impl_target(&mut self, id: TypeId) {
        let resolved = self.resolve_id(id);
        if self
            .drop_impl_targets
            .iter()
            .any(|t| self.same_type(*t, resolved))
        {
            return;
        }
        self.drop_impl_targets.push(resolved);
    }

    pub fn mark_compiler_memory_type(&mut self, id: TypeId, memory_type: CompilerMemoryType) {
        let resolved = self.resolve_named_type_id(self.resolve_id(id));
        if self
            .compiler_memory_types
            .iter()
            .any(|(ty, registered)| *ty == resolved && *registered == memory_type)
        {
            return;
        }
        self.compiler_memory_types.push((resolved, memory_type));
    }

    pub fn compiler_memory_type(&self, id: TypeId) -> Option<CompilerMemoryType> {
        let resolved = self.resolve_named_type_id(self.resolve_id(id));
        self.compiler_memory_types
            .iter()
            .find_map(|(ty, memory_type)| (*ty == resolved).then_some(*memory_type))
    }

    pub fn has_drop_impl_target(&self, id: TypeId) -> bool {
        let mut stack = CapabilityQueryStack::default();
        self.has_drop_impl_target_inner(id, &mut stack)
    }

    fn has_drop_impl_target_inner(&self, id: TypeId, stack: &mut CapabilityQueryStack) -> bool {
        let resolved = self.resolve_id(id);
        self.drop_impl_targets
            .iter()
            .any(|t| self.type_pattern_matches_with_capability_stack(*t, resolved, stack))
    }

    pub fn type_pattern_matches(&self, pattern: TypeId, actual: TypeId) -> bool {
        let mut stack = CapabilityQueryStack::default();
        self.type_pattern_matches_with_capability_stack(pattern, actual, &mut stack)
    }

    fn type_pattern_matches_with_capability_stack(
        &self,
        pattern: TypeId,
        actual: TypeId,
        stack: &mut CapabilityQueryStack,
    ) -> bool {
        let mut seen = BTreeSet::new();
        let mut mapping = BTreeMap::new();
        self.type_pattern_matches_inner(pattern, actual, &mut mapping, &mut seen, stack)
    }

    fn type_pattern_matches_inner(
        &self,
        pattern: TypeId,
        actual: TypeId,
        mapping: &mut BTreeMap<TypeId, TypeId>,
        seen: &mut BTreeSet<(TypeId, TypeId)>,
        stack: &mut CapabilityQueryStack,
    ) -> bool {
        let pattern = self.resolve_id(pattern);
        let actual = self.resolve_id(actual);
        match (self.get_ref(pattern), self.get_ref(actual)) {
            (TypeKind::Unit, TypeKind::Unit)
            | (TypeKind::I32, TypeKind::I32)
            | (TypeKind::U8, TypeKind::U8)
            | (TypeKind::F32, TypeKind::F32)
            | (TypeKind::Bool, TypeKind::Bool)
            | (TypeKind::Char, TypeKind::Char)
            | (TypeKind::Str, TypeKind::Str)
            | (TypeKind::Never, TypeKind::Never) => true,
            (TypeKind::Named(a), TypeKind::Named(b)) => a == b,
            // 型変数は任意の種類の型に対応し得る。再帰を伴う候補だけを記録する。
            (p, a)
                if !matches!(p, TypeKind::Var(_))
                    && core::mem::discriminant(p) != core::mem::discriminant(a) =>
            {
                false
            }
            _ if !seen.insert((pattern, actual)) => true,
            (TypeKind::Var(v), _) => {
                if let Some(bound) = v.binding {
                    return self.type_pattern_matches_inner(bound, actual, mapping, seen, stack);
                }
                if !self.pattern_var_capabilities_match(v, actual, stack) {
                    return false;
                }
                match mapping.get(&pattern).copied() {
                    Some(prev) => self.same_type(prev, actual),
                    None => {
                        mapping.insert(pattern, actual);
                        true
                    }
                }
            }
            (TypeKind::Reference(ai, am), TypeKind::Reference(bi, bm)) => {
                am == bm && self.type_pattern_matches_inner(*ai, *bi, mapping, seen, stack)
            }
            (TypeKind::Box(ai), TypeKind::Box(bi)) => {
                self.type_pattern_matches_inner(*ai, *bi, mapping, seen, stack)
            }
            (TypeKind::Tuple { items: a }, TypeKind::Tuple { items: b }) => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b.iter())
                        .all(|(x, y)| self.type_pattern_matches_inner(*x, *y, mapping, seen, stack))
            }
            (
                TypeKind::Function {
                    type_params: a_tps,
                    params: a_ps,
                    result: a_r,
                    effect: a_effect,
                },
                TypeKind::Function {
                    type_params: b_tps,
                    params: b_ps,
                    result: b_r,
                    effect: b_effect,
                },
            ) => {
                a_effect == b_effect
                    && a_tps.len() == b_tps.len()
                    && a_ps.len() == b_ps.len()
                    && a_tps
                        .iter()
                        .zip(b_tps.iter())
                        .all(|(x, y)| self.type_pattern_matches_inner(*x, *y, mapping, seen, stack))
                    && a_ps
                        .iter()
                        .zip(b_ps.iter())
                        .all(|(x, y)| self.type_pattern_matches_inner(*x, *y, mapping, seen, stack))
                    && self.type_pattern_matches_inner(*a_r, *b_r, mapping, seen, stack)
            }
            (
                TypeKind::Apply {
                    base: a_base,
                    args: a_args,
                },
                TypeKind::Apply {
                    base: b_base,
                    args: b_args,
                },
            ) => {
                let bases_match = self
                    .nominal_apply_bases_match(*a_base, *b_base)
                    .unwrap_or_else(|| {
                        self.type_pattern_matches_inner(*a_base, *b_base, mapping, seen, stack)
                    });
                bases_match
                    && a_args.len() == b_args.len()
                    && a_args
                        .iter()
                        .zip(b_args.iter())
                        .all(|(x, y)| self.type_pattern_matches_inner(*x, *y, mapping, seen, stack))
            }
            (
                TypeKind::Struct {
                    name: a_name,
                    type_params: a_tps,
                    fields: a_fields,
                    ..
                },
                TypeKind::Struct {
                    name: b_name,
                    type_params: b_tps,
                    fields: b_fields,
                    ..
                },
            ) => {
                a_name == b_name
                    && a_tps.len() == b_tps.len()
                    && a_fields.len() == b_fields.len()
                    && a_tps
                        .iter()
                        .zip(b_tps.iter())
                        .all(|(x, y)| self.type_pattern_matches_inner(*x, *y, mapping, seen, stack))
                    && a_fields
                        .iter()
                        .zip(b_fields.iter())
                        .all(|(x, y)| self.type_pattern_matches_inner(*x, *y, mapping, seen, stack))
            }
            (
                TypeKind::Enum {
                    is_linear: a_linear,
                    name: a_name,
                    type_params: a_tps,
                    variants: a_vs,
                    ..
                },
                TypeKind::Enum {
                    is_linear: b_linear,
                    name: b_name,
                    type_params: b_tps,
                    variants: b_vs,
                    ..
                },
            ) => {
                a_name == b_name
                    && a_linear == b_linear
                    && a_tps.len() == b_tps.len()
                    && a_vs.len() == b_vs.len()
                    && a_tps
                        .iter()
                        .zip(b_tps.iter())
                        .all(|(x, y)| self.type_pattern_matches_inner(*x, *y, mapping, seen, stack))
                    && a_vs.iter().zip(b_vs.iter()).all(|(x, y)| {
                        x.name == y.name
                            && match (x.payload, y.payload) {
                                (Some(px), Some(py)) => {
                                    self.type_pattern_matches_inner(px, py, mapping, seen, stack)
                                }
                                (None, None) => true,
                                _ => false,
                            }
                    })
            }
            _ => false,
        }
    }

    fn pattern_var_capabilities_match(
        &self,
        var: &TypeVar,
        actual: TypeId,
        stack: &mut CapabilityQueryStack,
    ) -> bool {
        (!var.copy_cap || self.is_copy_inner(actual, stack))
            && (!var.clone_cap || self.has_clone_inner(actual, stack))
            && (!var.drop_cap || self.has_drop_inner(actual, stack))
    }

    pub fn set_copy_trait_enabled(&mut self, enabled: bool) {
        self.copy_trait_enabled = enabled;
    }

    pub fn has_linear_declarations(&self) -> bool {
        self.named.values().any(|id| {
            matches!(self.get_ref(*id), TypeKind::Enum { is_linear: true, .. })
        })
    }

    pub fn is_copy_eligible(&self, id: TypeId) -> bool {
        let mut visiting = BTreeSet::new();
        let mapping = BTreeMap::new();
        self.is_copy_eligible_inner(id, &mut visiting, &mapping, false)
    }

    pub fn is_copy_impl_eligible(&self, id: TypeId) -> bool {
        let mut visiting = BTreeSet::new();
        let mapping = BTreeMap::new();
        self.is_copy_eligible_inner(id, &mut visiting, &mapping, true)
    }

    /// 型と実装の集合が固定されている検査中だけ、型ごとの Copy 判定と格納サイズを再利用する。
    /// 呼び出し先には共有参照を渡し、判定結果の破棄後に型の変更を許す。
    pub(crate) fn with_resource_type_cache<R>(&mut self, check: impl FnOnce(&Self) -> R) -> R {
        struct Scope<'a>(&'a mut TypeCtx);
        impl Drop for Scope<'_> {
            fn drop(&mut self) {
                self.0.copy_cache = Vec::new();
                self.0.storage_size_cache = Vec::new();
            }
        }

        self.copy_cache = (0..self.arena.len()).map(|_| AtomicU8::new(0)).collect();
        self.storage_size_cache = (0..self.arena.len())
            .map(|_| AtomicUsize::new(usize::MAX))
            .collect();
        let scope = Scope(self);
        check(scope.0)
    }

    /// 型引数の外部置換がない場合だけ、型 ID で格納サイズを一意に指定できる。
    /// 共有中の型は不変であり、同じ型の並行計算は同じ値を生成する。
    pub(crate) fn storage_size_for_fixed_type(
        &self,
        id: TypeId,
        compute: impl FnOnce() -> usize,
    ) -> usize {
        let Some(slot) = self.storage_size_cache.get(id.0) else {
            return compute();
        };
        let cached = slot.load(Ordering::Relaxed);
        if cached != usize::MAX {
            return cached;
        }
        let size = compute();
        slot.store(size, Ordering::Relaxed);
        size
    }

    pub fn is_copy(&self, id: TypeId) -> bool {
        // 制約の再帰検査は訪問中の型に依存するため、最外の問い合わせだけを保存する。
        // 各要素が判定結果の全情報を持ち、他のメモリとの同期を要しない。
        const COPY: u8 = 1;
        const MOVE: u8 = 2;
        let slot = self.copy_cache.get(id.0);
        if let Some(slot) = slot {
            match slot.load(Ordering::Relaxed) {
                COPY => return true,
                MOVE => return false,
                _ => {}
            }
        }
        let result = self.is_copy_inner(id, &mut CapabilityQueryStack::default());
        if let Some(slot) = slot {
            slot.store(if result { COPY } else { MOVE }, Ordering::Relaxed);
        }
        result
    }

    fn is_copy_inner(&self, id: TypeId, stack: &mut CapabilityQueryStack) -> bool {
        if self.copy_trait_enabled {
            return self.is_copy_with_trait_model_inner(id, stack);
        }
        let resolved = self.resolve_id(id);
        match self.get_ref(resolved) {
            TypeKind::Never => true,
            TypeKind::Reference(_, is_mut) => !*is_mut,
            TypeKind::Var(v) => v
                .binding
                .map(|b| self.is_copy_inner(b, stack))
                .unwrap_or(v.copy_cap),
            _ => false,
        }
    }

    fn is_copy_with_trait_model_inner(&self, id: TypeId, stack: &mut CapabilityQueryStack) -> bool {
        let resolved = self.resolve_id(id);
        if !stack.copy.insert(resolved) {
            return false;
        }
        let result = match self.get_ref(resolved) {
            TypeKind::Never => true,
            TypeKind::Reference(_, is_mut) => !*is_mut,
            TypeKind::Unit
            | TypeKind::I32
            | TypeKind::U8
            | TypeKind::F32
            | TypeKind::Bool
            | TypeKind::Char
            | TypeKind::Str
            | TypeKind::Named(_)
            | TypeKind::Struct { .. }
            | TypeKind::Enum { .. }
            | TypeKind::Apply { .. } => self.has_copy_impl_target_inner(resolved, stack),
            TypeKind::Tuple { items } => items.iter().all(|t| self.is_copy_inner(*t, stack)),
            TypeKind::Var(v) => v
                .binding
                .map(|b| self.is_copy_inner(b, stack))
                .unwrap_or(v.copy_cap),
            TypeKind::Function { .. } => true,
            TypeKind::Box(_) => false,
        };
        stack.copy.remove(&resolved);
        result
    }

    pub fn has_clone(&self, id: TypeId) -> bool {
        let mut stack = CapabilityQueryStack::default();
        self.has_clone_inner(id, &mut stack)
    }

    fn has_clone_inner(&self, id: TypeId, stack: &mut CapabilityQueryStack) -> bool {
        let resolved = self.resolve_id(id);
        if !stack.clone.insert(resolved) {
            return false;
        }
        let result = match self.get_ref(resolved) {
            TypeKind::Never => true,
            TypeKind::Reference(_, is_mut) => !*is_mut,
            TypeKind::Unit
            | TypeKind::I32
            | TypeKind::U8
            | TypeKind::F32
            | TypeKind::Bool
            | TypeKind::Char
            | TypeKind::Str => self.has_clone_impl_target_inner(resolved, stack),
            TypeKind::Named(_) => self.has_clone_impl_target_inner(resolved, stack),
            TypeKind::Tuple { items } => {
                items.iter().all(|t| self.has_clone_inner(*t, stack))
                    || self.has_clone_impl_target_inner(resolved, stack)
            }
            TypeKind::Struct { .. } | TypeKind::Enum { .. } => {
                self.has_clone_impl_target_inner(resolved, stack)
            }
            TypeKind::Apply { .. } => self.has_clone_impl_target_inner(resolved, stack),
            TypeKind::Box(_) => false,
            TypeKind::Function { .. } => true,
            TypeKind::Var(v) => v
                .binding
                .map(|b| self.has_clone_inner(b, stack))
                .unwrap_or(v.clone_cap || v.copy_cap),
        };
        stack.clone.remove(&resolved);
        result
    }

    pub fn has_drop(&self, id: TypeId) -> bool {
        let mut stack = CapabilityQueryStack::default();
        self.has_drop_inner(id, &mut stack)
    }

    fn has_drop_inner(&self, id: TypeId, stack: &mut CapabilityQueryStack) -> bool {
        let resolved = self.resolve_id(id);
        if !stack.drop.insert(resolved) {
            return false;
        }
        let result = match self.get_ref(resolved) {
            TypeKind::Never => false,
            TypeKind::Reference(_, _) => false,
            TypeKind::Unit
            | TypeKind::I32
            | TypeKind::U8
            | TypeKind::F32
            | TypeKind::Bool
            | TypeKind::Char
            | TypeKind::Str => self.has_drop_impl_target_inner(resolved, stack),
            TypeKind::Named(_) => self.has_drop_impl_target_inner(resolved, stack),
            TypeKind::Tuple { items } => {
                items.iter().any(|t| self.has_drop_inner(*t, stack))
                    || self.has_drop_impl_target_inner(resolved, stack)
            }
            TypeKind::Struct { .. } | TypeKind::Enum { .. } => {
                self.has_drop_impl_target_inner(resolved, stack)
            }
            TypeKind::Apply { .. } | TypeKind::Box(_) => {
                self.has_drop_impl_target_inner(resolved, stack)
            }
            TypeKind::Function { .. } => false,
            TypeKind::Var(v) => v
                .binding
                .map(|b| self.has_drop_inner(b, stack))
                .unwrap_or(v.drop_cap),
        };
        stack.drop.remove(&resolved);
        result
    }

    fn is_copy_eligible_inner(
        &self,
        id: TypeId,
        visiting: &mut BTreeSet<TypeId>,
        mapping: &BTreeMap<TypeId, TypeId>,
        allow_opaque_named: bool,
    ) -> bool {
        let resolved = mapping
            .get(&self.resolve_id(id))
            .copied()
            .unwrap_or_else(|| self.resolve_id(id));
        if !visiting.insert(resolved) {
            return false;
        }
        let result = match self.get_ref(resolved) {
            TypeKind::Unit
            | TypeKind::I32
            | TypeKind::U8
            | TypeKind::F32
            | TypeKind::Bool
            | TypeKind::Char
            | TypeKind::Str
            | TypeKind::Never => true,
            TypeKind::Reference(_, is_mut) => !*is_mut,
            TypeKind::Box(_) => false,
            TypeKind::Enum { is_linear: true, .. } => false,
            TypeKind::Enum { variants, .. } => variants.iter().all(|v| {
                v.payload
                    .map(|p| self.is_copy_eligible_inner(p, visiting, mapping, allow_opaque_named))
                    .unwrap_or(true)
            }),
            TypeKind::Struct { fields, .. } => fields
                .iter()
                .all(|f| self.is_copy_eligible_inner(*f, visiting, mapping, allow_opaque_named)),
            TypeKind::Tuple { items } => items
                .iter()
                .all(|t| self.is_copy_eligible_inner(*t, visiting, mapping, allow_opaque_named)),
            TypeKind::Apply { base, args } => {
                let resolved_base = mapping
                    .get(&self.resolve_id(*base))
                    .copied()
                    .unwrap_or_else(|| self.resolve_id(*base));
                match self.get_ref(resolved_base) {
                    TypeKind::Struct {
                        type_params,
                        fields,
                        ..
                    } => {
                        if type_params.len() != args.len() {
                            false
                        } else {
                            let mut nested = mapping.clone();
                            for (tp, arg) in type_params.iter().zip(args.iter()) {
                                let rhs = mapping
                                    .get(&self.resolve_id(*arg))
                                    .copied()
                                    .unwrap_or_else(|| self.resolve_id(*arg));
                                nested.insert(self.resolve_id(*tp), rhs);
                            }
                            fields.iter().all(|f| {
                                self.is_copy_eligible_inner(
                                    *f,
                                    visiting,
                                    &nested,
                                    allow_opaque_named,
                                )
                            })
                        }
                    }
                    TypeKind::Enum { is_linear: true, .. } => false,
                    TypeKind::Enum {
                        type_params,
                        variants,
                        ..
                    } => {
                        if type_params.len() != args.len() {
                            false
                        } else {
                            let mut nested = mapping.clone();
                            for (tp, arg) in type_params.iter().zip(args.iter()) {
                                let rhs = mapping
                                    .get(&self.resolve_id(*arg))
                                    .copied()
                                    .unwrap_or_else(|| self.resolve_id(*arg));
                                nested.insert(self.resolve_id(*tp), rhs);
                            }
                            variants.iter().all(|v| {
                                v.payload
                                    .map(|p| {
                                        self.is_copy_eligible_inner(
                                            p,
                                            visiting,
                                            &nested,
                                            allow_opaque_named,
                                        )
                                    })
                                    .unwrap_or(true)
                            })
                        }
                    }
                    _ => false,
                }
            }
            TypeKind::Function { .. } => true,
            TypeKind::Var(v) => {
                if let Some(b) = v.binding {
                    self.is_copy_eligible_inner(b, visiting, mapping, allow_opaque_named)
                } else {
                    v.copy_cap
                }
            }
            TypeKind::Named(name) => {
                if allow_opaque_named {
                    true
                } else {
                    BackendScalarType::from_name(name.as_str()).is_some()
                }
            }
        };
        visiting.remove(&resolved);
        result
    }

    pub fn same_type(&self, a: TypeId, b: TypeId) -> bool {
        let mut seen = BTreeSet::new();
        self.same_type_inner(self.resolve_id(a), self.resolve_id(b), &mut seen)
    }

    fn same_type_inner(&self, a: TypeId, b: TypeId, seen: &mut BTreeSet<(TypeId, TypeId)>) -> bool {
        let ra = self.resolve_id(a);
        let rb = self.resolve_id(b);
        if ra == rb {
            return true;
        }
        let key = if ra <= rb { (ra, rb) } else { (rb, ra) };
        if !seen.insert(key) {
            return true;
        }
        let result = match (self.get_ref(ra), self.get_ref(rb)) {
            (TypeKind::Unit, TypeKind::Unit)
            | (TypeKind::I32, TypeKind::I32)
            | (TypeKind::U8, TypeKind::U8)
            | (TypeKind::F32, TypeKind::F32)
            | (TypeKind::Bool, TypeKind::Bool)
            | (TypeKind::Char, TypeKind::Char)
            | (TypeKind::Str, TypeKind::Str)
            | (TypeKind::Never, TypeKind::Never) => true,
            (TypeKind::Named(na), TypeKind::Named(nb)) => na == nb,
            (TypeKind::Box(ia), TypeKind::Box(ib)) => self.same_type_inner(*ia, *ib, seen),
            (TypeKind::Reference(ia, ma), TypeKind::Reference(ib, mb)) => {
                ma == mb && self.same_type_inner(*ia, *ib, seen)
            }
            (TypeKind::Tuple { items: ia }, TypeKind::Tuple { items: ib }) => {
                ia.len() == ib.len()
                    && ia
                        .iter()
                        .zip(ib.iter())
                        .all(|(ta, tb)| self.same_type_inner(*ta, *tb, seen))
            }
            (
                TypeKind::Function {
                    type_params: tpa,
                    params: pa,
                    result: ra,
                    effect: ea,
                },
                TypeKind::Function {
                    type_params: tpb,
                    params: pb,
                    result: rb,
                    effect: eb,
                },
            ) => {
                ea == eb
                    && tpa.len() == tpb.len()
                    && pa.len() == pb.len()
                    && tpa
                        .iter()
                        .zip(tpb.iter())
                        .all(|(ta, tb)| self.same_type_inner(*ta, *tb, seen))
                    && pa
                        .iter()
                        .zip(pb.iter())
                        .all(|(ta, tb)| self.same_type_inner(*ta, *tb, seen))
                    && self.same_type_inner(*ra, *rb, seen)
            }
            (
                TypeKind::Struct {
                    name: na,
                    type_params: tpa,
                    fields: fa,
                    field_names: fna,
                    ..
                },
                TypeKind::Struct {
                    name: nb,
                    type_params: tpb,
                    fields: fb,
                    field_names: fnb,
                    ..
                },
            ) => {
                na == nb
                    && fna == fnb
                    && tpa.len() == tpb.len()
                    && fa.len() == fb.len()
                    && tpa
                        .iter()
                        .zip(tpb.iter())
                        .all(|(ta, tb)| self.same_type_inner(*ta, *tb, seen))
                    && fa
                        .iter()
                        .zip(fb.iter())
                        .all(|(ta, tb)| self.same_type_inner(*ta, *tb, seen))
            }
            (
                TypeKind::Enum {
                    is_linear: la,
                    name: na,
                    type_params: tpa,
                    variants: va,
                    ..
                },
                TypeKind::Enum {
                    is_linear: lb,
                    name: nb,
                    type_params: tpb,
                    variants: vb,
                    ..
                },
            ) => {
                na == nb
                    && la == lb
                    && tpa.len() == tpb.len()
                    && va.len() == vb.len()
                    && tpa
                        .iter()
                        .zip(tpb.iter())
                        .all(|(ta, tb)| self.same_type_inner(*ta, *tb, seen))
                    && va.iter().zip(vb.iter()).all(|(a, b)| {
                        a.name == b.name
                            && match (a.payload, b.payload) {
                                (Some(pa), Some(pb)) => self.same_type_inner(pa, pb, seen),
                                (None, None) => true,
                                _ => false,
                            }
                    })
            }
            (TypeKind::Apply { base: ba, args: aa }, TypeKind::Apply { base: bb, args: ab }) => {
                let bases_match = self
                    .nominal_apply_bases_match(*ba, *bb)
                    .unwrap_or_else(|| self.same_type_inner(*ba, *bb, seen));
                aa.len() == ab.len()
                    && bases_match
                    && aa
                        .iter()
                        .zip(ab.iter())
                        .all(|(ta, tb)| self.same_type_inner(*ta, *tb, seen))
            }
            (TypeKind::Var(va), TypeKind::Var(vb)) => match (va.binding, vb.binding) {
                (Some(ba), Some(bb)) => self.same_type_inner(ba, bb, seen),
                (None, None) => {
                    !self.is_rigid_parameter(ra) && !self.is_rigid_parameter(rb) && va.label == vb.label
                }
                (Some(ba), None) => self.same_type_inner(ba, rb, seen),
                (None, Some(bb)) => self.same_type_inner(ra, bb, seen),
            },
            (TypeKind::Var(va), _) => va
                .binding
                .map(|ba| self.same_type_inner(ba, rb, seen))
                .unwrap_or(false),
            (_, TypeKind::Var(vb)) => vb
                .binding
                .map(|bb| self.same_type_inner(ra, bb, seen))
                .unwrap_or(false),
            _ => false,
        };
        seen.remove(&key);
        result
    }

    pub fn get_ref(&self, id: TypeId) -> &TypeKind {
        &self.arena[id.0]
    }

    pub(crate) fn resolved_kind(&self, id: TypeId) -> &TypeKind {
        self.get_ref(self.resolve_id(id))
    }

    pub fn get(&self, id: TypeId) -> TypeKind {
        self.resolved_kind(id).clone()
    }

    /// 値を返さない式は任意の結果を要求する箇所で使用できる。逆に、通常の
    /// 値に `never` を指定しても、その式の制御フローは変化しない。
    pub(crate) fn unify_expression(
        &mut self,
        actual: TypeId,
        expected: TypeId,
    ) -> Result<TypeId, UnifyError> {
        if self.resolve_id(expected) == self.never() && self.resolve_id(actual) != self.never() {
            return Err(UnifyError::Mismatch);
        }
        self.unify(actual, expected)
    }

    pub fn unify(&mut self, a: TypeId, b: TypeId) -> Result<TypeId, UnifyError> {
        self.unify_inner(a, b, true)
    }

    fn unify_inner(
        &mut self,
        a: TypeId,
        b: TypeId,
        allow_divergence: bool,
    ) -> Result<TypeId, UnifyError> {
        // recursion guard to avoid native stack overflow in pathological cases
        let depth = GLOBAL_UNIFY_DEPTH.fetch_add(1, Ordering::SeqCst) + 1;
        let _guard = UnifyDepthGuard;
        if depth > 5000 {
            return Err(UnifyError::Mismatch);
        }

        let ra = self.resolve_id(a);
        let rb = self.resolve_id(b);
        if ra != a || rb != b {
            return self.unify_inner(ra, rb, allow_divergence);
        }
        if crate::log::is_verbose() {
            type_log!("unify: {:?} with {:?}", self.get(ra), self.get(rb));
        }
        let ra = self.resolve(ra);
        let rb = self.resolve(rb);
        if ra != a || rb != b {
            return self.unify_inner(ra, rb, allow_divergence);
        }
        if ra == rb {
            return Ok(ra);
        }
        if self.apply_arity_mismatch(a) || self.apply_arity_mismatch(b) {
            return Err(UnifyError::Mismatch);
        }
        let ak = self.arena[ra.0].clone();
        let bk = self.arena[rb.0].clone();

        match (ak, bk) {
            (TypeKind::Var(_), TypeKind::Never) if allow_divergence => Ok(a),
            (TypeKind::Never, TypeKind::Var(_)) if allow_divergence => Ok(b),
            (TypeKind::Var(va), TypeKind::Var(vb)) => {
                // Equal ids have already returned. Distinct bound parameters
                // cannot be identified, even when both are spelled `.T`.
                match (self.is_rigid_parameter(ra), self.is_rigid_parameter(rb)) {
                    (true, true) => return Err(UnifyError::Mismatch),
                    (true, false) => {
                        self.bind_var(rb, ra);
                        return Ok(ra);
                    }
                    (false, true) => {
                        self.bind_var(ra, rb);
                        return Ok(rb);
                    }
                    _ => {}
                }
                if let (Some(la), Some(lb)) = (&va.label, &vb.label) {
                    if la != lb && la != "Self" && lb != "Self" {
                        return Err(UnifyError::Mismatch);
                    }
                }
                match (va.label.is_some(), vb.label.is_some()) {
                    (true, false) => {
                        self.bind_var(b, a);
                        Ok(a)
                    }
                    (false, true) => {
                        self.bind_var(a, b);
                        Ok(b)
                    }
                    _ => {
                        self.bind_var(b, a);
                        Ok(a)
                    }
                }
            }
            (TypeKind::Var(va), other) => {
                if self.is_rigid_parameter(ra) || self.occurs_in(ra, rb, &mut BTreeSet::new()) {
                    return Err(UnifyError::Mismatch);
                }
                if let Some(label) = &va.label {
                    if !label_matches(label, &other) {
                        return Err(UnifyError::Mismatch);
                    }
                }
                self.bind_var(ra, rb);
                Ok(rb)
            }
            (other, TypeKind::Var(vb)) => {
                if self.is_rigid_parameter(rb) || self.occurs_in(rb, ra, &mut BTreeSet::new()) {
                    return Err(UnifyError::Mismatch);
                }
                if let Some(label) = &vb.label {
                    if !label_matches(label, &other) {
                        return Err(UnifyError::Mismatch);
                    }
                }
                self.bind_var(rb, ra);
                Ok(ra)
            }
            (TypeKind::Unit, TypeKind::Unit) => Ok(self.unit),
            (TypeKind::I32, TypeKind::I32) => Ok(self.i32_ty),
            (TypeKind::U8, TypeKind::U8) => Ok(self.u8_ty),
            (TypeKind::F32, TypeKind::F32) => Ok(self.f32_ty),
            (TypeKind::Bool, TypeKind::Bool) => Ok(self.bool_ty),
            (TypeKind::Char, TypeKind::Char) => Ok(self.char_ty),
            (TypeKind::Str, TypeKind::Str) => Ok(self.str_ty),
            (TypeKind::Never, _) if allow_divergence => Ok(b),
            (_, TypeKind::Never) if allow_divergence => Ok(a),
            (TypeKind::Named(na), TypeKind::Named(nb)) => {
                if na == nb {
                    Ok(a)
                } else {
                    Err(UnifyError::Mismatch)
                }
            }
            (
                TypeKind::Enum {
                    is_linear: la,
                    name: na,
                    type_params: _,
                    variants: va,
                },
                TypeKind::Enum {
                    is_linear: lb,
                    name: nb,
                    type_params: _,
                    variants: vb,
                },
            ) => {
                if la != lb || na != nb || va.len() != vb.len() {
                    return Err(UnifyError::Mismatch);
                }
                for (a_var, b_var) in va.iter().zip(vb.iter()) {
                    if a_var.name != b_var.name {
                        return Err(UnifyError::Mismatch);
                    }
                    if let (Some(pa), Some(pb)) = (a_var.payload, b_var.payload) {
                        if let Err(e) = self.unify(pa, pb) {
                            if crate::log::is_verbose() {
                                type_log!("unify: variant {} payload mismatch", a_var.name);
                            }
                            return Err(e);
                        }
                    } else if a_var.payload.is_some() || b_var.payload.is_some() {
                        if crate::log::is_verbose() {
                            type_log!("unify: variant {} payload presence mismatch", a_var.name);
                        }
                        return Err(UnifyError::Mismatch);
                    }
                }
                Ok(a)
            }
            (
                TypeKind::Struct {
                    name: na,
                    fields: fa,
                    type_params: _,
                    field_names: _,
                },
                TypeKind::Struct {
                    name: nb,
                    fields: fb,
                    type_params: _,
                    field_names: _,
                },
            ) => {
                if na != nb || fa.len() != fb.len() {
                    return Err(UnifyError::Mismatch);
                }
                for (ta, tb) in fa.iter().zip(fb.iter()) {
                    self.unify(*ta, *tb)?;
                }
                Ok(a)
            }
            (TypeKind::Tuple { items: ta }, TypeKind::Tuple { items: tb }) => {
                if ta.len() != tb.len() {
                    return Err(UnifyError::Mismatch);
                }
                for (xa, xb) in ta.iter().zip(tb.iter()) {
                    self.unify(*xa, *xb)?;
                }
                Ok(a)
            }
            (
                TypeKind::Function {
                    type_params: ta,
                    params: pa,
                    result: ra,
                    effect: ea,
                },
                TypeKind::Function {
                    type_params: tb,
                    params: pb,
                    result: rb,
                    effect: eb,
                },
            ) => {
                if ea != eb || pa.len() != pb.len() || ta.len() != tb.len() {
                    return Err(UnifyError::Mismatch);
                }
                // 関数値の受け渡しでは本体を実行しない。呼び出し規約を保つため、
                // 引数型と結果型の `never` は関数型の一部として照合する。
                for (xa, xb) in ta.iter().zip(tb.iter()) {
                    self.unify_inner(*xa, *xb, false)?;
                }
                for (xa, xb) in pa.iter().zip(pb.iter()) {
                    self.unify_inner(*xa, *xb, false)?;
                }
                self.unify_inner(ra, rb, false)?;
                Ok(self.function(ta.clone(), pa.clone(), ra, ea))
            }
            (TypeKind::Named(na), TypeKind::Enum { name: nb, .. })
            | (TypeKind::Enum { name: na, .. }, TypeKind::Named(nb)) => {
                if na == nb {
                    Ok(a)
                } else {
                    Err(UnifyError::Mismatch)
                }
            }
            (TypeKind::Named(na), TypeKind::Struct { name: nb, .. })
            | (TypeKind::Struct { name: na, .. }, TypeKind::Named(nb)) => {
                if na == nb {
                    Ok(a)
                } else {
                    Err(UnifyError::Mismatch)
                }
            }
            (TypeKind::Box(inner_a), TypeKind::Box(inner_b)) => {
                self.unify(inner_a, inner_b)?;
                Ok(a)
            }
            (TypeKind::Reference(inner_a, mut_a), TypeKind::Reference(inner_b, mut_b)) => {
                if mut_a != mut_b {
                    return Err(UnifyError::Mismatch);
                }
                self.unify(inner_a, inner_b)?;
                Ok(a)
            }
            (TypeKind::Apply { base: ba, args: aa }, TypeKind::Apply { base: bb, args: ab }) => {
                if aa.len() != ab.len() {
                    return Err(UnifyError::Mismatch);
                }
                self.unify_apply_bases(ba, bb)?;
                for (xa, xb) in aa.iter().zip(ab.iter()) {
                    self.unify(*xa, *xb)?;
                }
                Ok(a)
            }
            (
                TypeKind::Enum {
                    name: na,
                    type_params: ta,
                    ..
                },
                TypeKind::Apply { base: bb, args: ab },
            ) => {
                if ta.len() != ab.len() {
                    return Err(UnifyError::Mismatch);
                }
                let resolved_base = self.resolve_id(bb); // Use resolve_id for simple lookup
                match &self.arena[resolved_base.0] {
                    TypeKind::Enum { name: nb, .. } => {
                        if *na != *nb {
                            return Err(UnifyError::Mismatch);
                        }
                    }
                    TypeKind::Named(nb) => {
                        if *na != *nb {
                            return Err(UnifyError::Mismatch);
                        }
                    }
                    _ => return Err(UnifyError::Mismatch),
                }
                if !self.is_nominal_definition_id(ra, NominalApplyKind::Enum, &na) {
                    for (xa, xb) in ta.iter().zip(ab.iter()) {
                        self.unify(*xa, *xb)?;
                    }
                }
                Ok(a)
            }
            (
                TypeKind::Apply { base: ba, args: aa },
                TypeKind::Enum {
                    name: nb,
                    type_params: tb,
                    ..
                },
            ) => {
                if aa.len() != tb.len() {
                    return Err(UnifyError::Mismatch);
                }
                let resolved_base = self.resolve_id(ba);
                match &self.arena[resolved_base.0] {
                    TypeKind::Enum { name: na, .. } => {
                        if *na != *nb {
                            return Err(UnifyError::Mismatch);
                        }
                    }
                    TypeKind::Named(na) => {
                        if *na != *nb {
                            return Err(UnifyError::Mismatch);
                        }
                    }
                    _ => return Err(UnifyError::Mismatch),
                }
                if !self.is_nominal_definition_id(rb, NominalApplyKind::Enum, &nb) {
                    for (xa, xb) in aa.iter().zip(tb.iter()) {
                        self.unify(*xa, *xb)?;
                    }
                }
                Ok(a)
            }
            (
                TypeKind::Struct {
                    name: na,
                    type_params: ta,
                    ..
                },
                TypeKind::Apply { base: bb, args: ab },
            ) => {
                if ta.len() != ab.len() {
                    return Err(UnifyError::Mismatch);
                }
                let resolved_base = self.resolve_id(bb);
                match &self.arena[resolved_base.0] {
                    TypeKind::Struct { name: nb, .. } => {
                        if *na != *nb {
                            return Err(UnifyError::Mismatch);
                        }
                    }
                    TypeKind::Named(nb) => {
                        if *na != *nb {
                            return Err(UnifyError::Mismatch);
                        }
                    }
                    _ => return Err(UnifyError::Mismatch),
                }
                if !self.is_nominal_definition_id(ra, NominalApplyKind::Struct, &na) {
                    for (xa, xb) in ta.iter().zip(ab.iter()) {
                        self.unify(*xa, *xb)?;
                    }
                }
                Ok(a)
            }
            (
                TypeKind::Apply { base: ba, args: aa },
                TypeKind::Struct {
                    name: nb,
                    type_params: tb,
                    ..
                },
            ) => {
                if aa.len() != tb.len() {
                    return Err(UnifyError::Mismatch);
                }
                let resolved_base = self.resolve_id(ba);
                match &self.arena[resolved_base.0] {
                    TypeKind::Struct { name: na, .. } => {
                        if *na != *nb {
                            return Err(UnifyError::Mismatch);
                        }
                    }
                    TypeKind::Named(na) => {
                        if *na != *nb {
                            return Err(UnifyError::Mismatch);
                        }
                    }
                    _ => return Err(UnifyError::Mismatch),
                }
                if !self.is_nominal_definition_id(rb, NominalApplyKind::Struct, &nb) {
                    for (xa, xb) in aa.iter().zip(tb.iter()) {
                        self.unify(*xa, *xb)?;
                    }
                }
                Ok(a)
            }
            _ => Err(UnifyError::Mismatch),
        }
    }

    /// 型変数は既存の型を参照する。名義型の定義と分岐内の具体型に
    /// 同じ TypeId を保ち、ロールバック時は束縛だけを復元する。
    fn bind_var(&mut self, var: TypeId, target: TypeId) {
        let target = self.resolve_id(target);
        if target == var {
            return;
        }
        self.record_arena_update(var);
        if let TypeKind::Var(tv) = &mut self.arena[var.0] {
            tv.binding = Some(target);
        }
    }

    pub fn apply(&mut self, base: TypeId, args: Vec<TypeId>) -> TypeId {
        let id = TypeId(self.arena.len());
        self.arena.push(TypeKind::Apply { base, args });
        id
    }

    pub fn reference(&mut self, inner: TypeId, is_mut: bool) -> TypeId {
        let id = TypeId(self.arena.len());
        self.arena.push(TypeKind::Reference(inner, is_mut));
        id
    }

    pub fn box_ty(&mut self, inner: TypeId) -> TypeId {
        let id = TypeId(self.arena.len());
        self.arena.push(TypeKind::Box(inner));
        id
    }

    pub fn substitute(
        &mut self,
        ty: TypeId,
        mapping: &alloc::collections::BTreeMap<TypeId, TypeId>,
    ) -> TypeId {
        self.substitute_inner(ty, mapping, &mut BTreeMap::new())
    }

    fn substitute_inner(
        &mut self,
        ty: TypeId,
        mapping: &alloc::collections::BTreeMap<TypeId, TypeId>,
        memo: &mut BTreeMap<TypeId, TypeId>,
    ) -> TypeId {
        if let Some(target) = mapping.get(&ty) {
            return *target;
        }
        let resolved = self.resolve_id(ty);
        if resolved != ty {
            if let Some(target) = mapping.get(&resolved) {
                return *target;
            }
        }
        let ty = resolved;
        if let Some(&previous) = memo.get(&ty) {
            return previous;
        }
        let mut kind = match self.get_ref(ty) {
            TypeKind::Unit
            | TypeKind::I32
            | TypeKind::U8
            | TypeKind::F32
            | TypeKind::Bool
            | TypeKind::Char
            | TypeKind::Str
            | TypeKind::Never
            | TypeKind::Named(_)
            | TypeKind::Var(_) => return ty,
            kind => kind.clone(),
        };

        // 再帰辺には元の ID を用い、共有された子の置換が完了した後は置換先を再利用する。
        // 型の複製に含まれる配列をそのまま使い、型 ID 以外の情報を保持する。
        memo.insert(ty, ty);
        let mut changed = false;
        let mut replace = |slot: &mut TypeId| {
            let next = self.substitute_inner(*slot, mapping, memo);
            changed |= next != *slot;
            *slot = next;
        };
        match &mut kind {
            TypeKind::Enum {
                type_params,
                variants,
                ..
            } => {
                for param in type_params {
                    replace(param);
                }
                for variant in variants {
                    if let Some(payload) = &mut variant.payload {
                        replace(payload);
                    }
                }
            }
            TypeKind::Struct {
                type_params,
                fields,
                ..
            } => {
                for slot in type_params.iter_mut().chain(fields) {
                    replace(slot);
                }
            }
            TypeKind::Tuple { items } => {
                for item in items {
                    replace(item);
                }
            }
            TypeKind::Function {
                type_params,
                params,
                result,
                ..
            } => {
                for slot in type_params.iter_mut().chain(params) {
                    replace(slot);
                }
                replace(result);
            }
            TypeKind::Apply { base, args } => {
                for arg in args {
                    replace(arg);
                }
                // 名義型の適用では定義元の ID を保持する。
                let next = self
                    .nominal_apply_base(*base)
                    .map(|(_, _, _, base_id)| base_id)
                    .unwrap_or_else(|| self.substitute_inner(*base, mapping, memo));
                changed |= next != *base;
                *base = next;
            }
            TypeKind::Box(inner) | TypeKind::Reference(inner, _) => replace(inner),
            _ => unreachable!(),
        }
        if !changed {
            return ty;
        }
        let substituted = self.store(kind);
        memo.insert(ty, substituted);
        substituted
    }

    pub fn resolve(&mut self, ty: TypeId) -> TypeId {
        match self.resolved_kind(ty) {
            TypeKind::Named(name) => {
                if let Some(actual) = self.named.get(name).copied() {
                    if actual == ty {
                        return ty;
                    }
                    return self.resolve(actual);
                }
                ty
            }
            _ => ty,
        }
    }

    pub fn instantiate(
        &mut self,
        ty: TypeId,
    ) -> (
        TypeId,
        Vec<TypeId>,
        alloc::collections::BTreeMap<TypeId, TypeId>,
    ) {
        let ty = self.resolve_id(ty);
        let (mut fresh_args, mut params, result, effect) = match self.resolved_kind(ty) {
            TypeKind::Function {
                type_params,
                params,
                result,
                effect,
            } if !type_params.is_empty() => (type_params.clone(), params.clone(), *result, *effect),
            _ => return (ty, Vec::new(), BTreeMap::new()),
        };
        let mut mapping = BTreeMap::new();
        for tp in &mut fresh_args {
            let fresh = self.fresh_var(None);
            if let TypeKind::Var(tv) = self.resolved_kind(self.resolve_id(*tp)) {
                self.set_var_capabilities(fresh, tv.copy_cap, tv.clone_cap, tv.drop_cap);
            }
            mapping.insert(*tp, fresh);
            *tp = fresh;
        }
        for param in &mut params {
            *param = self.substitute(*param, &mapping);
        }
        let result = self.substitute(result, &mapping);
        (
            self.function(Vec::new(), params, result, effect),
            fresh_args,
            mapping,
        )
    }

    pub fn type_to_string(&self, ty: TypeId) -> String {
        let mut out = String::new();
        self.append_type_string(&mut out, ty);
        out
    }

    /// 型をシンボル名や診断と同じバッファに出力する。名義型は名前と型引数だけを参照する。
    pub(crate) fn append_type_string(&self, out: &mut String, ty: TypeId) {
        self.append_type_string_inner(out, ty, &mut BTreeSet::new());
    }

    fn append_type_list(&self, out: &mut String, items: &[TypeId], seen: &mut BTreeSet<TypeId>) {
        for (index, &item) in items.iter().enumerate() {
            if index > 0 {
                out.push('_');
            }
            self.append_type_string_inner(out, item, seen);
        }
    }

    fn append_type_string_inner(&self, out: &mut String, ty: TypeId, seen: &mut BTreeSet<TypeId>) {
        let ty = self.resolve_id(ty);
        let kind = self.resolved_kind(ty);
        // 子を展開する間だけ経路を記録する。同じ型を兄弟要素に再利用しても循環にはならない。
        let nested = match kind {
            TypeKind::Enum { type_params, .. } | TypeKind::Struct { type_params, .. } => {
                !type_params.is_empty()
            }
            TypeKind::Tuple { .. }
            | TypeKind::Function { .. }
            | TypeKind::Apply { .. }
            | TypeKind::Box(_)
            | TypeKind::Reference(..) => true,
            _ => false,
        };
        if nested && !seen.insert(ty) {
            if crate::log::is_verbose() {
                type_log!("CYCLE DETECTED in type_to_string: {:?}", ty);
            }
            out.push_str("cycle");
            return;
        }
        match kind {
            TypeKind::Unit => out.push_str("unit"),
            TypeKind::I32 => out.push_str("i32"),
            TypeKind::U8 => out.push_str("u8"),
            TypeKind::F32 => out.push_str("f32"),
            TypeKind::Bool => out.push_str("bool"),
            TypeKind::Char => out.push_str("char"),
            TypeKind::Str => out.push_str("str"),
            TypeKind::Never => out.push_str("never"),
            TypeKind::Named(name) => out.push_str(name),
            TypeKind::Enum { name, type_params, .. } | TypeKind::Struct { name, type_params, .. } => {
                out.push_str(name);
                if !type_params.is_empty() {
                    out.push('_');
                    self.append_type_list(out, type_params, seen);
                }
            }
            TypeKind::Tuple { items } => {
                out.push_str("tuple_");
                self.append_type_list(out, items, seen);
            }
            TypeKind::Function {
                type_params,
                params,
                result,
                effect,
            } => {
                out.push_str("fn");
                if !type_params.is_empty() {
                    let _ = write!(out, "_gen_{}", type_params.len());
                }
                out.push_str("__");
                if params.is_empty() {
                    out.push_str("void");
                } else {
                    self.append_type_list(out, params, seen);
                }
                out.push_str("__");
                self.append_type_string_inner(out, *result, seen);
                out.push_str(match effect {
                    Effect::Pure => "__pure",
                    Effect::Impure => "__imp",
                });
            }
            TypeKind::Var(tv) => match &tv.label {
                Some(label) => out.push_str(label),
                None => {
                    let _ = write!(out, "var_{}", ty.0);
                }
            },
            TypeKind::Apply { base, args } => {
                self.append_type_string_inner(out, *base, seen);
                out.push('_');
                self.append_type_list(out, args, seen);
            }
            TypeKind::Box(inner) => {
                out.push_str("box_");
                self.append_type_string_inner(out, *inner, seen);
            }
            TypeKind::Reference(inner, is_mut) => {
                out.push_str(if *is_mut { "ref_mut_" } else { "ref_" });
                self.append_type_string_inner(out, *inner, seen);
            }
        }
        if nested {
            seen.remove(&ty);
        }
    }

    fn store(&mut self, kind: TypeKind) -> TypeId {
        let id = TypeId(self.arena.len());
        self.arena.push(kind);
        id
    }

    fn apply_arity_mismatch(&self, ty: TypeId) -> bool {
        match self.resolved_kind(ty) {
            TypeKind::Apply { base, args } => match self.resolved_kind(*base) {
                TypeKind::Enum { type_params, .. }
                | TypeKind::Struct { type_params, .. }
                | TypeKind::Function { type_params, .. } => type_params.len() != args.len(),
                _ => false,
            },
            _ => false,
        }
    }

    fn occurs_in(&self, var: TypeId, ty: TypeId, seen: &mut BTreeSet<TypeId>) -> bool {
        let ty = self.resolve_id(ty);
        if ty == var {
            return true;
        }
        match self.resolved_kind(ty) {
            TypeKind::Unit
            | TypeKind::I32
            | TypeKind::U8
            | TypeKind::F32
            | TypeKind::Bool
            | TypeKind::Char
            | TypeKind::Str
            | TypeKind::Never
            | TypeKind::Named(_) => false,
            _ if !seen.insert(ty) => false,
            TypeKind::Var(tv) => {
                if let Some(b) = tv.binding {
                    self.occurs_in(var, b, seen)
                } else {
                    false
                }
            }
            TypeKind::Enum {
                type_params,
                variants,
                ..
            } => {
                for &tp in type_params {
                    if self.occurs_in(var, tp, seen) {
                        return true;
                    }
                }
                for v in variants {
                    if let Some(p) = v.payload {
                        if self.occurs_in(var, p, seen) {
                            return true;
                        }
                    }
                }
                false
            }
            TypeKind::Struct {
                type_params,
                fields,
                ..
            } => {
                for &tp in type_params {
                    if self.occurs_in(var, tp, seen) {
                        return true;
                    }
                }
                for &f in fields {
                    if self.occurs_in(var, f, seen) {
                        return true;
                    }
                }
                false
            }
            TypeKind::Tuple { items } => {
                for &item in items {
                    if self.occurs_in(var, item, seen) {
                        return true;
                    }
                }
                false
            }
            TypeKind::Function {
                type_params,
                params,
                result,
                ..
            } => {
                for &tp in type_params {
                    if self.occurs_in(var, tp, seen) {
                        return true;
                    }
                }
                for &p in params {
                    if self.occurs_in(var, p, seen) {
                        return true;
                    }
                }
                self.occurs_in(var, *result, seen)
            }
            TypeKind::Apply { base, args } => {
                if self.occurs_in(var, *base, seen) {
                    return true;
                }
                for &a in args {
                    if self.occurs_in(var, a, seen) {
                        return true;
                    }
                }
                false
            }
            TypeKind::Box(inner) => self.occurs_in(var, *inner, seen),
            TypeKind::Reference(inner, _) => self.occurs_in(var, *inner, seen),
        }
    }
}

struct NominalDefinitionHasher {
    state: u64,
}

impl NominalDefinitionHasher {
    fn new(namespace: &str) -> Self {
        let mut hasher = Self {
            state: 0xcbf29ce484222325,
        };
        hasher.write_str(namespace);
        hasher
    }

    fn write_str(&mut self, value: &str) {
        self.write_usize(value.len());
        for byte in value.as_bytes() {
            self.write_u8(*byte);
        }
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    fn write_u64(&mut self, value: u64) {
        for byte in value.to_le_bytes() {
            self.write_u8(byte);
        }
    }

    fn write_bool(&mut self, value: bool) {
        self.write_u8(u8::from(value));
    }

    fn write_u8(&mut self, value: u8) {
        self.state ^= u64::from(value);
        self.state = self.state.wrapping_mul(0x100000001b3);
    }

    fn finish(self) -> u64 {
        self.state
    }
}

fn stable_text_component(text: &str) -> String {
    format!("{}:{text}", text.len())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnifyError {
    Mismatch,
}

#[cfg(test)]
mod type_binding_tests {
    use super::{EnumVariantInfo, TypeCtx, TypeKind};
    use alloc::vec;

    #[test]
    fn a_recursive_field_does_not_hide_an_unbound_sibling() {
        let mut types = TypeCtx::new();
        let frame = types.register_named("Frame".into(), TypeKind::Named("Frame".into()));
        let parent = types.reference(frame, false);
        let link = types.register_named(
            "Link".into(),
            TypeKind::Enum {
                is_linear: false,
                name: "Link".into(),
                type_params: vec![],
                variants: vec![EnumVariantInfo {
                    name: "Parent".into(),
                    payload: Some(parent),
                }],
            },
        );
        let value = types.fresh_var(None);
        types.register_named(
            "Frame".into(),
            TypeKind::Struct {
                name: "Frame".into(),
                type_params: vec![],
                fields: vec![link, value],
                field_names: vec!["parent".into(), "value".into()],
            },
        );

        assert!(types.type_has_unbound_var(frame));
        let before = types.snapshot_type_var_bindings(frame);
        assert_eq!(before.len(), 1);
        assert_eq!(before[&value], None);

        let int = types.i32();
        types.unify(value, int).unwrap();
        assert!(!types.type_has_unbound_var(parent));
        assert_eq!(types.snapshot_type_var_bindings(frame)[&value], Some(int));

        types.restore_type_var_bindings(&before);
        assert!(types.type_has_unbound_var(link));
    }

    #[test]
    fn codegen_checks_recursive_type_arguments_and_remaining_fields() {
        let mut types = TypeCtx::new();
        let frame = types.register_named("Frame".into(), TypeKind::Named("Frame".into()));
        let parent = types.reference(frame, false);
        let parameter = types.fresh_var(None);
        let link = types.register_named(
            "Link".into(),
            TypeKind::Enum {
                is_linear: false,
                name: "Link".into(),
                type_params: vec![parameter],
                variants: vec![EnumVariantInfo {
                    name: "Parent".into(),
                    payload: Some(parameter),
                }],
            },
        );
        let applied = types.apply(link, vec![parent]);
        let value = types.fresh_var(None);
        types.register_named(
            "Frame".into(),
            TypeKind::Struct {
                name: "Frame".into(),
                type_params: vec![],
                fields: vec![applied, value],
                field_names: vec!["parent".into(), "value".into()],
            },
        );

        assert!(types.codegen_type_has_unbound_var(parent));
        let int = types.i32();
        types.unify(value, int).unwrap();
        assert!(!types.codegen_type_has_unbound_var(parent));
        assert!(types.codegen_type_has_unbound_var(link));
        assert!(types.type_has_unbound_var(parent));

        let arg = types.fresh_var(None);
        let pending = types.apply(link, vec![arg]);
        assert!(types.codegen_type_has_unbound_var(pending));
        let unknown = types.apply(arg, vec![int]);
        assert!(types.codegen_type_has_unbound_var(unknown));
    }

    #[test]
    fn nested_references_do_not_consume_the_host_call_stack() {
        let mut types = TypeCtx::new();
        let mut ty = types.i32();
        for _ in 0..8192 {
            ty = types.reference(ty, false);
        }
        assert!(!types.type_has_unbound_var(ty));
        assert!(!types.codegen_type_has_unbound_var(ty));
        assert!(types.snapshot_type_var_bindings(ty).is_empty());
    }
}

#[cfg(test)]
mod substitution_tests {
    use super::{EnumVariantInfo, TypeCtx, TypeKind};
    use crate::ast::Effect;
    use alloc::collections::BTreeMap;
    use alloc::vec;

    #[test]
    fn recursive_nominal_substitution_preserves_sharing_and_metadata() {
        let mut types = TypeCtx::new();
        let param = types.fresh_var(Some("T".into()));
        let borrowed = types.reference(param, true);
        let node = types.register_named("Node".into(), TypeKind::Named("Node".into()));
        let next = types.box_ty(node);
        types.register_named(
            "Node".into(),
            TypeKind::Enum {
                name: "Node".into(),
                is_linear: true,
                type_params: vec![param],
                variants: vec![
                    EnumVariantInfo { name: "End".into(), payload: None },
                    EnumVariantInfo { name: "Value".into(), payload: Some(borrowed) },
                    EnumVariantInfo { name: "Next".into(), payload: Some(next) },
                ],
            },
        );
        let pair = types.register_named(
            "Pair".into(),
            TypeKind::Struct {
                name: "Pair".into(),
                type_params: vec![param],
                fields: vec![node, node, borrowed],
                field_names: vec!["left".into(), "right".into(), "value".into()],
            },
        );
        let int = types.i32();
        let before = types.clone();
        let checkpoint = types.checkpoint();
        let result = types.substitute(pair, &BTreeMap::from([(param, int)]));
        let TypeKind::Struct { name, type_params, fields, field_names } = types.get_ref(result) else {
            panic!("expected a struct");
        };
        assert_eq!(name, "Pair");
        assert_eq!(type_params, &[int]);
        assert!(field_names.iter().map(|s| s.as_str()).eq(["left", "right", "value"]));
        assert_eq!(fields[0], fields[1]);
        assert_ne!(fields[0], node);
        assert_eq!(types.get_ref(fields[2]), &TypeKind::Reference(int, true));
        let TypeKind::Enum { name, is_linear, type_params, variants } = types.get_ref(fields[0]) else {
            panic!("expected an enum");
        };
        assert_eq!(name, "Node");
        assert!(*is_linear);
        assert_eq!(type_params, &[int]);
        assert!(variants.iter().map(|v| v.name.as_str()).eq(["End", "Value", "Next"]));
        assert_eq!(variants[0].payload, None);
        assert_eq!(variants[1].payload, Some(fields[2]));
        assert_eq!(variants[2].payload, Some(next));
        types.rollback(checkpoint);
        assert!(types.same_codegen_types(&before));
    }

    #[test]
    fn nominal_application_preserves_the_base_and_checks_arity_and_occurrence() {
        let mut types = TypeCtx::new();
        let param = types.fresh_var(None);
        let record = types.register_named(
            "Record".into(),
            TypeKind::Struct {
                name: "Record".into(),
                type_params: vec![param],
                fields: vec![param],
                field_names: vec!["value".into()],
            },
        );
        let alias = types.store(TypeKind::Named("Record".into()));
        assert_eq!(types.resolve(alias), record);
        let application = types.apply(alias, vec![param]);
        let mapping = BTreeMap::from([(param, types.u8()), (record, types.i32())]);
        let resolved = types.substitute(application, &mapping);
        assert_eq!(
            types.get_ref(resolved),
            &TypeKind::Apply { base: record, args: vec![types.u8()] },
        );
        let missing = types.apply(record, vec![]);
        let hole = types.fresh_var(None);
        assert!(types.unify(hole, missing).is_err());
        let boxed = types.box_ty(hole);
        let tuple = types.tuple(vec![resolved, boxed]);
        let recursive = types.function(vec![], vec![resolved], tuple, Effect::Pure);
        assert!(types.unify(hole, recursive).is_err());
        assert_eq!(types.resolve_id(hole), hole);
        types.unify(hole, resolved).unwrap();
        assert_eq!(types.resolve_id(hole), resolved);
    }

    #[test]
    fn instantiation_preserves_constraints_argument_order_and_distinct_fresh_variables() {
        let mut types = TypeCtx::new();
        let first = types.fresh_var(Some("A".into()));
        let second = types.fresh_var(Some("B".into()));
        types.set_var_capabilities(first, true, true, false);
        types.set_var_capabilities(second, false, false, true);
        let callback = types.function(vec![], vec![second], first, Effect::Pure);
        let generic = types.function(
            vec![first, second],
            vec![callback, second],
            first,
            Effect::Impure,
        );
        let (instance, args, mapping) = types.instantiate(generic);
        assert_eq!(args, [mapping[&first], mapping[&second]]);
        assert_ne!(args[0], args[1]);
        let TypeKind::Var(a) = types.get_ref(args[0]) else { panic!("expected A") };
        let TypeKind::Var(b) = types.get_ref(args[1]) else { panic!("expected B") };
        assert!(a.copy_cap && a.clone_cap && !a.drop_cap);
        assert!(!b.copy_cap && !b.clone_cap && b.drop_cap);
        let TypeKind::Function { type_params, params, result, effect } = types.get_ref(instance) else {
            panic!("expected a function");
        };
        assert!(type_params.is_empty());
        assert_eq!(params[1], args[1]);
        assert_eq!(*result, args[0]);
        assert_eq!(*effect, Effect::Impure);
        assert_eq!(
            types.get_ref(params[0]),
            &TypeKind::Function {
                type_params: vec![],
                params: vec![args[1]],
                result: args[0],
                effect: Effect::Pure,
            },
        );
        assert_eq!(types.instantiate(instance), (instance, vec![], BTreeMap::new()));
        let (_, another, _) = types.instantiate(generic);
        assert!(another.iter().all(|arg| !args.contains(arg)));
    }
}

#[cfg(test)]
mod codegen_type_tests {
    use super::{NominalStableTypeIdentity, NominalStableTypeKind, TypeCtx, TypeKind};
    use crate::ast::Effect;
    use crate::layout::storage_size_bytes;
    use crate::source_map::CompilerMemoryType;
    use alloc::vec;

    #[track_caller]
    fn assert_invalidated(previous: &TypeCtx, change: impl FnOnce(&mut TypeCtx)) {
        let mut current = previous.clone();
        change(&mut current);
        assert!(!current.same_codegen_types(previous));
        assert!(!previous.same_codegen_types(&current));
    }

    #[test]
    fn slot_order_field_order_and_function_effect_must_match() {
        let mut types = TypeCtx::new();
        let byte = types.u8();
        let int = types.i32();
        let pair = types.tuple(vec![byte, int]);
        let other = types.tuple(vec![int, byte]);
        let function = types.function(vec![], vec![pair], int, Effect::Pure);
        assert!(types.same_codegen_types(&types.clone()));
        assert_eq!(
            storage_size_bytes(&types, pair),
            storage_size_bytes(&types, other)
        );

        assert_invalidated(&types, |ctx| ctx.arena.swap(pair.0, other.0));
        assert_invalidated(&types, |ctx| {
            ctx.arena[pair.0] = ctx.arena[other.0].clone();
        });
        assert_invalidated(&types, |ctx| {
            let TypeKind::Function { effect, .. } = &mut ctx.arena[function.0] else {
                unreachable!()
            };
            *effect = Effect::Impure;
        });
        assert_invalidated(&types, |ctx| {
            ctx.fresh_var(None);
        });
    }

    #[test]
    fn equal_arena_alone_does_not_identify_names_or_capabilities() {
        let mut types = TypeCtx::new();
        let param = types.fresh_var(None);
        let record = register_record(&mut types, "Record", "a.nepl");
        assert!(types.same_codegen_types(&types.clone()));
        assert_invalidated(&types, |ctx| ctx.i32_ty = ctx.u8());
        assert_invalidated(&types, |ctx| ctx.rigid_parameters.push(param));
        assert_invalidated(&types, |ctx| {
            ctx.named.remove("Record");
        });
        assert_invalidated(&types, |ctx| {
            let identity = ctx.nominal_identities.get_mut(&record).unwrap();
            identity.source_path = "b.nepl".into();
        });
        assert_invalidated(&types, |ctx| ctx.register_copy_impl_target(record));
        assert_invalidated(&types, |ctx| ctx.register_clone_impl_target(record));
        assert_invalidated(&types, |ctx| ctx.register_drop_impl_target(record));
        assert_invalidated(&types, |ctx| ctx.set_copy_trait_enabled(true));
        assert_invalidated(&types, |ctx| {
            ctx.mark_compiler_memory_type(record, CompilerMemoryType::OwnerToken);
        });
    }

    fn register_record(types: &mut TypeCtx, name: &str, path: &str) -> super::TypeId {
        types.register_named_with_stable_identity(
            name.into(),
            TypeKind::Struct {
                name: name.into(),
                type_params: vec![],
                fields: vec![types.i32()],
                field_names: vec!["value".into()],
            },
            NominalStableTypeIdentity::new(
                NominalStableTypeKind::Struct,
                path.into(),
                name.into(),
                0,
                7,
            ),
        )
    }

    #[test]
    fn outer_rollback_restores_nominal_identities_after_inner_commit() {
        let mut types = TypeCtx::new();
        let existing = register_record(&mut types, "Existing", "original.nepl");
        let before = types.clone();
        let outer = types.checkpoint();
        assert_eq!(
            register_record(&mut types, "Existing", "first.nepl"),
            existing
        );
        let inner = types.checkpoint();
        register_record(&mut types, "Existing", "second.nepl");
        let added = register_record(&mut types, "Added", "second.nepl");
        types.commit(inner);
        assert_eq!(
            types.nominal_stable_identity(existing).unwrap().source_path(),
            "second.nepl"
        );
        assert_eq!(types.lookup_named("Added"), Some(added));

        types.rollback(outer);
        assert!(types.same_codegen_types(&before));
        let reused = types.fresh_var(None);
        assert_eq!(reused, added);
        assert_eq!(types.nominal_stable_identity(reused), None);
    }

    #[test]
    fn inner_rollback_restores_placeholder_and_outer_nominal_definition() {
        let mut types = TypeCtx::new();
        let outer = types.checkpoint();
        let kept = register_record(&mut types, "Kept", "outer.nepl");
        let pending = types.register_named("Pending".into(), TypeKind::Named("Pending".into()));
        let before = types.clone();
        let inner = types.checkpoint();
        register_record(&mut types, "Kept", "inner.nepl");
        assert_eq!(register_record(&mut types, "Pending", "inner.nepl"), pending);
        assert!(types.nominal_stable_identity(pending).is_some());
        types.rollback(inner);
        types.commit(outer);

        assert!(types.same_codegen_types(&before));
        assert_eq!(types.nominal_stable_identity(pending), None);
        assert_eq!(
            types.nominal_stable_identity(kept).unwrap().source_path(),
            "outer.nepl"
        );
    }

    #[test]
    fn type_names_preserve_generic_arguments_effects_and_shared_subtrees() {
        let mut types = TypeCtx::new();
        let param = types.fresh_var(Some("T".into()));
        let record = register_record(&mut types, "Record", "test.nepl");
        let option = types.register_named(
            "Option".into(),
            TypeKind::Enum {
                is_linear: false,
                name: "Option".into(),
                type_params: vec![param],
                variants: vec![super::EnumVariantInfo {
                    name: "Some".into(),
                    payload: Some(param),
                }],
            },
        );
        let applied = types.apply(option, vec![record]);
        let value = types.box_ty(applied);
        let pair = types.tuple(vec![value, value]);
        let target = types.reference(pair, true);
        let get = types.function(vec![], vec![], types.i32(), Effect::Pure);
        let callback = types.function(vec![param], vec![target, get], param, Effect::Impure);
        let mut name = alloc::string::String::from("run__");
        types.append_type_string(&mut name, callback);
        assert_eq!(
            name,
            concat!(
                "run__fn_gen_1__ref_mut_tuple_box_Option_T_Record_box_Option_T_Record_",
                "fn__void__i32__pure__T__imp"
            )
        );
        assert_eq!(types.type_to_string(callback), &name["run__".len()..]);
    }

    #[test]
    fn type_names_detect_cycles_without_leaking_between_arguments() {
        let mut types = TypeCtx::new();
        let recursive = types.fresh_var(None);
        assert_eq!(
            types.type_to_string(recursive),
            alloc::format!("var_{}", recursive.0)
        );
        types.arena[recursive.0] = TypeKind::Reference(recursive, false);
        let pair = types.tuple(vec![recursive, recursive]);
        assert_eq!(types.type_to_string(pair), "tuple_ref_cycle_ref_cycle");
    }

    #[test]
    fn current_bindings_matter_independently_of_caches_and_undo_history() {
        let mut types = TypeCtx::new();
        let var = types.fresh_var(None);
        let int = types.i32();
        let checkpoint = types.checkpoint();
        types.unify(var, int).unwrap();
        let current = types.clone();
        assert!(!types.undo_log.is_empty());
        assert!(current.undo_log.is_empty());

        types.with_resource_type_cache(|cached| {
            assert_eq!(cached.is_copy(int), current.is_copy(int));
            assert_eq!(storage_size_bytes(cached, int), 4);
            assert!(cached.same_codegen_types(&current));
            assert!(current.same_codegen_types(cached));
        });
        types.rollback(checkpoint);
        assert!(!types.same_codegen_types(&current));
    }
}

#[cfg(test)]
mod copy_cache_tests {
    use super::TypeCtx;

    #[test]
    fn storage_sizes_share_only_closed_queries_within_one_check() {
        use crate::layout::{storage_size_bytes, storage_size_bytes_mapped};
        use alloc::collections::BTreeMap;
        use alloc::vec;
        let mut types = TypeCtx::new();
        let hole = types.fresh_var(None);
        let byte = types.u8();
        let int = types.i32();
        let pair = types.tuple(vec![byte, hole]);
        types.with_resource_type_cache(|fixed| {
            assert_eq!(storage_size_bytes(fixed, pair), 5);
            assert_eq!(fixed.storage_size_for_fixed_type(pair, || panic!("recomputed")), 5);
            for (target, size) in [(byte, 2), (int, 5), (byte, 2)] {
                let substitution = BTreeMap::from([(hole, target)]);
                assert_eq!(storage_size_bytes_mapped(fixed, pair, &substitution), size);
            }
            assert_eq!(storage_size_bytes(fixed, pair), 5);
            assert!(fixed.clone().storage_size_cache.is_empty());
        });
        assert!(types.storage_size_cache.is_empty());
        types.unify(hole, byte).unwrap();
        assert_eq!(storage_size_bytes(&types, pair), 2);
        types.with_resource_type_cache(|fixed| {
            assert_eq!(storage_size_bytes(fixed, pair), 2);
        });
    }

    #[test]
    fn copy_checks_use_the_current_bindings_and_impls_only() {
        let mut types = TypeCtx::new();
        types.set_copy_trait_enabled(true);
        let int = types.i32();
        let value = types.fresh_var(None);
        let checkpoint = types.checkpoint();
        types.unify(value, int).unwrap();
        types.register_copy_impl_target(int);
        types.with_resource_type_cache(|fixed| {
            assert!(fixed.is_copy(value));
            assert!(fixed.is_copy(value));
            assert!(fixed.clone().copy_cache.is_empty());
        });
        assert!(types.copy_cache.is_empty());
        types.rollback(checkpoint);
        types.with_resource_type_cache(|fixed| {
            assert!(!fixed.is_copy(value));
            assert!(!fixed.is_copy(int));
        });
    }

    #[test]
    fn a_recursive_copy_bound_cannot_prove_its_own_premise() {
        let mut types = TypeCtx::new();
        types.set_copy_trait_enabled(true);
        let var = types.fresh_var(None);
        types.set_var_capabilities(var, true, false, false);
        types.register_copy_impl_target(var);
        let int = types.i32();
        types.with_resource_type_cache(|fixed| {
            assert!(!fixed.is_copy(int));
            assert!(!fixed.is_copy(int));
        });
        types.register_copy_impl_target(int);
        assert!(types.is_copy(int));
    }
}

fn label_matches(label: &str, ty: &TypeKind) -> bool {
    match ty {
        TypeKind::Var(tv) => tv.label.as_ref().map(|l| l == label).unwrap_or(true),
        _ => true,
    }
}
