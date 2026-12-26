use alloc::string::ToString;
use std::path::PathBuf;

use super::{with_forced_limit, ResourceSummaryKind};
use crate::compiler::{
    compile_module_with_source_map_artifact_options_and_dependency_public_surface_hash_and_resource_summary_value_cache as compile,
    CompilationArtifactOptions, CompileOptions,
};
use crate::error::CoreError;
use crate::loader::Loader;
use crate::resource::ResourceSummaryValueCache;

#[test]
fn incomplete_resource_summaries_stop_compilation_and_can_be_retried() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../stdlib");
    let loaded = Loader::new(root.clone())
        .load_inline(
            root.join("summary_limit.nepl"),
            r#"#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/result" as *

#import "core/traits/drop" as *

struct Item:
    rank %i32

impl Drop for Item:
    fn drop %impure fn &Item unit \_: unit

fn finish %impure fn Vec Item i32 \data:
    let size len &data
    free data
    size

fn main %impure fn void i32 \void:
    let empty %Vec Item unwrap_ok with_capacity 0
    finish (empty |> push (Item 7) |> unwrap_ok)
"#
            .to_string(),
        )
        .unwrap();
    let build = |cache: &mut ResourceSummaryValueCache| {
        compile(
            loaded.module.clone(),
            Some(&loaded.source_map),
            CompileOptions::default(),
            CompilationArtifactOptions::default(),
            Some(1),
            Some(cache),
        )
    };
    let reference = build(&mut ResourceSummaryValueCache::new()).unwrap();
    for kind in [
        ResourceSummaryKind::ScalarReturn,
        ResourceSummaryKind::Initialization,
        ResourceSummaryKind::CollectionSlot,
        ResourceSummaryKind::OwnerReturn,
        ResourceSummaryKind::PointerReturn,
        ResourceSummaryKind::IdentityReturn,
    ] {
        let mut cache = ResourceSummaryValueCache::new();
        let Err(CoreError::Diagnostics(errors)) = with_forced_limit(kind, || build(&mut cache))
        else {
            panic!("expected {kind:?} to stop before code generation");
        };
        let limit = errors
            .iter()
            .find(|error| error.code.as_str() == "resource.summary_limit")
            .unwrap_or_else(|| panic!("{kind:?}: {errors:#?}"));
        assert!(limit.message.contains(kind.description()), "{limit:?}");
        let span = limit.primary.span;
        let source = loaded.source_map.get(span.file_id).unwrap();
        let name = &source[span.start as usize..span.end as usize];
        assert!(!name.is_empty(), "{limit:?}");
        assert!(
            limit.message.ends_with(&alloc::format!("`{name}`")),
            "{limit:?}"
        );
        assert!(!limit.helps.is_empty(), "{limit:?}");
        let retried = build(&mut cache).unwrap();
        assert_eq!(reference.wasm, retried.wasm, "{kind:?}");
    }
}
