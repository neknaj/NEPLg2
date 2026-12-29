use super::*;

fn byte_program(body: &str) -> String {
    format!(
        r#"#entry main
#target core
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    let first region_ptr &region
    let second %MemPtr u8 unwrap_ok region_ptr_at &region 1
    let third %MemPtr u8 unwrap_ok region_ptr_at &region 2
    let dst %MemPtr u8 unwrap_ok region_ptr_at &region 4
    let at %MemPtr u8 unwrap_ok region_ptr_at &region 5
    {body}
    unwrap_ok dealloc_region region
    value
"#
    )
}

fn rejects_byte_read(body: &str) {
    assert_compile_resource_source_reports_code(
        &byte_program(body),
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
}

fn assert_uninitialized_load_positions(source: &str, expected: &[usize]) {
    let (module, types) = monomorphize_resource_source(source);
    let resource = lower_hir_module(&module, &types);
    let report = check_resource_initialized_moves(&resource, &types);
    let mut actual = Vec::new();
    for diagnostic in &report.diagnostics {
        match diagnostic {
            ResourceCheckDiagnostic::CellUnavailable {
                operation: ResourceCheckOperation::RawMemoryLoadCell,
                state: CellState::Uninit,
                span,
                ..
            } if span.file_id == FileId(0) => actual.push(span.start as usize),
            other => panic!("unexpected diagnostic: {other:#?}"),
        }
    }
    actual.sort_unstable();
    assert_eq!(actual, expected, "{:#?}", report.diagnostics);
}

#[test]
fn a_parameter_match_selects_only_the_returned_tag_of_the_taken_arm() {
    let mut source = String::from(r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/result" as *

enum Job:
    Run %ByteBuf
    Skip %i32

enum Packet:
    Content %ByteBuf
    Empty %i32

fn unread %fn ByteBuf Packet \bytes:
    free bytes
    match io_bytebuf_alloc_region 1:
        Result::Err _: Packet::Empty 1
        Result::Ok region: Packet::Content io_bytebuf_finish_region region 1

fn stopped %fn i32 Packet \code:
    Packet::Empty code

fn select %fn fn ByteBuf Packet fn Job Packet \f\job:
    match job:
        Job::Run bytes: f bytes
        Job::Skip code: stopped code

fn fallback %fn fn ByteBuf Packet fn Job Packet \f\job:
    match job:
        Job::Run bytes: f bytes
        _: Packet::Empty 1

fn later %fn bool Job \omit:
    if omit:
        then: Job::Skip 1
        else: Job::Run empty
"#);
    let mut calls = String::new();
    let mut expected = Vec::new();
    for (name, expression, reject) in [
        ("skip", "select @unread Job::Skip 7", false),
        ("run", "select @unread Job::Run empty", true),
        ("unused", "fallback @unread Job::Skip 7", false),
        ("active", "fallback @unread Job::Run empty", true),
        ("unknown", "select @unread later false", true),
    ] {
        let check = format!(r#"
fn {name} %fn void i32 \void:
    let built {expression}
    match built:
        Packet::Empty code: code
        Packet::Content bytes:
            match from_utf8 bytes:
                Result::Err _: 2
                Result::Ok _: 0
"#);
        if reject {
            expected.push(source.len() + check.find("from_utf8 bytes").unwrap());
        }
        source.push_str(&check);
        calls.push_str(&format!("    let _ {name}\n"));
    }
    source.push_str(r#"
fn main %fn void i32 \void:
"#);
    source.push_str(&calls);
    source.push_str("    0\n");
    assert_uninitialized_load_positions(&source, &expected);
}

#[test]
fn a_returned_tag_excludes_only_its_absent_payload_from_byte_reads() {
    let mut source = String::from(r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/result" as *

enum Packet:
    Content %ByteBuf
    Empty %i32

fn absent %fn void Packet \void:
    Packet::Empty 7

fn forward %fn void Packet \void:
    absent

fn unread %fn void ByteBuf \void:
    match io_bytebuf_alloc_region 1:
        Result::Err _: empty
        Result::Ok region: io_bytebuf_finish_region region 1

fn unwritten %fn void Packet \void:
    Packet::Content unread

fn choose %fn bool Packet \skip:
    if skip:
        then: absent
        else: unwritten
"#);
    let mut calls = String::new();
    let mut expected = Vec::new();
    for (name, input, reject) in [
        ("local", "let built Packet::Empty 7\n    match built", false),
        ("bound", "let built absent\n    match built", false),
        ("temporary", "match absent", false),
        ("forwarded", "let built forward\n    match built", false),
        ("active", "let built unwritten\n    match built", true),
        ("choice", "let built choose false\n    match built", true),
        ("reassigned", "let mut built absent\n    set built unwritten\n    match built", true),
    ] {
        let check = format!(r#"
fn {name} %fn void i32 \void:
    {input}:
        Packet::Empty code: code
        Packet::Content bytes:
            match from_utf8 bytes:
                Result::Err _: 2
                Result::Ok _: 0
"#);
        if reject {
            expected.push(source.len() + check.find("from_utf8 bytes").unwrap());
        }
        source.push_str(&check);
        calls.push_str(&format!("    let _ {name}\n"));
    }
    source.push_str(r#"
fn main %fn void i32 \void:
"#);
    source.push_str(&calls);
    source.push_str("    0\n");
    assert_uninitialized_load_positions(&source, &expected);
}

#[test]
fn borrowed_payload_reads_retain_the_returned_range_tag() {
    let source = r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/result" as *

enum Packet:
    Content %ByteBuf
    Empty %i32

fn absent %fn void Packet \void:
    Packet::Empty 7

fn active %fn void Packet \void:
    match io_bytebuf_alloc_region 1:
        Result::Err _: Packet::Empty 1
        Result::Ok region: Packet::Content io_bytebuf_finish_region region 1

fn inspect %fn void i32 \void:
    match absent:
        Packet::Empty code: code
        Packet::Content bytes:
            let result from_utf8 &bytes 0 len &bytes
            free bytes
            match result:
                Result::Err _: 2
                Result::Ok _: 0

fn main %fn void i32 \void:
    let _ inspect
    let packet absent
    let code match &packet:
        Packet::Empty value: *value
        Packet::Content bytes:
            match from_utf8 bytes 0 len bytes:
                Result::Err _: 2
                Result::Ok _: 0
    match packet:
        Packet::Empty _: code
        Packet::Content bytes:
            free bytes
            code
"#;
    assert_uninitialized_load_positions(source, &[]);
    let active = source.replace("match absent:", "match active:")
        .replace("let packet absent", "let packet active");
    let positions: Vec<_> = active.match_indices("from_utf8").map(|(i, _)| i).collect();
    assert_eq!(positions.len(), 2);
    assert_uninitialized_load_positions(&active, &positions);
}

#[test]
fn an_absent_payload_preserves_moves_and_unrelated_read_requirements() {
    let source = r#"#entry main
#target core
#no_prelude
#import "alloc/io/bytebuf" as *
#import "core/result" as *

enum Packet:
    Content %ByteBuf
    Empty %i32

fn absent %fn void Packet \void:
    Packet::Empty 7

fn unread %fn void ByteBuf \void:
    match io_bytebuf_alloc_region 1:
        Result::Err _: empty
        Result::Ok region: io_bytebuf_finish_region region 1

fn main %fn void i32 \void:
    match absent:
        Packet::Empty code: code
        Packet::Content bytes:
            let mut current bytes
            free current
            set current unread
            match from_utf8 current:
                Result::Err _: 2
                Result::Ok _: 0
"#;
    let (prefix, _) = source.split_once("            set current unread").unwrap();
    let moved = format!("{prefix}            free current\n            0\n");
    for target in [CompileTarget::Wasm, CompileTarget::Llvm] {
        assert_compile_resource_source_reports_code(source, target, "resource.cell.uninit");
        assert_compile_resource_source_reports_code(&moved, target, "resource.cell.moved");
    }
}

#[test]
fn aggregate_moves_preserve_exactly_the_cells_written_before_construction() {
    let mut source = String::from(r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/option" as *
#import "core/mem" as *

enum Slot:
    Empty
    Owned %RegionToken u8

enum Packet:
    Empty
    Full %Slot
"#);
    let mut entry = String::from("\nfn main %impure fn bool i32 \\choose:\n");
    let mut expected = Vec::new();
    // 各例を同じモジュールに置き、移動先の束縛名と保存形式による差を照合する。
    for (kind, constructor, extract, indent) in [
        ("direct", "region", "let NAME value", "    "),
        ("slot", "Slot::Owned region",
            "match value:\n        Slot::Empty: 0\n        Slot::Owned NAME:", "            "),
        ("result", "%Result RegionToken u8 str Result::Ok region",
            "match value:\n        Result::Err _: 0\n        Result::Ok NAME:", "            "),
    ] {
        for binding in ["received", "region"] {
            let extract = extract.replace("NAME", binding);
            for (case, write) in [
                ("none", "unit"),
                ("one", "unwrap_ok store region_ptr &region 65"),
                ("maybe", "if choose:\n        then: unwrap_ok store region_ptr &region 65\n        else: unit"),
            ] {
                let name = format!("check_{kind}_{binding}_{case}");
                entry.push_str(&format!("    let _ {name} choose\n"));
                source.push_str(&format!(r#"
fn {name} %impure fn bool i32 \choose:
    let region %RegionToken u8 unwrap_ok alloc_region 1
    {write}
    let value {constructor}
    {extract}
{indent}let n unwrap "#));
                if case != "one" {
                    expected.push(source.len());
                }
                source.push_str(&format!(r#"load region_ptr &{binding}
{indent}unwrap_ok dealloc_region {binding}
{indent}n
"#));
            }
        }
    }
    let second = "%MemPtr u8 unwrap_ok region_ptr_at";
    let store_second = format!("unwrap_ok store {second} &region 1 65");
    let read_second = format!("{second} &received 1");
    for (name, write, address, initialized) in [
        ("offset", store_second.as_str(), read_second.as_str(), true),
        ("other", store_second.as_str(), "region_ptr &received", false),
        ("full", "unwrap_ok fill region_ptr &region 2 65", read_second.as_str(), true),
        ("short", "unwrap_ok fill region_ptr &region 1 65", read_second.as_str(), false),
    ] {
        entry.push_str(&format!("    let _ nested_{name} choose\n"));
        source.push_str(&format!(r#"
fn nested_{name} %impure fn bool i32 \_:
    let region %RegionToken u8 unwrap_ok alloc_region 2
    {write}
    let packet Packet::Full Slot::Owned region
    match packet:
        Packet::Empty: 0
        Packet::Full slot:
            match slot:
                Slot::Empty: 0
                Slot::Owned received:
                    let n unwrap "#));
        if !initialized {
            expected.push(source.len());
        }
        source.push_str(&format!(r#"load {address}
                    unwrap_ok dealloc_region received
                    n
"#));
    }
    source.push_str(&entry);
    source.push_str("    0\n");
    assert_uninitialized_load_positions(&source, &expected);
}

#[test]
fn an_indexed_store_initializes_only_the_written_byte() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn inspect %impure fn i32 impure fn i32 i32 \written\read:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    let source %MemPtr u8 unwrap_ok region_ptr_at &region written
    unwrap_ok store source 65
    let target %MemPtr u8 unwrap_ok region_ptr_at &region read
    let value unwrap load target
    unwrap_ok dealloc_region region
    value

fn main %impure fn void i32 \void:
    inspect 3 1
"#;
    for invalid in [
        source.to_owned(),
        source.replace("&region written", "&region 3"),
        source.replace("&region read", "&region 1"),
    ] {
        assert_compile_resource_source_reports_code(
            &invalid,
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
    for valid in [
        source.replace("&region read", "&region written"),
        source.replace("&region written", "&region read"),
    ] {
        compile_resource_source_with_target(&valid, CompileTarget::Wasm)
            .expect("the same index denotes the initialized byte");
    }
}

#[test]
fn returned_regions_initialize_only_the_offsets_written_by_the_callee() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn prepare %impure fn i32 RegionToken u8 \written:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    let p %MemPtr u8 unwrap_ok region_ptr_at &region written
    unwrap_ok store p 65
    region

fn inspect %impure fn i32 i32 \offset:
    let region prepare offset
    let p %MemPtr u8 unwrap_ok region_ptr_at &region offset
    let value unwrap load p
    unwrap_ok dealloc_region region
    value

fn main %impure fn void i32 \void:
    inspect 1
"#;
    for valid in [source.to_owned(), source.replace("store p 65", "fill p 2 65")] {
        compile_resource_source_with_target(&valid, CompileTarget::Wasm)
            .expect("passing an index through a function preserves the written position");
        let different = valid.replace("prepare offset", "prepare 3");
        for invalid in [different.clone(), different.replace("written", "offset")] {
            assert_compile_resource_source_reports_code(
                &invalid,
                CompileTarget::Wasm,
                "resource.cell.uninit",
            );
        }
    }
}

#[test]
fn a_borrowed_region_keeps_its_written_offset_across_calls() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn prepare %impure fn &RegionToken u8 impure fn i32 unit \region\written:
    let source %MemPtr u8 unwrap_ok region_ptr_at region written
    unwrap_ok store source 65

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    prepare &region 3
    let target %MemPtr u8 unwrap_ok region_ptr_at &region 3
    let value unwrap load target
    unwrap_ok dealloc_region region
    value
"#;
    for write in ["store source 65", "fill source 2 65"] {
        let write = source.replace("store source 65", write);
        for valid in [
            write.clone(),
            write.replace("region_ptr_at region written", "region_ptr_at region 3"),
        ] {
            compile_resource_source_with_target(&valid, CompileTarget::Wasm)
                .expect("the borrowed storage has been initialized at byte three");
            let invalid = valid.replace("region_ptr_at &region 3", "region_ptr_at &region 1");
            assert_compile_resource_source_reports_code(
                &invalid,
                CompileTarget::Wasm,
                "resource.cell.uninit",
            );
        }
    }
}

fn borrowed_read_program(body: &str, setup: &str) -> String {
    format!(
        r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn inspect %impure fn &RegionToken u8 impure fn i32 i32 \region\index:
    let target %MemPtr u8 unwrap_ok region_ptr_at region index
    unwrap load target

fn relay %impure fn &RegionToken u8 impure fn i32 impure fn bool i32 \region\index\flag:
    {body}

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    {setup}
    let value relay &region 3 true
    unwrap_ok dealloc_region region
    value
"#
    )
}

fn guarded_borrowed_read(predicate: &str, fallback: &str, arguments: &str) -> String {
    let body = format!(
        "if:\n        {predicate}\n        then inspect region index\n        else {fallback}"
    );
    borrowed_read_body(&body, arguments)
}

fn borrowed_read_body(body: &str, arguments: &str) -> String {
    format!(
        r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math/i32/compare" as *
#import "core/math/i32/arith" as *

fn inspect %impure fn &RegionToken u8 impure fn i32 i32 \region\index:
    let target %MemPtr u8 unwrap_ok region_ptr_at region index
    unwrap load target

fn guarded %impure fn &RegionToken u8 impure fn i32 impure fn i32 i32 \region\index\limit:
    {body}

fn relay %impure fn i32 impure fn &RegionToken u8 impure fn i32 i32 \limit\region\index:
    guarded region index limit

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    let value relay {arguments}
    unwrap_ok dealloc_region region
    value
"#
    )
}

#[test]
fn literal_arguments_exclude_only_reads_on_unreachable_paths_after_reordering() {
    for (guard, skipped, reached) in [
        ("lt index limit", "2 &region 3", "4 &region 3"),
        ("gt limit 0", "0 &region 3", "1 &region 3"),
        ("le limit 4", "5 &region 3", "4 &region 3"),
        ("lt 4 limit", "4 &region 3", "5 &region 3"),
    ] {
        let valid = guarded_borrowed_read(guard, "0", skipped);
        compile_resource_source_with_target(&valid, CompileTarget::Wasm)
            .expect("the read is unreachable with these arguments");
        for invalid in [
            guarded_borrowed_read(guard, "0", reached),
            guarded_borrowed_read(guard, "inspect region index", skipped),
        ] {
            assert_compile_resource_source_reports_code(
                &invalid,
                CompileTarget::Wasm,
                "resource.cell.uninit",
            );
        }
    }
}

#[test]
fn loop_bounds_do_not_turn_initial_values_into_permanent_read_guards() {
    for body in [
        r#"let mut bound 4
    let mut value 0
    while le bound 5:
        do:
            if le limit bound:
                then: set value inspect region index
                else: unit
            set bound add bound 1
    value"#,
        r#"let mut remaining limit
    let mut value 0
    while ge remaining 4:
        do:
            if le remaining 4:
                then: set value inspect region index
                else: unit
            set remaining sub remaining 1
    value"#,
    ] {
        let invalid = borrowed_read_body(body, "5 &region 3");
        assert_compile_resource_source_reports_code(
            &invalid,
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

fn bounded_read_loop(initialization: &str, expression: &str) -> String {
    format!(
        r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/math/bool" as *

fn inspect %impure fn &RegionToken u8 impure fn i32 impure fn i32 i32 \source\limit\index:
    if:
        or lt index 0 le limit index
        then 0
        else:
            let ptr %MemPtr u8 unwrap_ok region_ptr_at source index
            unwrap load ptr

fn scan %impure fn &RegionToken u8 impure fn i32 i32 \source\limit:
    let mut index %i32 0
    let mut value %i32 0
    while lt index limit:
        do:
            set value inspect source limit index
            set index add index 1
    value

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    {initialization}
    let value {expression}
    unwrap_ok dealloc_region region
    value
"#
    )
}

#[test]
fn a_loop_checks_the_whole_guarded_interval_and_preserves_single_cell_reads() {
    for (initialization, expression) in [
        ("", "scan &region 0"),
        ("unwrap_ok fill region_ptr &region 7 65", "scan &region 7"),
        (
            "let q %MemPtr u8 unwrap_ok region_ptr_at &region 6\n    unwrap_ok store q 65",
            "inspect &region 7 6",
        ),
    ] {
        compile_resource_source_with_target(
            &bounded_read_loop(initialization, expression),
            CompileTarget::Wasm,
        )
        .expect("the loop reads a covered interval or a single initialized cell");
    }
    let one = "unwrap_ok fill region_ptr &region 1 65";
    let incomplete = bounded_read_loop(one, "scan &region 7");
    assert_compile_resource_source_reports_code(
        &incomplete,
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
    let fixed = incomplete.replace("inspect source limit index", "inspect source limit 0");
    compile_resource_source_with_target(&fixed, CompileTarget::Wasm)
        .expect("a literal index in a loop does not require the adjacent cells");
}

#[test]
fn an_indexed_loop_requires_all_initialized_elements_of_the_correct_width() {
    let source = |initialization: &str, expression: &str| {
        bounded_read_loop(initialization, expression)
            .replace("RegionToken u8", "RegionToken i32")
            .replace("MemPtr u8", "MemPtr i32")
            .replace("region_ptr_at source index", "region_ptr_at source mul index 4")
    };
    let fill = "unwrap_ok fill region_ptr &region 3 65";
    let tail = concat!(
        "let last %MemPtr i32 unwrap_ok region_ptr_at &region 8\n",
        "    unwrap_ok store last 65",
    );
    let gap = format!("unwrap_ok store region_ptr &region 65\n    {tail}");
    let written = format!(
        "{gap}\n    let middle %MemPtr i32 unwrap_ok region_ptr_at &region 4\n    unwrap_ok store middle 65"
    );
    let complete = source(fill, "scan &region 3");
    for valid in [
        source("", "scan &region 0"),
        source(tail, "inspect &region 3 2"),
        source(&written, "scan &region 3"),
        complete.clone(),
    ] {
        compile_resource_source_with_target(&valid, CompileTarget::Wasm)
            .expect("every accessed element has the required type and width");
    }

    for invalid in [
        source(&gap, "scan &region 3"),
        source("unwrap_ok fill region_ptr &region 2 65", "scan &region 3"),
        source(fill, "scan &region 1073741825"),
        complete.replace("mul index 4", "mul index 8"),
        complete.replace("mul index 4", "mul index 2"),
        complete.replace("mul index 4", "mul add index 1 4"),
    ] {
        assert_compile_resource_source_reports_code(&invalid, CompileTarget::Wasm, "resource.cell.uninit");
    }
}

#[test]
fn variable_width_validation_uses_the_declared_byte_count() {
    let template = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "alloc/string/utf8" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    unwrap_ok fill region_ptr &region 4 65
    let _ unwrap_ok string_utf8_validate_mem region_ptr &region 7
    unwrap_ok dealloc_region region
    0
"#;
    for (initialized, inspected, valid) in [(0, 0, true), (1, 1, true), (4, 7, false), (7, 7, true)] {
        let source = template
            .replace("region 4 65", &format!("region {initialized} 65"))
            .replace("region 7\n", &format!("region {inspected}\n"));
        if valid {
            compile_resource_source_with_target(&source, CompileTarget::Wasm)
                .expect("the UTF-8 check only requires the requested interval");
        } else {
            assert_compile_resource_source_reports_code(
                &source,
                CompileTarget::Wasm,
                "resource.cell.uninit",
            );
        }
    }
}

#[test]
fn repeated_byte_ranges_use_only_bounds_proved_in_the_current_iteration() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/result" as *
#import "core/math/bool" as *
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "alloc/string/utf8" as *

fn inspect %impure fn i32 i32 \used:
    let data %RegionToken u8 unwrap_ok alloc_region 8
    let base region_ptr &data
    unwrap_ok fill base used 65
    let mut offset 0
    while lt offset 4:
        do:
            let start add offset 1
            let end add start 1
            if or lt start 0 or lt end start gt end used:
                then: unit
                else:
                    let bytes %MemPtr u8 mem_ptr_add base start
                    let _ unwrap_ok string_utf8_validate_mem bytes sub end start
            set offset add offset 1
    unwrap_ok dealloc_region data
    0

fn main %impure fn void i32 \void:
    inspect 3
"#;
    let check = |source: &str| compile_resource_source_as_compiler_owned(source, CompileTarget::Wasm);
    check(source).expect("the displacement and subtrahend share the checked start of the interval");
    let positive = source.replace(
        "if or lt start 0 or lt end start gt end used:\n                then: unit\n                else:",
        "if and ge start 0 and le start end ge used end:\n                then:",
    ).replace("            set offset", "                else: unit\n            set offset");
    assert_ne!(source, positive);
    check(&positive).expect("the same comparisons guard a true branch in reverse order");
    for invalid in [
        source.replace("gt end used", "gt end 8"),
        source.replace("gt end used", "gt start used"),
        source.replace("add offset 1\n            let end", "sub 1 offset\n            let end")
            .replace("lt start 0", "lt start -1"),
        source.replace("lt end start", "lt end 0"),
        source.replace("mem_ptr_add base start", "mem_ptr_add base end"),
        source.replace("sub end start", "sub end offset"),
        source.replace("let end ", "let mut end ").replace(
            "let bytes", "set end 8\n                    let bytes",
        ),
        source.replace("let start ", "let mut start ").replace(
            "let bytes", "set start -1\n                    let bytes",
        ),
    ] {
        assert_ne!(source, invalid);
        let Err(nepl_core::CoreError::Diagnostics(diagnostics)) = check(&invalid) else {
            panic!("accepted an unproved interval in {invalid}");
        };
        assert!(diagnostics.iter().any(|d| d.code.as_str() == "resource.cell.uninit"),
            "expected a missing range proof in {invalid}\n{diagnostics:#?}");
    }
}

#[test]
fn a_payload_borrow_survives_a_constructor_call_only_for_the_matching_tag() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn absent %fn MemPtr u8 Option MemPtr u8 \other:
    Option::None

fn choose %fn bool fn MemPtr u8 fn MemPtr u8 Option MemPtr u8 \enabled\source\other:
    if enabled:
        then: some source
        else: absent other

fn inspect %impure fn bool i32 \enabled:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    let first region_ptr &region
    let second %MemPtr u8 unwrap_ok region_ptr_at &region 1
    unwrap_ok store first 65
    let value match choose enabled first second:
        Option::Some address: unwrap load address
        Option::None: 0
    unwrap_ok dealloc_region region
    value

fn main %impure fn void i32 \void:
    inspect false
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the only value with a payload points to the written byte");
    for invalid in [
        source.replace("store first", "store second"),
        source.replace("    Option::None\n", "    Option::Some other\n"),
    ] {
        assert_compile_resource_source_reports_code(
            &invalid,
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

#[test]
fn a_unit_step_under_a_strict_upper_bound_preserves_nonnegative_byte_indices() {
    let source = bounded_read_loop("unwrap_ok fill region_ptr &region 4 65", "scan &region 4")
        .replace("inspect source limit index", "unwrap load %MemPtr u8 unwrap_ok region_ptr_at source index");
    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("incrementing an index strictly below the limit cannot wrap");
    for invalid in [
        source.replace("scan &region 4", "scan &region 5"),
        source.replace("mut index %i32 0", "mut index %i32 -1"),
        source.replace("add index 1", "add index -1"),
        source.replace("while lt", "set index -1\n    while lt"),
        source.replace("while lt", "while le"),
    ] {
        assert_compile_resource_source_reports_code(
            &invalid,
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

#[test]
fn a_utf8_window_is_checked_from_the_start_and_the_full_prefix_length() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/str" as text
#import "core/result" as *
#import "core/field" as *
#import "core/math/bool" as *

struct Binding:
    name %str

fn operation %fn str bool \name:
    text::range_eq name 1 text::len name "雪"

fn main %fn void i32 \void:
    let found %Result Binding str ok Binding "x雪"
    match found:
        Result::Err _: 0
        Result::Ok binding:
            let name binding.name
            let last text::starts_with_at name 1 "雪"
            let empty text::starts_with_at name 4 ""
            let over text::starts_with_at name 2 "雪"
            if and last and empty and not over operation name 1 0
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the prefix fits or is rejected before the first read");
}

#[test]
fn scanner_range_reads_are_checked_before_crossing_a_function_boundary() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/str" as text
#import "alloc/string/scanner" as scanner

fn close %fn str fn i32 i32 \s\i:
    scanner::str_find_byte_range s i text::len s 125

fn main %fn void i32 \void:
    let htext "あ}"
    let end scanner::str_find_byte_range htext 0 text::len htext 125
    let para_text "𠮷}"
    close para_text end
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the scanner checks the requested position inside each string");
}

#[test]
fn raw_string_reads_require_a_byte_inside_the_initialized_payload() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem/raw" as raw
#import "core/math/i32/arith" as *

fn address %fn str i32 \s:
    #intrinsic "str_addr" s

fn read %fn str fn i32 i32 \s\i:
    raw::load_u8 add add address s 4 i

fn main %fn void i32 \void:
    let text "あ"
    read text 2
"#;
    assert_uninitialized_load_positions(source, &[]);
    for invalid in [
        source.replace("read text 2", "read text 3"),
        source.replace("read text 2", "read text -1"),
        source.replace("\"あ\"", "\"\""),
    ] {
        let call = invalid.rfind("read text").unwrap();
        assert_uninitialized_load_positions(&invalid, &[call]);
    }
}

#[test]
fn a_guarded_loop_needs_both_the_initial_comparison_and_a_strict_induction_bound() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/str" as text
#import "core/mem/raw" as raw
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/math/bool" as *

fn address %fn str i32 \s:
    #intrinsic "str_addr" s

fn scan %fn str fn i32 fn str bool \s\start\pattern:
    let n text::len s
    if or lt start 0 gt start n:
        then: false
        else:
            let size text::len pattern
            let mut active le size sub n start
            let data add add address s 4 start
            let mut i 0
            while and active lt i size:
                do:
                    set active eq raw::load_u8 add data i 97
                    set i add i 1
            active

fn main %fn void i32 \void:
    if scan "xaa" 1 "aa" 1 0
"#;
    assert_uninitialized_load_positions(source, &[]);
    let reversed = source.replace("le size sub n start", "ge sub n start size");
    assert_uninitialized_load_positions(&reversed, &[]);
    let short = source.replace("\"xaa\"", "\"xa\"");
    assert_uninitialized_load_positions(&short, &[]);
    for invalid in [
        short.replace("le size sub n start", "true"),
        short.replace("le size sub n start", "le size sub n 0"),
        short.replace("while and active", "set active true\n            while and active"),
        short.replace("while and active", "while and or active true"),
        source.replace("lt i size", "le i size"),
        source.replace("let mut i 0", "let mut i -1"),
        source.replace("add i 1", "add i -1"),
        source.replace("set active eq raw::load_u8 add data i 97\n                    set i add i 1",
            "set i add i 1\n                    set active eq raw::load_u8 add data i 97"),
        source.replace("let size", "let mut size")
            .replace("set i add i 1", "set size add size 1\n                    set i add i 1"),
        source.replace("let data", "let mut data")
            .replace("set i add i 1", "set data add data 1\n                    set i add i 1"),
    ] {
        let call = invalid.rfind("scan \"").unwrap();
        assert_uninitialized_load_positions(&invalid, &[call]);
    }
}

#[test]
fn byte_comparison_uses_the_immutable_utf8_length_of_a_string_argument() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "alloc/io/bytebuf" as buf

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    unwrap_ok fill region_ptr &region 4 65
    let bytes buf::io_bytebuf_finish_region region 4
    let same buf::eq &bytes "A雪"
    buf::free bytes
    if same 1 0
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the four-byte comparison reads only written bytes");
    let partial = source.replace("region 4 65", "region 3 65");
    assert_compile_resource_source_reports_code(
        &partial,
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
}

#[test]
fn comparing_borrowed_buffers_checks_both_initialized_prefixes() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "alloc/io/bytebuf" as buf

fn main %impure fn void i32 \void:
    let left unwrap_ok buf::from_str "A雪"
    let right unwrap_ok buf::from_str "A雪"
    let same buf::eq &left &right
    buf::free right
    buf::free left
    if same 1 0
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("an equality guard allows each buffer to use its own initialized length");
    for name in ["left", "right"] {
        let partial = source.replace(
            &format!("let {name} unwrap_ok buf::from_str \"A雪\""),
            &format!(r#"let region %RegionToken u8 unwrap_ok alloc_region 8
    unwrap_ok fill region_ptr &region 3 65
    let {name} buf::io_bytebuf_finish_region region 4"#),
        );
        assert_uninitialized_load_positions(&partial, &[partial.find("buf::eq").unwrap()]);
    }
}

#[test]
fn an_unrelated_or_unequal_length_does_not_shorten_a_read_requirement() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/option" as *
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "alloc/string/utf8" as *

fn inspect %fn &ByteBuf fn &ByteBuf bool \source\other:
    let n buf::len other
    if ne buf::len source n:
        then: false
        else:
            match buf::ptr source:
                Option::None: false
                Option::Some data: is_ok string_utf8_validate_mem data n

fn main %impure fn void i32 \void:
    let a unwrap_ok buf::from_str "abc"
    let b unwrap_ok buf::from_str "abcd"
    let valid inspect &a &b
    buf::free a
    buf::free b
    if valid 1 0
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the unequal lengths skip the read");
    for guard in ["eq buf::len source n", "ge buf::len source n", "false"] {
        let invalid = source.replace("ne buf::len source n", guard);
        assert_uninitialized_load_positions(&invalid, &[invalid.find("inspect &a").unwrap()]);
    }
}

#[test]
fn owned_buffer_validation_observes_the_stored_length_including_empty_inputs() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "alloc/io/bytebuf" as buf
#import "core/str" as s

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    unwrap_ok fill region_ptr &region 4 65
    let bytes buf::io_bytebuf_finish_region region 4
    let text unwrap_ok buf::from_utf8 bytes
    s::len text
"#;
    for (written, len) in [(0, 0), (1, 1), (4, 4), (0, 4), (4, 7)] {
        let fill = if written == 0 {
            String::new()
        } else {
            format!("unwrap_ok fill region_ptr &region {written} 65")
        };
        let input = source
            .replace("unwrap_ok fill region_ptr &region 4 65", &fill)
            .replace("finish_region region 4", &format!("finish_region region {len}"));
        if written >= len {
            compile_resource_source_with_target(&input, CompileTarget::Wasm)
                .expect("the buffer owns a fully initialized prefix");
        } else {
            assert_compile_resource_source_reports_code(
                &input,
                CompileTarget::Wasm,
                "resource.cell.uninit",
            );
        }
    }
}

#[test]
fn moving_an_owned_field_across_a_call_preserves_its_read_requirement() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/field" as field
#import "core/result" as *
#import "core/str" as s
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }

struct Holder:
    bytes %ByteBuf

fn pack %fn ByteBuf Holder \buffer:
    Holder buffer

fn take %fn Holder ByteBuf \x:
    field::get x "bytes"

fn consume %fn Holder Result str StdErrorKind \x:
    buf::from_utf8 take x

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    unwrap_ok fill region_ptr &region 4 65
    let bytes buf::io_bytebuf_finish_region region 4
    let text unwrap_ok consume Holder bytes
    s::len text
"#;
    for program in [
        source.to_owned(),
        source.replace("take x", r#"field::get x "bytes""#),
        source.replace("consume Holder bytes", "buf::from_utf8 take Holder bytes"),
        source.replace("consume Holder bytes", "buf::from_utf8 take pack bytes"),
    ] {
        compile_resource_source_with_target(&program, CompileTarget::Wasm)
            .expect("all four bytes were initialized before moving the buffer");
        let partial = program.replace("region 4 65", "region 3 65");
        assert_compile_resource_source_reports_code(
            &partial,
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

#[test]
fn a_wrapped_builder_keeps_the_written_prefix_through_finish() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "alloc/io/bytebuilder" as b
#import "alloc/string/builder" as builder
#import "core/str" as s
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/option" as *

fn prepare %impure fn void ByteBuf \void:
    let data %RegionToken u8 unwrap_ok alloc_region 8
    let mut size 0
    let mut reading true
    while reading:
        do:
            if lt size 4:
                then:
                    match store %MemPtr u8 unwrap_ok region_ptr_at &data size 65:
                        Result::Ok _: set size add size 1
                        Result::Err _: set reading false
                else: set reading false
    let initial b::byte_builder_from_owned_region data size 8
    let wrapped builder::string_builder_from_byte_builder initial
"#;
    let direct = r#"    let restored builder::string_builder_into_byte_builder wrapped
    unwrap_ok b::finish restored

fn main %impure fn void i32 \void:
    let bytes prepare
    let text unwrap_ok buf::from_utf8 bytes
    s::len text
"#;
    let nested = r#"    unwrap_ok builder::try_build wrapped

fn main %impure fn void i32 \void:
    s::len prepare
"#;
    for program in [
        source.to_owned() + direct,
        source.replace("fn void ByteBuf", "fn void str") + nested,
    ] {
        compile_resource_source_with_target(&program, CompileTarget::Wasm)
            .expect("the stored length counts only successful writes");
        let gap = program.replace("data size 8", "data add size 1 8");
        assert_compile_resource_source_reports_code(&gap, CompileTarget::Wasm, "resource.cell.uninit");
    }
}

#[test]
fn each_finished_input_requires_its_own_initialized_bytes() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/str" as s
#import "core/math/i32/arith" as *
#import "alloc/io/bytebuilder" as b
#import "alloc/io/bytebuilder" as { ByteBuilder }
#import "alloc/io/bytebuf" as buf

fn total %fn ByteBuilder fn ByteBuilder i32 \left\right:
    let n match b::finish left:
        Result::Ok first: s::len unwrap_ok buf::from_utf8 first
        Result::Err failure:
            b::free failure
            0
    let m match b::finish right:
        Result::Ok second: s::len unwrap_ok buf::from_utf8 second
        Result::Err failure:
            b::free failure
            0
    add n m

fn main %impure fn void i32 \void:
    let a %RegionToken u8 unwrap_ok alloc_region 8
    let b2 %RegionToken u8 unwrap_ok alloc_region 8
    let left b::byte_builder_from_owned_region a 0 8
    let right b::byte_builder_from_owned_region b2 0 8
    total left right
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("both inputs have an empty initialized prefix");
    for gap in [source.replace("a 0 8", "a 1 8"), source.replace("b2 0 8", "b2 1 8")] {
        assert_compile_resource_source_reports_code(&gap, CompileTarget::Wasm, "resource.cell.uninit");
    }
}

#[test]
fn returned_buffers_keep_the_initialized_length_across_forwarding_calls() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "alloc/io/bytebuf" as buf
#import "core/str" as s
#import "alloc/io/bytebuf" as { ByteBuf }

fn relay %fn str Result ByteBuf StdErrorKind \source:
    buf::from_str source

fn main %impure fn void i32 \void:
    let bytes unwrap_ok relay "A雪"
    let text unwrap_ok buf::from_utf8 bytes
    s::len text
"#;
    for input in [
        source.to_owned(),
        source.replace("A雪", ""),
        source.replace("buf::from_str source", "buf::from_str_range source 1 s::len source"),
    ] {
        compile_resource_source_with_target(&input, CompileTarget::Wasm)
            .expect("a returned prefix remains initialized through a forwarding call");
    }
}

#[test]
fn a_zero_length_arm_guarantees_only_its_own_projected_count() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "alloc/io/bytebuf" as buf
#import "core/str" as s
#import "alloc/io/bytebuf" as { ByteBuf }

fn relay %impure fn bool Result ByteBuf StdErrorKind \use_empty:
    if use_empty:
        then:
            Result::Ok buf::empty
        else:
            let region %RegionToken u8 unwrap_ok alloc_region 8
            unwrap_ok fill region_ptr &region 4 65
            Result::Ok buf::io_bytebuf_finish_region region 4

fn main %impure fn void i32 \void:
    let bytes unwrap_ok relay false
    let text unwrap_ok buf::from_utf8 bytes
    s::len text
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("both the empty and the four-byte result are fully initialized");
    for invalid in [
        source.replace("region 4 65", "region 3 65"),
        source.replace(
            "Result::Ok buf::empty",
            "let spare %RegionToken u8 unwrap_ok alloc_region 8\n            Result::Ok buf::io_bytebuf_finish_region spare 4",
        ),
    ] {
        assert_ne!(invalid, source);
        assert_compile_resource_source_reports_code(
            &invalid, CompileTarget::Wasm, "resource.cell.uninit",
        );
    }
}

#[test]
fn a_nested_length_field_is_distinct_from_neighboring_scalars() {
    let wrappers = r#"struct Bounds:
    size %i32
    limit %i32

struct Request:
    prefix %i32
    bounds %Bounds

fn check %impure fn &RegionToken u8 impure fn Request i32 \source\request:
    let b field::get request "bounds"
    scan source field::get b "limit"

"#;
    let source = bounded_read_loop(
        "unwrap_ok fill region_ptr &region 4 65",
        "check &region Request 7 Bounds 6 4",
    )
    .replace("fn inspect ", "#import \"core/field\" as field\n\nfn inspect ")
    .replace("fn main ", &format!("{wrappers}fn main "));
    compile_resource_source_with_target(&source, CompileTarget::Wasm)
        .expect("only the nested limit is read");
    let invalid = source.replace("Request 7 Bounds 6 4", "Request 2 Bounds 3 5");
    assert_compile_resource_source_reports_code(
        &invalid,
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
}

#[test]
fn an_empty_slice_skips_the_conditional_borrow_but_a_nonempty_read_requires_storage() {
    let valid = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/str" as s
#import "alloc/io/bytebuf" as buf

fn main %impure fn void i32 \void:
    let bytes buf::empty
    let text unwrap_ok buf::from_utf8 &bytes 0 0
    buf::free bytes
    s::len text
"#;
    compile_resource_source_with_target(valid, CompileTarget::Wasm)
        .expect("no byte is read from an empty interval");
    let invalid = valid
        .replace(
            "let bytes buf::empty",
            "let region %RegionToken u8 unwrap_ok alloc_region 8\n    let bytes buf::io_bytebuf_finish_region region 1",
        )
        .replace("&bytes 0 0", "&bytes 0 1");
    assert_compile_resource_source_reports_code(
        &invalid,
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
}

#[test]
fn scalar_reads_through_a_borrow_require_the_callers_exact_cell() {
    let setup = r#"let source %MemPtr u8 unwrap_ok region_ptr_at &region 3
    unwrap_ok store source 65"#;
    for body in [
        "inspect region index",
        r#"if:
        flag
        then relay region index false
        else inspect region index"#,
        r#"if:
        flag
        then inspect region index
        else 0"#,
    ] {
        let valid = borrowed_read_program(body, setup);
        compile_resource_source_with_target(&valid, CompileTarget::Wasm)
            .expect("a borrowed read requires only its own initialized byte");
        for invalid in [
            valid.replace("region_ptr_at &region 3", "region_ptr_at &region 1"),
            borrowed_read_program(body, ""),
        ] {
            assert_compile_resource_source_reports_code(
                &invalid,
                CompileTarget::Wasm,
                "resource.cell.uninit",
            );
        }
    }
}

#[test]
fn mutually_recursive_borrowed_reads_retain_each_required_cell() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn first %impure fn &RegionToken u8 impure fn i32 impure fn bool i32 \region\index\again:
    if:
        again
        then second region index false
        else unwrap load %MemPtr u8 unwrap_ok region_ptr_at region 1

fn second %impure fn &RegionToken u8 impure fn i32 impure fn bool i32 \region\index\again:
    if:
        again
        then first region index false
        else unwrap load %MemPtr u8 unwrap_ok region_ptr_at region index

fn run %impure fn bool i32 \again:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    let a %MemPtr u8 unwrap_ok region_ptr_at &region 1
    let b %MemPtr u8 unwrap_ok region_ptr_at &region 3
    unwrap_ok store a 65
    unwrap_ok store b 66
    let value first &region 3 again
    unwrap_ok dealloc_region region
    value

fn main %impure fn void i32 \void:
    run true
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the recursive calls preserve the two initialized positions");
    for write in ["unwrap_ok store a 65", "unwrap_ok store b 66"] {
        assert_compile_resource_source_reports_code(
            &source.replace(write, ""),
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

#[test]
fn mutually_recursive_reads_keep_the_actual_argument_after_reordering() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math/i32/arith" as *

fn first %impure fn &RegionToken u8 impure fn i32 impure fn i32 impure fn bool i32 \region\index\other\again:
    if:
        again
        then second region other index false
        else unwrap load %MemPtr u8 unwrap_ok region_ptr_at region index

fn second %impure fn &RegionToken u8 impure fn i32 impure fn i32 impure fn bool i32 \region\other\index\again:
    if:
        again
        then first region index other false
        else unwrap load %MemPtr u8 unwrap_ok region_ptr_at region index

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    let source %MemPtr u8 unwrap_ok region_ptr_at &region 3
    unwrap_ok store source 65
    let value first &region 3 1 true
    unwrap_ok dealloc_region region
    value
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("only the index argument changes position in the recursive signatures");

    let selected = "second region other index false";
    for invalid in [
        source.replace(selected, "second region index other false"),
        source.replace(selected, "second region other add index 1 false"),
        source.replace("unwrap_ok store source 65", ""),
    ] {
        assert_compile_resource_source_reports_code(
            &invalid,
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

#[test]
fn borrowed_read_requirements_use_the_state_before_each_call() {
    let body = r#"let p %MemPtr u8 unwrap_ok region_ptr_at region index
    unwrap_ok store p 65
    let value inspect region index
    value"#;
    let valid = borrowed_read_program(body, "");
    compile_resource_source_with_target(&valid, CompileTarget::Wasm)
        .expect("the local write establishes the delegated read precondition");
    for invalid in [
        valid.replace(
            "unwrap_ok store p 65\n    let value inspect region index",
            "let value inspect region index\n    unwrap_ok store p 65",
        ),
        valid.replace(
            "let value relay &region 3 true",
            "let value inspect &region 3\n    let _ relay &region 3 true",
        ),
    ] {
        assert_compile_resource_source_reports_code(
            &invalid,
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

#[test]
fn a_local_write_must_dominate_the_delegated_read_on_every_path() {
    let body = r#"let p %MemPtr u8 unwrap_ok region_ptr_at region index
    if:
        flag
        then unwrap_ok store p 65
        else unwrap_ok store p 66
    inspect region index"#;
    let valid = borrowed_read_program(body, "");
    compile_resource_source_with_target(&valid, CompileTarget::Wasm)
        .expect("all paths write the selected byte before calling the reader");
    let invalid = valid.replace("else unwrap_ok store p 66", "else unit")
        .replace("relay &region 3 true", "relay &region 3 false");
    assert_compile_resource_source_reports_code(
        &invalid,
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
}

fn fill_with_extractor(failure: &str) -> String {
    byte_program(
        r#"extract fill second 2 65
    let value unwrap load third"#,
    )
    .replace(
        "fn main ",
        &format!(
            r#"fn extract %fn Result unit str unit \outcome:
    match outcome:
        Result::Ok v: v
        Result::Err _:
            {failure}

fn main "#
        ),
    )
}

fn assert_cached_read_cases(cases: impl IntoIterator<Item = (String, bool)>) {
    use nepl_core::resource::{
        check_resource_initialized_moves_with_summary_cache, ResourceSummaryValueCache,
        ResourceSummaryValueCacheContext,
    };

    let mut cache = ResourceSummaryValueCache::new();
    for (source, readable) in cases {
        let (module, types) = monomorphize_resource_source(&source);
        let resource = lower_hir_module(&module, &types);
        let mut context = ResourceSummaryValueCacheContext::new(7);
        for function in &resource.functions {
            context.insert_source_policy_hash(function.span.file_id, 1);
        }
        let cached = check_resource_initialized_moves_with_summary_cache(
            &resource, &types, &mut cache, &context,
        );
        let fresh = check_resource_initialized_moves(&resource, &types);
        assert_eq!(cached.diagnostics, fresh.diagnostics, "{source}");
        if readable {
            assert!(cached.diagnostics.is_empty(), "{:#?}", cached.diagnostics);
        } else {
            assert!(
                matches!(
                    cached.diagnostics.as_slice(),
                    [ResourceCheckDiagnostic::CellUnavailable {
                        function,
                        operation: ResourceCheckOperation::RawMemoryLoadCell,
                        state: CellState::Uninit,
                        ..
                    }] if function.starts_with("main__")
                ),
                "{:#?}",
                cached.diagnostics
            );
        }
    }
    assert!(
        cache
            .stats()
            .resource_summary_value_initialized_function_check_plan_skip_functions
            > 0
    );
}

#[test]
fn cached_fill_rechecks_the_caller_when_the_extractor_returns_from_a_different_arm() {
    let stop = r#"#intrinsic "unreachable""#;
    // 呼び出し側と関数の型は同一とし、Err で通常復帰するかどうかだけを変える。
    let cases = [(stop, true), (stop, true), ("unit", false), (stop, true)];
    assert_cached_read_cases(cases.map(|(failure, readable)| (fill_with_extractor(failure), readable)));
}

#[test]
fn cached_borrowed_transfer_rechecks_the_tail_when_only_the_count_changes() {
    // 呼び出し側のコードやアドレスの対応を保ち、委譲先の要素数だけを変更する。
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn transfer %impure fn &RegionToken u8 impure fn i32 impure fn &RegionToken u8 unit \src\n\dst:
    unwrap_ok mem_move region_ptr dst region_ptr src n

fn relay %impure fn &RegionToken u8 impure fn &RegionToken u8 unit \dst\src:
    transfer src COUNT dst

fn main %impure fn void i32 \void:
    let src %RegionToken u8 unwrap_ok alloc_region 2
    let dst %RegionToken u8 unwrap_ok alloc_region 2
    unwrap_ok store region_ptr &src 65
    unwrap_ok fill region_ptr &dst 2 88
    relay &dst &src
    let n unwrap load %MemPtr u8 unwrap_ok region_ptr_at &dst 1
    unwrap_ok dealloc_region dst
    unwrap_ok dealloc_region src
    n
"#;
    let cases = [("1", true), ("1", true), ("2", false), ("1", true)];
    assert_cached_read_cases(cases.map(|(count, readable)| (source.replace("COUNT", count), readable)));
}

#[test]
fn checked_fill_tracks_the_variant_that_returns_normally() {
    compile_resource_source_with_target(
        &fill_with_extractor(r#"#intrinsic "unreachable""#),
        CompileTarget::Wasm,
    )
    .expect("only the initialized branch can reach the read");
    assert_compile_resource_source_reports_code(
        &fill_with_extractor("unit"),
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
    for call in [
        "let _ fill second 2 65",
        "let _ unwrap_err fill second 2 65",
        "unwrap_or fill second 2 65 unit",
    ] {
        rejects_byte_read(&format!("{call}\n    let value unwrap load third"));
    }
}

#[test]
fn checked_fill_never_initializes_a_neighbor_or_an_empty_range() {
    for (count, read) in [(2, "first"), (1, "third"), (0, "second")] {
        rejects_byte_read(&format!(
            "unwrap_ok fill second {count} 77\n    let value unwrap load {read}"
        ));
    }
}

#[test]
fn checked_copy_transfers_only_initialized_source_cells_at_call_time() {
    rejects_byte_read(
        r#"unwrap_ok fill dst 3 77
    unwrap_ok store first 10
    unwrap_ok store third 30
    unwrap_ok mem_copy dst first 3
    let value unwrap load at"#,
    );
    rejects_byte_read(
        r#"let earlier store dst 77
    unwrap_ok mem_copy dst first 1
    unwrap_ok earlier
    let value unwrap load dst"#,
    );
    rejects_byte_read(
        r#"let copied mem_copy dst first 1
    unwrap_ok store first 77
    unwrap_ok copied
    let value unwrap load dst"#,
    );
    rejects_byte_read(
        r#"unwrap_ok fill first 1 77
    unwrap_ok mem_move second first 3
    let value unwrap load third"#,
    );
}

#[test]
fn borrowed_transfers_read_the_pre_call_source_and_replace_only_the_destination_interval() {
    let mut source = String::from(r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/option" as *
#import "core/mem" as *

fn transfer %impure fn &RegionToken u8 impure fn &RegionToken u8 unit \dst\src:
    unwrap_ok mem_copy region_ptr dst region_ptr src 1

fn transfer_count %impure fn &RegionToken u8 impure fn i32 impure fn &RegionToken u8 unit \src\n\dst:
    unwrap_ok mem_move region_ptr dst region_ptr src n

fn checked %impure fn &RegionToken u8 impure fn &RegionToken u8 Result unit str \dst\src:
    mem_copy region_ptr dst region_ptr src 1

fn invoke %impure fn &RegionToken u8 impure fn &RegionToken u8 unit \src\dst:
    transfer dst src

fn forward %impure fn &RegionToken u8 impure fn &RegionToken u8 Result unit str \src\dst:
    checked dst src

fn confirm %impure fn &RegionToken u8 impure fn &RegionToken u8 unit \src\dst:
    unwrap_ok forward src dst

fn ignore %impure fn &RegionToken u8 impure fn &RegionToken u8 unit \src\dst:
    let _ forward src dst
    unit

fn invoke_count %impure fn i32 impure fn &RegionToken u8 impure fn &RegionToken u8 unit \n\dst\src:
    transfer_count src n dst
"#);
    let mut entry = String::from("\nfn main %impure fn void i32 \\void:\n");
    let mut expected = Vec::new();
    let first = "region_ptr &dst";
    let second = "%MemPtr u8 unwrap_ok region_ptr_at &dst 1";
    let write = "unwrap_ok store region_ptr &src 65";
    let stale = "unwrap_ok store region_ptr &dst 88";
    let partial = "unwrap_ok fill region_ptr &dst 2 88\n    unwrap_ok store %MemPtr u8 unwrap_ok region_ptr_at &src 1 65";
    for (name, setup, action, address, initialized) in [
        ("written", write, "transfer &dst &src", first, true),
        ("stale", stale, "transfer &dst &src", first, false),
        ("untouched", write, "transfer &dst &src", second, false),
        ("zero", stale, "transfer_count &src 0 &dst", first, true),
        ("gap", partial, "transfer_count &src 2 &dst", first, false),
        ("copied", partial, "transfer_count &src 2 &dst", second, true),
        ("tail", partial, "transfer_count &src 1 &dst", second, true),
        ("confirmed", write, "unwrap_ok checked &dst &src", first, true),
        ("ignored", write, "let _ checked &dst &src", first, false),
        ("overwritten", "let old store region_ptr &dst 88",
            "transfer &dst &src\n    unwrap_ok old", first, false),
        ("delayed", "let pending checked &dst &src",
            "unwrap_ok store region_ptr &src 65\n    unwrap_ok pending", first, false),
        ("forwarded", write, "invoke &src &dst", first, true),
        ("forwarded_stale", stale, "invoke &src &dst", first, false),
        ("outer_checked", write, "confirm &src &dst", first, true),
        ("outer_ignored", write, "ignore &src &dst", first, false),
        ("forwarded_ok", write, "unwrap_ok forward &src &dst", first, true),
        ("forwarded_pending", write, "let _ forward &src &dst", first, false),
        ("forwarded_zero", stale, "invoke_count 0 &dst &src", first, true),
        ("forwarded_gap", partial, "invoke_count 2 &dst &src", first, false),
        ("forwarded_tail", partial, "invoke_count 1 &dst &src", second, true),
    ] {
        entry.push_str(&format!("    let _ check_{name}\n"));
        source.push_str(&format!(r#"
fn check_{name} %impure fn void i32 \void:
    let src %RegionToken u8 unwrap_ok alloc_region 2
    let dst %RegionToken u8 unwrap_ok alloc_region 2
    {setup}
    {action}
    let n unwrap "#));
        if !initialized {
            expected.push(source.len());
        }
        source.push_str(&format!(r#"load {address}
    unwrap_ok dealloc_region dst
    unwrap_ok dealloc_region src
    n
"#));
    }
    source.push_str(&entry);
    source.push_str("    0\n");
    assert_uninitialized_load_positions(&source, &expected);
}

#[test]
fn checked_bulk_requires_a_proven_symbolic_source_prefix_and_success() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "alloc/string/utf8" as { string_utf8_validate_mem }

fn inspect %impure fn i32 i32 \n:
    let source %RegionToken u8 unwrap_ok alloc_region n
    let target %RegionToken u8 unwrap_ok alloc_region n
    let src region_ptr &source
    let dst region_ptr &target
    unwrap_ok fill src n 65
    unwrap_ok mem_copy dst src n
    let _ unwrap_ok string_utf8_validate_mem dst n
    unwrap_ok dealloc_region target
    unwrap_ok dealloc_region source
    0

fn main %impure fn void i32 \void:
    inspect 4
"#;
    for transfer in ["mem_copy", "mem_move"] {
        let valid = source.replace("mem_copy", transfer);
        compile_resource_source_with_target(&valid, CompileTarget::Wasm)
            .expect("the same count is filled, transferred, and validated");
        for invalid in [
            valid.replace("    unwrap_ok fill src n 65\n", ""),
            valid.replace("fill src n 65", "fill dst n 65"),
            valid.replace(&format!("unwrap_ok {transfer}"), &format!("let _ {transfer}")),
        ] {
            assert_ne!(invalid, valid);
            assert_compile_resource_source_reports_code(
                &invalid, CompileTarget::Wasm, "resource.cell.uninit",
            );
        }
    }
}

#[test]
fn literal_utf8_byte_count_survives_same_width_edits_and_empty_values() {
    use nepl_core::resource::{
        check_resource_initialized_moves_with_summary_cache, ResourceSummaryValueCache,
        ResourceSummaryValueCacheContext,
    };

    let template = r#"#entry main
#target core
#no_prelude
#import "core/result" as *
#import "alloc/string/storage" as { string_data_ptr }
#import "alloc/string/utf8" as { string_utf8_validate_mem }

fn main %impure fn void i32 \void:
    let text "あxy"
    let _ unwrap_ok string_utf8_validate_mem string_data_ptr text 5
    0
"#;
    let input = |text: &str, count: i32| {
        template.replace("あxy", text).replace("text 5", &format!("text {count}"))
    };
    let mut cache = ResourceSummaryValueCache::new();
    // 両入力のソース長は同じで、エスケープの復号後はそれぞれ 5 バイトと 4 バイトになる。
    let escaped = r"あ\0";
    assert_eq!(input("あxy", 5).len(), input(escaped, 5).len());
    for (text, count, expected) in [
        ("あxy", 5, true),
        ("あxy", 5, true),
        (escaped, 5, false),
        (escaped, 5, false),
        ("あxy", 5, true),
        (escaped, 4, true),
        ("🙂", 4, true),
        ("🙂", 5, false),
        ("", 0, true),
        ("", 1, false),
    ] {
        let source = input(text, count);
        let (module, types) = monomorphize_resource_source(&source);
        let resource = lower_hir_module(&module, &types);
        let mut context = ResourceSummaryValueCacheContext::new(7);
        for function in &resource.functions {
            context.insert_source_policy_hash(function.span.file_id, 1);
        }
        let fresh = check_resource_initialized_moves(&resource, &types);
        let cached = check_resource_initialized_moves_with_summary_cache(
            &resource, &types, &mut cache, &context,
        );
        assert_eq!(cached.diagnostics, fresh.diagnostics, "{text:?}, {count}");
        let errors = cached.diagnostics.as_slice();
        if expected {
            assert!(errors.is_empty(), "{text:?}, {count}: {errors:#?}");
        } else {
            assert!(matches!(errors, [
                ResourceCheckDiagnostic::CellUnavailable {
                    function,
                    state: CellState::Uninit,
                    operation: ResourceCheckOperation::RawMemoryLoadCell,
                    ..
                }
            ] if function.starts_with("main__")), "{text:?}, {count}: {errors:#?}");
        }
    }
}

#[test]
fn checked_copy_keeps_the_source_string_length() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/str" as s
#import "alloc/string/storage" as { string_data_ptr }
#import "alloc/string/utf8" as { string_utf8_validate_mem }

fn inspect %impure fn str i32 \text:
    let n s::len text
    let region %RegionToken u8 unwrap_ok alloc_region n
    let dst region_ptr &region
    unwrap_ok mem_copy dst string_data_ptr text n
    let _ unwrap_ok string_utf8_validate_mem dst n
    unwrap_ok dealloc_region region
    0

fn main %impure fn void i32 \void:
    inspect "Aあ"
"#;
    // 文字列内部のアドレスを使用できる標準ライブラリと通常の利用側を区別する。
    assert_compile_resource_source_reports_code(
        source, CompileTarget::Wasm, "resource.raw.memory_outside_boundary",
    );
    compile_resource_source_with_raw_boundary(source, CompileTarget::Wasm)
        .expect("the entire UTF-8 prefix is initialized at copy time");
    let ignored = source.replace("unwrap_ok mem_copy", "let _ mem_copy");
    let failure = compile_resource_source_with_raw_boundary(&ignored, CompileTarget::Wasm)
        .expect_err("the destination is uninitialized until the copy succeeds");
    let nepl_core::CoreError::Diagnostics(diagnostics) = failure else {
        panic!("expected initialization diagnostics");
    };
    let read = ignored.find("string_utf8_validate_mem dst n").unwrap();
    assert!(
        diagnostics.iter().any(|d| d.code.as_str() == "resource.cell.uninit"
            && d.primary.span.file_id == FileId(0)
            && d.primary.span.start as usize == read),
        "{diagnostics:#?}",
    );
}

#[test]
fn checked_copy_forwards_success_through_direct_returns_and_immutable_bindings() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/str" as s
#import "alloc/string/storage" as { string_data_ptr }
#import "alloc/string/utf8" as { string_utf8_validate_mem }

fn transfer %impure fn MemPtr u8 impure fn str Result unit str \dst\text:
    mem_copy dst string_data_ptr text s::len text

fn inspect %impure fn str i32 \text:
    let n s::len text
    let region %RegionToken u8 unwrap_ok alloc_region n
    let dst region_ptr &region
    unwrap_ok transfer dst text
    let _ unwrap_ok string_utf8_validate_mem dst n
    unwrap_ok dealloc_region region
    0

fn main %impure fn void i32 \void:
    inspect "Aあ"
"#;
    let operation = "mem_copy dst string_data_ptr text s::len text";
    let checked_here = source
        .replace("fn str Result unit str", "fn str unit")
        .replace(operation, &format!("unwrap_ok {operation}"))
        .replace("unwrap_ok transfer", "transfer");
    let bound = source.replace(
        operation,
        "let pending mem_move dst string_data_ptr text s::len text\n    pending",
    );
    for valid in [source, &checked_here, &bound] {
        compile_resource_source_with_raw_boundary(valid, CompileTarget::Wasm)
            .expect("a confirmed transfer initializes exactly the source byte count");
    }
    for invalid in [
        source.replace("unwrap_ok transfer", "let _ transfer"),
        source.replace(operation, &format!("let _ {operation}\n    Result::Ok unit")),
        source.replace(operation, "mem_copy dst string_data_ptr text 0"),
    ] {
        assert_ne!(invalid, source);
        let error = compile_resource_source_with_raw_boundary(&invalid, CompileTarget::Wasm)
            .expect_err("a discarded, unrelated, or empty transfer cannot initialize the input");
        let nepl_core::CoreError::Diagnostics(diagnostics) = error else {
            panic!("expected initialization diagnostics");
        };
        let read = invalid.find("string_utf8_validate_mem dst n").unwrap();
        assert!(diagnostics.iter().any(|d| d.code.as_str() == "resource.cell.uninit"
            && d.primary.span.file_id == FileId(0)
            && d.primary.span.start as usize == read), "{diagnostics:#?}");
    }
}

#[test]
fn checked_fill_does_not_change_an_unrelated_function_with_the_same_name() {
    compile_resource_source_with_target(
        r#"#entry main
#target core
#import "core/mem" as *

fn fill %fn i32 fn i32 fn i32 i32 \a\b\c: b

fn main %fn void i32 \void:
    fill 9 42 7
"#,
        CompileTarget::Wasm,
    )
    .expect("the selected integer overload is pure");
}

#[test]
fn typed_fill_reports_the_entire_requested_byte_extent_even_when_i32_overflows() {
    for (ty, offset, count, required) in [
        ("u8", 3, 2_147_483_647, 2_147_483_650_u64),
        ("i32", 0, 536_870_912, 2_147_483_648_u64),
        ("i32", 4, 2_147_483_647, 8_589_934_592_u64),
    ] {
        let source = format!(
            r#"#entry main
#target core
#import "core/mem" as *
#import "core/result" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    let at %MemPtr {ty} unwrap_ok region_ptr_at &region {offset}
    let result fill at {count} 7
    unwrap_ok dealloc_region region
    if is_err result 1 0
"#
        );
        let error = compile_resource_source_with_target(&source, CompileTarget::Wasm)
            .expect_err("the required end exceeds the allocation");
        let nepl_core::CoreError::Diagnostics(diagnostics) = error else {
            panic!("expected owner diagnostics");
        };
        let diagnostic = diagnostics
            .iter()
            .find(|d| d.code.as_str() == "resource.owner.unavailable")
            .unwrap_or_else(|| panic!("expected an extent diagnostic: {diagnostics:#?}"));
        assert!(
            diagnostic.message.contains(&format!("{required} bytes")),
            "{diagnostic:#?}"
        );
        assert!(diagnostic.message.contains("8 bytes"), "{diagnostic:#?}");
        assert_eq!(
            diagnostic.primary.span.start as usize,
            source.find("fill at").unwrap()
        );
        let exact = source.replace(
            &format!("at {count} 7"),
            &format!("at {} 7", (8 - offset) / if ty == "u8" { 1 } else { 4 }),
        );
        compile_resource_source_with_target(&exact, CompileTarget::Wasm)
            .expect("the last element ends at the allocation boundary");
    }
}

#[test]
fn only_completed_stores_extend_a_byte_prefix_in_a_loop() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let data %RegionToken u8 unwrap_ok alloc_region 8
    let mut size 0
    let mut reading true
    while reading:
        do:
            if lt size 8:
                then:
                    match store mem_ptr_add region_ptr &data size 65:
                        Result::Ok _: set size add size 1
                        Result::Err _: set reading false
                else: set reading false
    let byte if ge size 4 unwrap load %MemPtr u8 unwrap_ok region_ptr_at &data 3 0
    unwrap_ok dealloc_region data
    byte
"#;
    let check = |source: &str| {
        let (module, types) = monomorphize_resource_source(source);
        let resource = lower_hir_module(&module, &types);
        check_resource_initialized_moves(&resource, &types).diagnostics
    };
    let diagnostics = check(source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    for invalid in [
        source.replace("size 65:", "add size 1 65:"),
        source.replace("set size add size 1", "set size add size 2"),
        source.replace("if lt size 8:", "if ge size 0:"),
        source.replace("Result::Err _: set reading false", "Result::Err _: set size add size 1"),
    ] {
        assert_ne!(source, invalid);
        let diagnostics = check(&invalid);
        assert!(diagnostics.iter().any(|d| matches!(d,
            ResourceCheckDiagnostic::CellUnavailable {
                function, operation: ResourceCheckOperation::RawMemoryLoadCell, ..
            } if function.starts_with("main__")
        )), "expected an uninitialized byte in {invalid}\n{diagnostics:#?}");
    }
}

fn stored_prefix_source(imports: &str, result: &str, finish: &str, read: &str) -> String {
    format!(r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
{imports}#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/result" as *
#import "core/option" as *

fn prepare %impure fn void {result} \void:
    let data %RegionToken u8 unwrap_ok alloc_region 8
    let mut size 0
    let mut reading true
    while reading:
        do:
            if lt size 8:
                then:
                    match store %MemPtr u8 unwrap_ok region_ptr_at &data size 65:
                        Result::Ok _: set size add size 1
                        Result::Err _: set reading false
                else: set reading false
    {finish}

fn main %impure fn void i32 \void:
    {read}
"#)
}

fn check_contiguous_returned_prefix(source: &str) {
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the caller reads only the initialized prefix");
    let gap = source.replace("set size add size 1", "set size add size 2");
    assert_ne!(gap, source);
    assert_compile_resource_source_reports_code(
        &gap, CompileTarget::Wasm, "resource.cell.uninit",
    );
}

#[test]
fn an_exact_return_condition_preserves_only_the_completed_stores() {
    let source = stored_prefix_source(
        "",
        "RegionToken u8",
        r#"if eq size 8:
        then: data
        else:
            unwrap_ok dealloc_region data
            #intrinsic "unreachable""#,
        r#"let data prepare
    let byte unwrap load %MemPtr u8 unwrap_ok region_ptr_at &data 3
    unwrap_ok dealloc_region data
    byte"#,
    );
    check_contiguous_returned_prefix(&source);
    let upper_only = source.replace("if eq size 8:", "if le size 8:");
    assert_ne!(source, upper_only);
    assert_compile_resource_source_reports_code(
        &upper_only, CompileTarget::Wasm, "resource.cell.uninit",
    );
}

#[test]
fn a_returned_storage_and_its_count_must_agree_on_every_nonempty_path() {
    let program = |finish| stored_prefix_source(
        r#"#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/str" as s
"#,
        "ByteBuf",
        finish,
        r#"let bytes prepare
    let text unwrap_ok buf::from_utf8 bytes
    s::len text"#,
    );
    check_contiguous_returned_prefix(&program("buf::io_bytebuf_finish_region data size"));
    let selected = program(r#"if gt size 0:
        then: buf::io_bytebuf_finish_region data size
        else:
            unwrap_ok dealloc_region data
            buf::empty"#);
    check_contiguous_returned_prefix(&selected);
    let missing = program(r#"if gt size 0:
        then: buf::io_bytebuf_finish_region data size
        else: buf::io_bytebuf_finish_region data 1"#);
    assert_compile_resource_source_reports_code(
        &missing, CompileTarget::Wasm, "resource.cell.uninit",
    );
}

#[test]
fn only_a_definite_error_tag_can_exclude_a_returned_owner() {
    let source = stored_prefix_source(
        r#"#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/str" as s
"#,
        "Result ByteBuf i32",
        r#"if gt size 0:
        then: Result::Ok buf::io_bytebuf_finish_region data size
        else: discard data size"#,
        r#"match prepare:
        Result::Ok bytes:
            let text unwrap_ok buf::from_utf8 bytes
            s::len text
        Result::Err _: 0"#,
    );
    let discard = r#"fn discard %impure fn RegionToken u8 impure fn i32 Result ByteBuf i32 \data\size:
    unwrap_ok dealloc_region data
    Result::Err size"#;
    let definite = source.replace("fn prepare", &format!("{discard}\n\nfn prepare"));
    compile_resource_source_with_target(&definite, CompileTarget::Wasm)
        .expect("discard returns Err and does not expose uninitialized storage");
    let conditional = definite.replace(
        "unwrap_ok dealloc_region data\n    Result::Err size",
        r#"if gt size 0:
        then:
            unwrap_ok dealloc_region data
            Result::Err size
        else: Result::Ok buf::io_bytebuf_finish_region data 1"#,
    );
    assert_ne!(definite, conditional);
    assert_compile_resource_source_reports_code(
        &conditional, CompileTarget::Wasm, "resource.cell.uninit",
    );
}

#[test]
fn a_resize_uses_the_bound_on_the_actual_size_at_the_call() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *
#import "core/math/i32/compare" as *
#import "core/field" as field

struct Bounds:
    requested %i32
    other %i32

fn resize %impure fn Bounds i32 \bounds:
    let n field::get bounds "requested"
    if lt n 4:
        then: 0
        else:
            let input %RegionToken u8 unwrap_ok alloc_region 8
            unwrap_ok fill region_ptr &input 4 65
            match realloc_region_bytes_keep input n:
                Result::Ok grown:
                    let p %MemPtr u8 unwrap_ok region_ptr_at &grown 3
                    let value unwrap load p
                    unwrap_ok dealloc_region grown
                    value
                Result::Err failure:
                    let old %RegionToken u8 region_realloc_error_region failure
                    unwrap_ok dealloc_region old
                    0

fn main %impure fn void i32 \void:
    resize Bounds 4 2
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("the projected size covers every byte through offset 3");
    for invalid in [
        source.replace("keep input n:", "keep input field::get bounds \"other\":"),
        source.replace("if lt n 4:", "if lt n 3:"),
        source.replace("&input 4 65", "&input 3 65"),
        source.replace("if lt n 4:", "if lt n 2:")
            .replace("resize Bounds 4 2", "resize Bounds 2 4")
            .replace(
                "match realloc_region_bytes_keep input n:",
                "let mut capacity n\n            let grown_result realloc_region_bytes_keep input capacity\n            set capacity 16\n            match grown_result:",
            ),
    ] {
        assert_ne!(invalid, source);
        assert_compile_resource_source_reports_code(
            &invalid, CompileTarget::Wasm, "resource.cell.uninit",
        );
    }
}

#[test]
fn reallocation_preserves_only_the_initialized_prefix_that_survived_shrinking() {
    let source = r#"#entry main
#target core
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 4
    let p region_ptr &region
    unwrap_ok fill p 4 17
    match realloc_region_bytes_keep region 2:
        Result::Err error:
            unwrap_ok dealloc_region region_realloc_error_region error
            0
        Result::Ok small:
            match realloc_region_bytes_keep small 12:
                Result::Err error:
                    unwrap_ok dealloc_region region_realloc_error_region error
                    0
                Result::Ok grown:
                    let q %MemPtr u8 unwrap_ok region_ptr_at &grown 1
                    let value unwrap load q
                    unwrap_ok dealloc_region grown
                    value
"#;
    for setup in [
        "unwrap_ok fill p 4 17",
        "unwrap_ok store %MemPtr u8 unwrap_ok region_ptr_at &region 1 17\n    unwrap_ok store %MemPtr u8 unwrap_ok region_ptr_at &region 2 23",
    ] {
        let expanded = source.replace("unwrap_ok fill p 4 17", setup);
        compile_resource_source_with_target(&expanded, CompileTarget::Wasm)
            .expect("the first two bytes were retained");
        assert_compile_resource_source_reports_code(
            &expanded.replace("&grown 1", "&grown 2"),
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

#[test]
fn callers_receive_only_the_initialized_prefix_kept_by_a_resizing_function() {
    let source = r#"#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/option" as *
#import "core/result" as *

fn make %impure fn void RegionToken u8 \void:
    let data %RegionToken u8 unwrap_ok alloc_region 8
    unwrap_ok fill region_ptr &data 4 65
    let grown unwrap_ok realloc_region_bytes_keep data 16
    grown

fn main %impure fn void i32 \void:
    let data make
    let ptr %MemPtr u8 unwrap_ok region_ptr_at &data 3
    let byte unwrap load ptr
    unwrap_ok dealloc_region data
    byte
"#;
    let both = source.replace(
        "let grown unwrap_ok realloc_region_bytes_keep data 16\n    grown",
        "match realloc_region_bytes_keep data 16:\n        Result::Ok grown: grown\n        Result::Err e: region_realloc_error_region e",
    );
    assert_ne!(both, source);
    for code in [source, both.as_str()] {
        compile_resource_source_with_target(code, CompileTarget::Wasm)
            .expect("all returning paths preserve the first four initialized bytes");
        for invalid in [
            code.replace("data 16", "data 2"),
            code.replace("&data 4 65", "&data 3 65"),
            code.replace("region_ptr_at &data 3", "region_ptr_at &data 4"),
        ] {
            assert_ne!(code, invalid);
            assert_compile_resource_source_reports_code(
                &invalid, CompileTarget::Wasm, "resource.cell.uninit",
            );
        }
    }
}

#[test]
fn extracting_a_resized_region_requires_the_success_path_to_return() {
    let source = r#"#entry main
#target core
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 4
    unwrap_ok fill region_ptr &region 4 7
    let small unwrap_ok realloc_region_bytes_keep region 2
    let grown unwrap_ok realloc_region_bytes_keep small 12
    let q %MemPtr u8 unwrap_ok region_ptr_at &grown 1
    let value unwrap load q
    unwrap_ok dealloc_region grown
    value
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("only Ok reaches the load");
    assert_compile_resource_source_reports_code(
        &source.replace("&grown 1", "&grown 3"),
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
}

#[test]
fn reallocation_error_preserves_the_old_storage_and_all_initialized_bytes() {
    let source = r#"#entry main
#target core
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let region %RegionToken u8 unwrap_ok alloc_region 4
    let end %MemPtr u8 unwrap_ok region_ptr_at &region 3
    unwrap_ok store end 99
    match realloc_region_bytes_keep region -1:
        Result::Ok next:
            unwrap_ok dealloc_region next
            0
        Result::Err error:
            let saved region_realloc_error_region error
            let q %MemPtr u8 unwrap_ok region_ptr_at &saved 3
            let value unwrap load q
            unwrap_ok dealloc_region saved
            value
"#;
    let forwarded = source
        .replace(
            "fn main ",
            r#"fn carry %fn RegionReallocError u8 RegionReallocError u8 \error:
    error

fn main "#,
        )
        .replace(
            "region_realloc_error_region error",
            "region_realloc_error_region carry carry error",
        );
    for program in [source, &forwarded] {
        compile_resource_source_with_target(program, CompileTarget::Wasm)
            .expect("the failed reallocation retained byte 3");
        assert_compile_resource_source_reports_code(
            &program.replace("&saved 3", "&saved 2"),
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

#[test]
fn selected_pointer_requires_the_read_position_to_be_initialized_on_every_path() {
    let source = r#"#entry main
#indent 4
#target core
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn pick %fn MemPtr u8 fn MemPtr u8 fn bool MemPtr u8 \good\other\guard:
    if:
        guard
        then other
        else good

fn run %impure fn bool i32 \guard:
    let a %RegionToken u8 unwrap_ok alloc_region 8
    let b %RegionToken u8 unwrap_ok alloc_region 8
    let first region_ptr &a
    let second region_ptr &b
    unwrap_ok store first 17
    unwrap_ok store second 99
    let choice pick first second guard
    let value unwrap load choice
    unwrap_ok dealloc_region b
    unwrap_ok dealloc_region a
    value

fn main %impure fn void i32 \void:
    run true
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("either branch supplies an initialized byte");
    assert_compile_resource_source_reports_code(
        &source.replace("unwrap_ok store second 99", ""),
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
    let written = source
        .replace("unwrap_ok store second 99", "")
        .replace(
            "let value unwrap load choice",
            "unwrap_ok store choice 65\n    let value unwrap load choice",
        );
    compile_resource_source_with_target(&written, CompileTarget::Wasm)
        .expect("the write initializes the chosen byte");
    assert_compile_resource_source_reports_code(
        &written.replace("load choice", "load second"),
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
}

#[test]
fn selected_owner_requires_the_read_position_to_be_initialized_on_every_path() {
    let source = r#"#entry main
#indent 4
#target core

#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn choose %fn bool fn RegionReallocError u8 fn RegionReallocError u8 RegionReallocError u8 \left\a\b:
    if:
        left
        then:
            unwrap_ok dealloc_region region_realloc_error_region b
            a
        else:
            unwrap_ok dealloc_region region_realloc_error_region a
            b

fn run %impure fn bool i32 \guard:
    let a %RegionToken u8 unwrap_ok alloc_region 4
    unwrap_ok fill region_ptr &a 4 42
    match realloc_region_bytes_keep a -1:
        Result::Ok fresh:
            unwrap_ok dealloc_region fresh
            0
        Result::Err first:
            let b %RegionToken u8 unwrap_ok alloc_region 4
            unwrap_ok fill region_ptr &b 4 24
            match realloc_region_bytes_keep b -1:
                Result::Ok fresh:
                    unwrap_ok dealloc_region fresh
                    unwrap_ok dealloc_region region_realloc_error_region first
                    0
                Result::Err second:
                    let saved region_realloc_error_region choose guard first second
                    let value unwrap load region_ptr &saved
                    unwrap_ok dealloc_region saved
                    value

fn main %impure fn void i32 \void:
    run false
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasm)
        .expect("either branch supplies an initialized byte");
    assert_compile_resource_source_reports_code(
        &source.replace("unwrap_ok fill region_ptr &b 4 24", ""),
        CompileTarget::Wasm,
        "resource.cell.uninit",
    );
}

#[test]
fn borrowed_mem_ptr_address_preserves_the_non_owning_projection() {
    let source = r#"#entry main
#target core
#import "core/mem" as *
#import "core/mem/internal" as *
#import "core/math" as *

fn address %fn &MemPtr u8 i32 \p:
    mem_ptr_addr p

fn main %fn void i32 \void:
    let p %MemPtr u8 mem_ptr_wrap 64
    sub address &p mem_ptr_addr &p
"#;
    let (hir, types) = typecheck_resource_source(source);
    let resource = lower_hir_module(&hir, &types);
    let coverage = compare_hir_resource_lowering_typed(&hir, &resource, &types);
    assert!(coverage.diagnostics.is_empty(), "{coverage:#?}");
    let address = resource
        .functions
        .iter()
        .find(|f| f.origin_name == "address")
        .expect("borrowed pointer parameter");
    let views = address.blocks.iter().flat_map(|block| &block.ops);
    let fields = views
        .filter_map(|op| match op {
            ResourceOp::RawAddressView {
                source,
                kind: RawAddressViewKind::InternalHelper,
                ..
            } => Some(source.projections.as_slice()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(matches!(
        fields.as_slice(),
        [[PlaceProjection::Deref, PlaceProjection::Field { index: 0, .. }]]
    ), "{}", resource.dump_text());
    let report = check_resource_effect_boundaries_typed(&resource, &types);
    assert!(report.diagnostics.iter().any(|d| matches!(d,
        ResourceEffectBoundaryDiagnostic::RawAddressViewOutsideBoundary {
            function, kind: RawAddressViewKind::InternalHelper, ..
        } if function == &address.name
    )), "{report:#?}");
}

#[test]
fn initialization_of_a_returned_region_is_scoped_to_the_constructed_variant() {
    let source = r#"
#entry main
#target core
#no_prelude
#import "core/mem" as *
#import "core/option" as *
#import "core/result" as *

fn make %impure fn bool Result RegionToken u8 str \enabled:
    let region %RegionToken u8 unwrap_ok alloc_region 8
    if:
        enabled
        then:
            unwrap_ok fill region_ptr &region 4 65
            Result::Ok region
        else:
            unwrap_ok dealloc_region region
            Result::Err "empty"

fn main %impure fn void i32 \void:
    match make true:
        Result::Ok bytes:
            let ptr %MemPtr u8 unwrap_ok region_ptr_at &bytes 3
            let byte %i32 unwrap load ptr
            unwrap_ok dealloc_region bytes
            byte
        Result::Err _:
            0

"#;
    for valid in [
        source.to_owned(),
        source.replace("match make true:", "let result make true\n    match result:"),
    ] {
        compile_resource_source_with_target(&valid, CompileTarget::Wasm)
            .expect("every Ok return initializes bytes 0 through 3");
    }
    for invalid in [
        source.replace("&bytes 3", "&bytes 4"),
        source.replace(
            "unwrap_ok dealloc_region region\n            Result::Err \"empty\"",
            "Result::Ok region",
        ),
        source
            .replace("RegionToken u8 str", "RegionToken u8 RegionToken u8")
            .replace(
                "unwrap_ok dealloc_region region\n            Result::Err \"empty\"",
                "Result::Err region",
            )
            .replace("match make true:", "match make false:")
            .replace("Result::Ok bytes:", "Result::Err bytes:")
            .replace("Result::Err _:\n            0", "Result::Ok rest:\n            unwrap_ok dealloc_region rest\n            0"),
    ] {
        assert_compile_resource_source_reports_code(
            &invalid,
            CompileTarget::Wasm,
            "resource.cell.uninit",
        );
    }
}

#[test]
fn a_nested_payload_keeps_cells_only_on_paths_that_produce_the_same_variant() {
    let source = r#"
#entry main
#target core
#no_prelude
#import "core/result" as *
#import "core/option" as *
#import "core/mem" as *
#import "core/math/i32" as *

enum Slot:
    Empty
    Owned %RegionToken u8

fn make %impure fn bool Result Slot str \choose:
    if choose:
        then: Result::Ok Slot::Empty
        else:
            let region %RegionToken u8 unwrap_ok alloc_region 1
            unwrap_ok store region_ptr &region 65
            Result::Ok Slot::Owned region

fn main %impure fn void i32 \void:
    let value unwrap_ok make false
    match value:
        Slot::Empty: 0
        Slot::Owned region:
            let n unwrap load region_ptr &region
            unwrap_ok dealloc_region region
            n
"#;
    for valid in [
        source.to_owned(),
        source.replace("Result::Ok Slot::Empty", "Result::Err \"no data\""),
    ] {
        compile_resource_source_with_target(&valid, CompileTarget::Wasm)
            .expect("only the path that returns Ok Owned supplies the region");
    }
    for invalid in [
        source.replace("unwrap_ok store region_ptr &region 65", "unit"),
        source.replace(
            "then: Result::Ok Slot::Empty",
            "then: Result::Ok Slot::Owned unwrap_ok alloc_region 1",
        ),
    ] {
        assert_compile_resource_source_reports_code(
            &invalid, CompileTarget::Wasm, "resource.cell.uninit",
        );
    }
}

#[test]
fn a_pointer_bound_from_a_view_reads_only_the_written_slot() {
    let source = r#"#entry main
#target core
#no_prelude
#import "alloc/collections/vec" as *
#import "core/mem" as *
#import "core/result" as *
#import "core/option" as *

fn main %impure fn void i32 \void:
    let v %Vec i32 unwrap_ok push unwrap_ok with_capacity 3 42
    let result %i32 match data_mem_view &v:
        VecDataView::Empty: 0
        VecDataView::Invalid _: 0
        VecDataView::Data data: unwrap load data
    free v
    result
"#;
    assert_uninitialized_load_positions(source, &[]);
    let empty = source.replace("unwrap_ok push unwrap_ok with_capacity 3 42", "unwrap_ok with_capacity 3");
    assert_uninitialized_load_positions(&empty, &[empty.find("load data").unwrap()]);
}
