extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::source_map::{SourceCapabilities, SourceMap};
use crate::span::{FileId, Span};
use crate::types::TypeCtx;

use super::super::model::{
    ResourceFunction, ResourceMatchArm, ResourceModule, ResourceOp, ResourceTerminator,
};
use super::candidate_key::{
    ResourceSummaryCacheNamespaceHash, ResourceSummaryDependencyClosureHash,
    ResourceSummarySourceCapabilityPolicyHash,
};
use super::dependency_hash::ResourceSummaryDependencyClosureHashReject;
use super::stable_hash::ResourceSummaryStableHasher;

/// Resource summary value cache の compile-local 入力 context。
///
/// Resource IR は `SourceMap` を直接所有しないため、compiler pipeline 側で source map
/// から `FileId -> source capability policy hash` を作り、この context だけを Resource
/// initialized check へ渡す。これにより、Resource summary value key は実際の namespace
/// と source policy だけを使い、未計算値を `0` などの sentinel で代用しない。
#[derive(Debug, Clone)]
pub struct ResourceSummaryValueCacheContext {
    namespace_hash: u64,
    pub(in crate::resource) bundled: Vec<Option<crate::resource::ResourceCheckDeferred>>,
    source_policy_hashes: Vec<(FileId, u64)>,
    source_policy_files: Vec<ResourceSummarySourcePolicyFile>,
    function_source_policy_cache: RefCell<
        BTreeMap<
            ResourceSummaryFunctionSourcePolicyCacheKey,
            Option<ResourceSummarySourceCapabilityPolicyHash>,
        >,
    >,
    dependency_closure_base_hash_cache: RefCell<
        BTreeMap<
            ResourceSummaryDependencyClosureBaseCacheKey,
            Result<
                ResourceSummaryDependencyClosureHash,
                ResourceSummaryDependencyClosureHashReject,
            >,
        >,
    >,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ResourceSummarySourcePolicyFile {
    file_id: FileId,
    canonical_path: String,
    source: String,
    capabilities: SourceCapabilities,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SourcePolicyFileRange {
    file_id: FileId,
    start: u32,
    end: u32,
}

/// Resource static check 中だけ有効な dependency closure base hash の memo key。
///
/// dependency closure hash は summary kind ごとの tag を除くと、同じ module / dependency
/// graph / function index では同じ body・source policy・type boundary を走査する。
/// この key は compile-local table なので、永続 artifact には保存しない in-memory pointer
/// identity を使って「同じ ResourceModule と同じ dependency graph の問い合わせ」を区別する。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ResourceSummaryDependencyClosureBaseCacheKey {
    type_ctx_ptr: usize,
    module_functions_ptr: usize,
    module_function_count: usize,
    dependencies_ptr: usize,
    dependency_count: usize,
    function_index: usize,
}

/// compile-local function source policy query の memo key。
///
/// source policy hash は summary kind ごとに同じ関数へ何度も問い合わせられる。cache は
/// compile-local なので、永続 key ほど広い情報は不要だが、同じ名前の別関数を誤って
/// 共有しないよう canonical name、origin name、関数 span を合わせて見る。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ResourceSummaryFunctionSourcePolicyCacheKey {
    name: String,
    origin_name: String,
    file_id: u32,
    start: u32,
    end: u32,
}

impl ResourceSummaryValueCacheContext {
    pub fn new(namespace_hash: u64) -> Self {
        Self {
            namespace_hash,
            bundled: Vec::new(),
            source_policy_hashes: Vec::new(),
            source_policy_files: Vec::new(),
            function_source_policy_cache: RefCell::new(BTreeMap::new()),
            dependency_closure_base_hash_cache: RefCell::new(BTreeMap::new()),
        }
    }

    /// SourceMap は FileId の順に重複なく列挙できる。同じパスのファイルも別々に登録する。
    pub(crate) fn from_source_map(namespace_hash: u64, sources: &SourceMap) -> Option<Self> {
        let mut context = Self::new(namespace_hash);
        let files = sources.resource_files();
        let count = files.size_hint().0;
        context.source_policy_hashes.reserve(count);
        context.source_policy_files.reserve(count);
        for (index, (path, source, capabilities, _)) in files.enumerate() {
            let file_id = FileId(u32::try_from(index).ok()?);
            let policy_hash = sources.source_capability_policy_hash_for_file(file_id)?;
            context.source_policy_hashes.push((file_id, policy_hash));
            context.source_policy_files.push(ResourceSummarySourcePolicyFile {
                file_id,
                canonical_path: String::from(path),
                source: String::from(source),
                capabilities: capabilities.clone(),
            });
        }
        Some(context)
    }

    pub fn insert_source_policy_hash(&mut self, file_id: FileId, policy_hash: u64) {
        self.clear_derived_query_caches();
        if let Some((_, existing)) = self
            .source_policy_hashes
            .iter_mut()
            .find(|(existing_file, _)| *existing_file == file_id)
        {
            *existing = policy_hash;
            return;
        }
        self.source_policy_hashes.push((file_id, policy_hash));
    }

    pub fn insert_source_policy_file(
        &mut self,
        file_id: FileId,
        canonical_path: &str,
        source: &str,
        capabilities: SourceCapabilities,
    ) {
        self.clear_derived_query_caches();
        if let Some(existing) = self
            .source_policy_files
            .iter_mut()
            .find(|existing| existing.file_id == file_id)
        {
            existing.canonical_path = String::from(canonical_path);
            existing.source = String::from(source);
            existing.capabilities = capabilities;
            return;
        }
        self.source_policy_files
            .push(ResourceSummarySourcePolicyFile {
                file_id,
                canonical_path: String::from(canonical_path),
                source: String::from(source),
                capabilities,
            });
    }

    pub(super) fn namespace_hash(&self) -> ResourceSummaryCacheNamespaceHash {
        ResourceSummaryCacheNamespaceHash::from_stable_hash(self.namespace_hash)
    }

    /// 検査中に保持した本文と権限を移す。ポインタを含む問い合わせ表は持ち越さない。
    pub(crate) fn into_source_files(self) -> impl Iterator<Item = (FileId, String, String, SourceCapabilities)> {
        self.source_policy_files.into_iter().map(|file| {
            (file.file_id, file.canonical_path, file.source, file.capabilities)
        })
    }

    pub(super) fn namespace_stable_hash(&self) -> u64 {
        self.namespace_hash
    }

    fn clear_derived_query_caches(&mut self) {
        self.function_source_policy_cache.get_mut().clear();
        self.dependency_closure_base_hash_cache.get_mut().clear();
    }

    /// 関数本文に含まれる source capability policy hash を集約する。
    ///
    /// `ResourceFunction.span` だけに依存すると、include や lowering 由来で本文内 op が
    /// 別 file の span を持つ場合に source policy の入力を落としてしまう。この関数は
    /// function / block / op / terminator / nested control-flow op の file id を集め、対応する
    /// policy hash がすべて存在する場合だけ per-function policy hash を返す。
    pub(super) fn source_capability_policy_hash_for_function(
        &self,
        function: &ResourceFunction,
    ) -> Option<ResourceSummarySourceCapabilityPolicyHash> {
        let cache_key = ResourceSummaryFunctionSourcePolicyCacheKey::from_function(function);
        if let Some(cached) = self
            .function_source_policy_cache
            .borrow()
            .get(&cache_key)
            .copied()
        {
            return cached;
        }
        let computed = self.compute_source_capability_policy_hash_for_function(function);
        self.function_source_policy_cache
            .borrow_mut()
            .insert(cache_key, computed);
        computed
    }

    fn compute_source_capability_policy_hash_for_function(
        &self,
        function: &ResourceFunction,
    ) -> Option<ResourceSummarySourceCapabilityPolicyHash> {
        let mut file_ranges = Vec::new();
        push_span_range(&mut file_ranges, function.span);
        for block in &function.blocks {
            push_span_range(&mut file_ranges, block.span);
            collect_op_span_ranges(&block.ops, &mut file_ranges);
            push_span_range(&mut file_ranges, terminator_span(&block.terminator));
        }
        if file_ranges.is_empty() {
            return None;
        }
        let mut policy_hashes = BTreeSet::new();
        for range in file_ranges {
            policy_hashes.insert(self.source_policy_hash_for_file_range(range)?);
        }
        let mut hash = ResourceSummaryStableHasher::new("neplg2-resource-summary-source-policy-v1");
        hash.write_usize(policy_hashes.len());
        for policy_hash in policy_hashes {
            hash.write_u64(policy_hash);
        }
        Some(ResourceSummarySourceCapabilityPolicyHash::from_stable_hash(
            hash.finish(),
        ))
    }

    fn source_policy_hash_for_file(&self, file_id: FileId) -> Option<u64> {
        Self::file_entry(&self.source_policy_hashes, file_id, |entry| entry.0)
            .map(|entry| entry.1)
    }

    /// 個別登録した表では FileId が不連続な場合があるため、添字に対応する番号も検証する。
    fn file_entry<T>(entries: &[T], id: FileId, key: impl Fn(&T) -> FileId) -> Option<&T> {
        entries
            .get(id.0 as usize)
            .filter(|entry| key(entry) == id)
            .or_else(|| entries.iter().find(|entry| key(entry) == id))
    }

    fn source_policy_hash_for_file_range(&self, range: SourcePolicyFileRange) -> Option<u64> {
        if let Some(file) =
            Self::file_entry(&self.source_policy_files, range.file_id, |file| file.file_id)
        {
            return file.capabilities.stable_scoped_policy_hash(
                file.canonical_path.as_str(),
                file.source.as_str(),
                range.start,
                range.end,
            );
        }
        self.source_policy_hash_for_file(range.file_id)
    }

    pub(super) fn dependency_closure_base_hash(
        &self,
        key: ResourceSummaryDependencyClosureBaseCacheKey,
    ) -> Option<
        Result<ResourceSummaryDependencyClosureHash, ResourceSummaryDependencyClosureHashReject>,
    > {
        self.dependency_closure_base_hash_cache
            .borrow()
            .get(&key)
            .copied()
    }

    pub(super) fn insert_dependency_closure_base_hash(
        &self,
        key: ResourceSummaryDependencyClosureBaseCacheKey,
        value: Result<
            ResourceSummaryDependencyClosureHash,
            ResourceSummaryDependencyClosureHashReject,
        >,
    ) {
        self.dependency_closure_base_hash_cache
            .borrow_mut()
            .insert(key, value);
    }
}

impl ResourceSummaryFunctionSourcePolicyCacheKey {
    fn from_function(function: &ResourceFunction) -> Self {
        Self {
            name: function.name.clone(),
            origin_name: function.origin_name.clone(),
            file_id: function.span.file_id.0,
            start: function.span.start,
            end: function.span.end,
        }
    }
}

impl ResourceSummaryDependencyClosureBaseCacheKey {
    pub(super) fn new(
        types: &TypeCtx,
        module: &ResourceModule,
        dependencies: &[Vec<usize>],
        function_index: usize,
    ) -> Self {
        Self {
            type_ctx_ptr: types as *const TypeCtx as usize,
            module_functions_ptr: module.functions.as_ptr() as usize,
            module_function_count: module.functions.len(),
            dependencies_ptr: dependencies.as_ptr() as usize,
            dependency_count: dependencies.len(),
            function_index,
        }
    }
}

fn push_span_range(ranges: &mut Vec<SourcePolicyFileRange>, span: Span) {
    if span == Span::dummy() {
        return;
    }
    if let Some(existing) = ranges
        .iter_mut()
        .find(|existing| existing.file_id == span.file_id)
    {
        existing.start = existing.start.min(span.start);
        existing.end = existing.end.max(span.end);
        return;
    }
    ranges.push(SourcePolicyFileRange {
        file_id: span.file_id,
        start: span.start,
        end: span.end,
    });
}

fn collect_op_span_ranges(ops: &[ResourceOp], ranges: &mut Vec<SourcePolicyFileRange>) {
    for op in ops {
        push_span_range(ranges, op_span(op));
        match op {
            ResourceOp::Branch {
                then_ops, else_ops, ..
            } => {
                collect_op_span_ranges(then_ops, ranges);
                collect_op_span_ranges(else_ops, ranges);
            }
            ResourceOp::Loop {
                condition_ops,
                body_ops,
                ..
            } => {
                collect_op_span_ranges(condition_ops, ranges);
                collect_op_span_ranges(body_ops, ranges);
            }
            ResourceOp::Match { arms, .. } => collect_match_arm_span_ranges(arms, ranges),
            ResourceOp::Expr { .. }
            | ResourceOp::DeclareLocal { .. }
            | ResourceOp::Read { .. }
            | ResourceOp::Assign { .. }
            | ResourceOp::Borrow { .. }
            | ResourceOp::Move { .. }
            | ResourceOp::Drop { .. }
            | ResourceOp::EndScope { .. }
            | ResourceOp::CallEffect { .. }
            | ResourceOp::FunctionValue { .. }
            | ResourceOp::Call { .. }
            | ResourceOp::IndirectCall { .. }
            | ResourceOp::RawMemory { .. }
            | ResourceOp::RawAddressAlias { .. }
            | ResourceOp::RawAddressView { .. }
            | ResourceOp::StorageOrigin { .. }
            | ResourceOp::CollectionSlotLifecycle { .. }
            | ResourceOp::CollectionStorageRelocate { .. }
            | ResourceOp::CollectionSlotDropTraversal { .. }
            | ResourceOp::CollectionSlotTransformRange { .. }
            | ResourceOp::Construct { .. } => {}
        }
    }
}

fn collect_match_arm_span_ranges(
    arms: &[ResourceMatchArm],
    ranges: &mut Vec<SourcePolicyFileRange>,
) {
    for arm in arms {
        push_span_range(ranges, arm.span);
        collect_op_span_ranges(&arm.ops, ranges);
    }
}

pub(super) fn op_span(op: &ResourceOp) -> Span {
    match op {
        ResourceOp::Expr { span, .. }
        | ResourceOp::DeclareLocal { span, .. }
        | ResourceOp::Read { span, .. }
        | ResourceOp::Assign { span, .. }
        | ResourceOp::Borrow { span, .. }
        | ResourceOp::Move { span, .. }
        | ResourceOp::Drop { span, .. }
        | ResourceOp::EndScope { span, .. }
        | ResourceOp::CallEffect { span, .. }
        | ResourceOp::FunctionValue { span, .. }
        | ResourceOp::Call { span, .. }
        | ResourceOp::IndirectCall { span, .. }
        | ResourceOp::RawMemory { span, .. }
        | ResourceOp::RawAddressAlias { span, .. }
        | ResourceOp::RawAddressView { span, .. }
        | ResourceOp::StorageOrigin { span, .. }
        | ResourceOp::CollectionSlotLifecycle { span, .. }
        | ResourceOp::CollectionStorageRelocate { span, .. }
        | ResourceOp::CollectionSlotDropTraversal { span, .. }
        | ResourceOp::CollectionSlotTransformRange { span, .. }
        | ResourceOp::Construct { span, .. }
        | ResourceOp::Branch { span, .. }
        | ResourceOp::Loop { span, .. }
        | ResourceOp::Match { span, .. } => *span,
    }
}

pub(super) fn terminator_span(terminator: &ResourceTerminator) -> Span {
    match terminator {
        ResourceTerminator::Return { span, .. }
        | ResourceTerminator::Unreachable { span }
        | ResourceTerminator::RawBody { span, .. } => *span,
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;
    use alloc::vec::Vec;

    use crate::ast::Effect;
    use crate::effects::RawMemoryOp;
    use crate::source_map::{SourceCapabilities, SourceCapabilitySpan, SourceCapabilityUseSite};
    use crate::span::{FileId, Span};
    use crate::types::TypeCtx;

    use super::super::super::model::{
        Place, ResourceBlock, ResourceBlockId, ResourceExprKind, ResourceFunction, ResourceId,
        ResourceOp, ResourceTerminator,
    };
    use super::*;

    fn simple_function(
        types: &TypeCtx,
        function_file: FileId,
        op_file: FileId,
    ) -> ResourceFunction {
        let ty = types.i32();
        let output = Place::temporary(ResourceId(0), ty);
        ResourceFunction {
            name: "source_policy".into(),
            origin_name: "source_policy".into(),
            type_params: Vec::new(),
            params: Vec::new(),
            result: ty,
            effect: Effect::Pure,
            entry_block: ResourceBlockId(0),
            blocks: vec![ResourceBlock {
                id: ResourceBlockId(0),
                ops: vec![ResourceOp::Expr {
                    kind: ResourceExprKind::LiteralI32(1),
                    output: output.clone(),
                    ty,
                    span: Span::new(op_file, 10, 11),
                }],
                terminator: ResourceTerminator::Return {
                    value: Some(output),
                    span: Span::new(function_file, 11, 12),
                },
                span: Span::new(function_file, 0, 12),
            }],
            span: Span::new(function_file, 0, 12),
        }
    }

    #[test]
    fn source_map_context_preserves_distinct_files_and_sparse_overrides() {
        let mut sources = SourceMap::new();
        let first = sources.add("/same.nepl", String::from("abcdefghijkl"));
        let mut caps = SourceCapabilities::none();
        caps.insert_use_site(SourceCapabilityUseSite::RawMemoryOperationBoundary {
            operation: RawMemoryOp::Load,
            span: SourceCapabilitySpan::from_span(Span::new(FileId(1), 10, 11)),
        });
        let second = sources.add_with_capabilities("/same.nepl", String::from("abcdefghijkl"), caps);
        let bulk = ResourceSummaryValueCacheContext::from_source_map(7, &sources).unwrap();
        let mut individual = ResourceSummaryValueCacheContext::new(7);
        for id in [second, first] {
            let hash = sources.source_capability_policy_hash_for_file(id).unwrap();
            individual.insert_source_policy_hash(id, hash);
            individual.insert_source_policy_file(
                id,
                "/same.nepl",
                sources.get(id).unwrap(),
                sources.capabilities(id),
            );
        }
        assert_ne!(bulk.source_policy_hash_for_file(first), bulk.source_policy_hash_for_file(second));
        for id in [first, second] {
            assert_eq!(bulk.source_policy_hash_for_file(id), individual.source_policy_hash_for_file(id));
            let range = SourcePolicyFileRange { file_id: id, start: 10, end: 11 };
            assert_eq!(
                bulk.source_policy_hash_for_file_range(range),
                individual.source_policy_hash_for_file_range(range),
            );
        }
        let function = simple_function(&TypeCtx::new(), first, second);
        assert_eq!(
            bulk.source_capability_policy_hash_for_function(&function),
            individual.source_capability_policy_hash_for_function(&function),
        );
        let files: Vec<_> = bulk.into_source_files().collect();
        assert_eq!(files.len(), 2);
        assert_eq!((files[0].0, files[1].0), (first, second));
        assert_eq!(files[1].3, sources.capabilities(second));
        individual.insert_source_policy_hash(FileId(23), 71);
        individual.insert_source_policy_hash(FileId(23), 73);
        assert_eq!(individual.source_policy_hash_for_file(FileId(23)), Some(73));
        assert_eq!(individual.source_policy_hash_for_file(FileId(2)), None);
    }

    #[test]
    fn source_policy_hash_requires_all_function_source_files() {
        let types = TypeCtx::new();
        let function = simple_function(&types, FileId(0), FileId(1));
        let mut context = ResourceSummaryValueCacheContext::new(7);
        context.insert_source_policy_hash(FileId(0), 100);

        assert!(context
            .source_capability_policy_hash_for_function(&function)
            .is_none());

        context.insert_source_policy_hash(FileId(1), 200);

        assert!(context
            .source_capability_policy_hash_for_function(&function)
            .is_some());
    }

    #[test]
    fn source_policy_hash_rejects_functions_with_only_dummy_spans() {
        let types = TypeCtx::new();
        let ty = types.i32();
        let output = Place::temporary(ResourceId(0), ty);
        let function = ResourceFunction {
            name: "dummy".into(),
            origin_name: "dummy".into(),
            type_params: Vec::new(),
            params: Vec::new(),
            result: ty,
            effect: Effect::Pure,
            entry_block: ResourceBlockId(0),
            blocks: vec![ResourceBlock {
                id: ResourceBlockId(0),
                ops: vec![ResourceOp::Expr {
                    kind: ResourceExprKind::LiteralI32(1),
                    output: output.clone(),
                    ty,
                    span: Span::dummy(),
                }],
                terminator: ResourceTerminator::Return {
                    value: Some(output),
                    span: Span::dummy(),
                },
                span: Span::dummy(),
            }],
            span: Span::dummy(),
        };
        let mut context = ResourceSummaryValueCacheContext::new(7);
        context.insert_source_policy_hash(FileId(0), 100);

        assert!(context
            .source_capability_policy_hash_for_function(&function)
            .is_none());
    }

    #[test]
    fn source_policy_hash_tracks_namespace_independently_from_source_policy() {
        let first = ResourceSummaryValueCacheContext::new(7);
        let second = ResourceSummaryValueCacheContext::new(8);

        assert_ne!(first.namespace_hash(), second.namespace_hash());
    }

    #[test]
    fn source_policy_hash_tracks_function_file_policy_inputs() {
        let types = TypeCtx::new();
        let function = simple_function(&types, FileId(0), FileId(1));
        let mut first = ResourceSummaryValueCacheContext::new(7);
        first.insert_source_policy_hash(FileId(0), 100);
        first.insert_source_policy_hash(FileId(1), 200);
        let mut second = ResourceSummaryValueCacheContext::new(7);
        second.insert_source_policy_hash(FileId(0), 100);
        second.insert_source_policy_hash(FileId(1), 201);

        assert_ne!(
            first.source_capability_policy_hash_for_function(&function),
            second.source_capability_policy_hash_for_function(&function)
        );
    }

    #[test]
    fn source_policy_hash_prefers_scoped_file_surface_over_file_level_hash() {
        let types = TypeCtx::new();
        let function = simple_function(&types, FileId(0), FileId(0));
        let mut capabilities = SourceCapabilities::none();
        capabilities.insert_use_site(SourceCapabilityUseSite::RawMemoryOperationBoundary {
            operation: RawMemoryOp::Load,
            span: SourceCapabilitySpan::from_span(Span::new(FileId(0), 24, 31)),
        });
        let source = "fn a:\n    1\n\nfn b:\n    load_u8 raw\n";
        let mut first = ResourceSummaryValueCacheContext::new(7);
        first.insert_source_policy_hash(FileId(0), 100);
        first.insert_source_policy_file(
            FileId(0),
            "stdlib/core/mem/raw.nepl",
            source,
            capabilities.clone(),
        );
        let mut second = ResourceSummaryValueCacheContext::new(7);
        second.insert_source_policy_hash(FileId(0), 999);
        second.insert_source_policy_file(
            FileId(0),
            "stdlib/core/mem/raw.nepl",
            source,
            capabilities,
        );

        assert_eq!(
            first.source_capability_policy_hash_for_function(&function),
            second.source_capability_policy_hash_for_function(&function)
        );
    }
}
