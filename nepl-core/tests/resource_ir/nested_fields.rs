use super::{
    assert_compile_resource_source_reports_code, compare_hir_resource_lowering_typed,
    compile_resource_source_with_target, lower_hir_module, typecheck_resource_source, CompileTarget,
    PlaceProjection, PlaceRoot, ResourceOp,
};

const COPY_LEAVES: &str = r#"
#entry main
#target core
#indent 4
#no_prelude

struct WordCount:
    count %i32
    extended %bool

struct Body:
    end %i32
    words %WordCount

fn main %fn void i32 \void:
    let item Body 0 WordCount 42 true
    let n item.words.count
    if item.words.extended n 0
"#;

const OWNED_LEAVES: &str = r#"
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32" as *
#import "core/field" as field

struct Leaf:
    n %i32

struct Pair:
    first %Leaf
    second %Leaf

struct Container:
    pair %Pair

fn main %fn void i32 \void:
    let item Container Pair Leaf 41 Leaf 1
    let a item.pair.first
    let b item.pair.second
    add a.n b.n
"#;

#[test]
fn copy_leaves_of_an_owned_field_are_read_without_moving_the_parent() {
    let (module, types) = typecheck_resource_source(COPY_LEAVES);
    let resource = lower_hir_module(&module, &types);
    let coverage = compare_hir_resource_lowering_typed(&module, &resource, &types);
    assert_eq!(coverage.diagnostics, vec![]);
    let main = resource
        .functions
        .iter()
        .find(|f| f.origin_name == "main")
        .unwrap();
    let reads: Vec<_> = main
        .blocks
        .iter()
        .flat_map(|block| &block.ops)
        .filter_map(|op| match op {
            ResourceOp::Read { source, .. }
                if matches!(&source.root, PlaceRoot::Local(name) if name == "item") =>
            {
                let [
                    PlaceProjection::Field { index: outer, .. },
                    PlaceProjection::Field { index: leaf, .. },
                ] = source.projections.as_slice()
                else {
                    panic!("unexpected read of {source:?}");
                };
                Some((*outer, *leaf))
            }
            _ => None,
        })
        .collect();
    assert_eq!(reads, [(1, 0), (1, 1)]);
    compile_resource_source_with_target(COPY_LEAVES, CompileTarget::Wasm).unwrap();
}

#[test]
fn nested_copy_reads_preserve_match_payloads() {
    let source = r#"
#entry main
#target core
#indent 4
#no_prelude
#import "core/math/i32" as *
#import "core/result" as *

struct WordCount:
    count %i32
    extended %bool

struct Body:
    end %i32
    words %WordCount

fn main %fn void i32 \void:
    let body %Result Body i32 Result::Ok Body 1 WordCount 41 true
    match body:
        Result::Err err: err
        Result::Ok item:
            let n item.words.count
            if item.words.extended add n item.end 0
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm).unwrap();
}

#[test]
fn disjoint_owned_leaves_move_independently() {
    compile_resource_source_with_target(OWNED_LEAVES, CompileTarget::Wasm).unwrap();
    let selected = OWNED_LEAVES.replace(
        "item.pair.first",
        r#"field::get field::get item "pair" "first""#,
    );
    compile_resource_source_with_target(&selected, CompileTarget::Wasm).unwrap();
}

#[test]
fn a_moved_leaf_blocks_reuse_and_moves_of_its_ancestors() {
    for (next, result) in [
        ("item.pair.first", "b.n"),
        ("item.pair", "b.second.n"),
        ("item", "b.pair.second.n"),
    ] {
        let source = OWNED_LEAVES
            .replace("item.pair.second", next)
            .replace("b.n", result);
        assert_compile_resource_source_reports_code(
            &source,
            CompileTarget::Wasm,
            "resource.cell.moved",
        );
    }
}

#[test]
fn a_shared_borrow_of_one_leaf_permits_moving_its_sibling() {
    for borrow in [
        "%&Leaf &item.pair.first",
        r#"field::get_ref &item.pair "first""#,
    ] {
        let source = OWNED_LEAVES
            .replace("item.pair.first", borrow)
            .replace("a.n", r#"*field::get_ref a "n""#);
        compile_resource_source_with_target(&source, CompileTarget::Wasm).unwrap();
        assert_compile_resource_source_reports_code(
            &source.replace("item.pair.second", "item.pair.first"),
            CompileTarget::Wasm,
            "resource.borrow.move_from_shared",
        );
    }
}

#[test]
fn moving_a_parent_also_invalidates_its_copy_leaves() {
    let source = OWNED_LEAVES
        .replace("item.pair.first", "item.pair")
        .replace("item.pair.second", "item.pair.first.n")
        .replace("add a.n b.n", "add a.second.n b");
    assert_compile_resource_source_reports_code(&source, CompileTarget::Wasm, "resource.cell.moved");
}
