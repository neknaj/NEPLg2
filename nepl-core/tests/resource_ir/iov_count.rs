use super::*;

const RECEIVE: &str = r#"#entry main
#target wasi
#no_prelude
#import "core/mem" as *
#import "core/mem/raw" as *
#import "core/mem/allocator" as *
#import "core/math/i32/arith" as *
#import "core/math/i32/compare" as *
#import "core/result" as *

#extern "wasi_snapshot_preview1" "fd_read" fn read_into %impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32

fn receive %impure fn i32 impure fn i32 impure fn i32 impure fn i32 Result i32 i32 \iov\count\dst\limit:
    if eq limit 0:
        then: Result::Ok 0
        else:
            store_i32 iov dst
            store_i32 add iov 4 limit
            store_i32 count 0
            let status read_into 0 iov 1 count
            if ne status 0:
                then: Result::Err status
                else:
                    let n load_i32 count
                    if lt n 0:
                        then: Result::Err 1
                        else: Result::Ok n

"#;

fn check_iov_reads(input: &str) -> Vec<ResourceCheckDiagnostic> {
    let (module, types) = typecheck_resource_source_with_target(input, CompileTarget::Wasi);
    let resource = lower_hir_module(&module, &types);
    check_resource_initialized_moves(&resource, &types).diagnostics
}

const READ_ONE: &str = r#"
fn main %impure fn void i32 \void:
    let data alloc_raw 8
    let iov alloc_raw 8
    let count alloc_raw 4
    let response receive iov count data 8
    let byte match response:
        Result::Err _: 0
        Result::Ok n:
            if gt n 0:
                then: load_u8 data
                else: 0
    dealloc_raw count 4
    dealloc_raw iov 8
    dealloc_raw data 8
    byte
"#;

#[test]
fn an_iov_read_guarantees_only_the_returned_byte_count_in_the_success_arm() {
    let source = format!("{RECEIVE}{READ_ONE}");
    let diagnostics = check_iov_reads(&source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let direct = source.replace(
        "let response receive iov count data 8\n    let byte match response:",
        "let byte match receive iov count data 8:",
    );
    assert_ne!(direct, source);
    let diagnostics = check_iov_reads(&direct);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    for invalid in [
        source.replace("Result::Ok 0", "Result::Ok 1"),
        source.replace("else: Result::Ok n", "else: Result::Ok limit"),
        source.replace("load_u8 data", "load_i32 data"),
        source.replace("Result::Err _: 0", "Result::Err _: load_u8 data"),
        direct.replace("if gt n 0:", "if ge n 0:"),
        direct.replace("if gt n 0:", "if gt count 0:"),
    ] {
        let diagnostics = check_iov_reads(&invalid);
        assert!(diagnostics.iter().any(|d| matches!(d,
            ResourceCheckDiagnostic::CellUnavailable { function, .. }
                if function.starts_with("main__")
        )), "expected an uninitialized input read in {invalid}\n{diagnostics:#?}");
    }
}

#[test]
fn forwarded_iov_reads_require_the_descriptor_and_returned_count_at_the_call_site() {
    let forwarded = RECEIVE.replace("fn receive ", r#"fn forward %impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32 \fd\iov\count\out:
    read_into fd iov count out

fn delegate %impure fn i32 impure fn i32 i32 \out\iov:
    forward 0 iov 1 out

fn receive "#);
    let direct = format!("{forwarded}{READ_ONE}")
        .replace("let status read_into", "let status forward");
    let nested = direct.replace("forward 0 iov 1 count", "delegate count iov");
    assert_ne!(direct, nested);
    for source in [&direct, &nested] {
        let diagnostics = check_iov_reads(source);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    }
    for invalid in [
        nested.replace("forward 0 iov 1 out", "forward 0 iov 0 out"),
        nested.replace("if gt n 0:", "if ge n 0:"),
        nested.replace("load_u8 data", "load_i32 data"),
        nested.replace("Result::Err _: 0", "Result::Err _: load_u8 data"),
        nested.replace(
            "read_into fd iov count out",
            "let status read_into fd iov count out\n    store_i32 out 4\n    status",
        ),
    ] {
        assert_ne!(invalid, nested);
        let diagnostics = check_iov_reads(&invalid);
        assert!(diagnostics.iter().any(|d| matches!(d,
            ResourceCheckDiagnostic::CellUnavailable {
                function, operation: ResourceCheckOperation::RawMemoryLoadCell, ..
            } if function.starts_with("main__")
        )), "expected an uninitialized input read in {invalid}\n{diagnostics:#?}");
    }
}

#[test]
fn wasi_fd_read_returns_a_buffer_with_only_the_received_bytes() {
    let source = r#"#entry main
#target wasi
#no_prelude
#import "core/result" as *
#import "std/fs/read/fd" as fd
#import "alloc/io/bytebuf" as buf
#import "alloc/io/bytebuf" as { ByteBuf }
#import "core/str" as text

fn main %impure fn void i32 \void:
    match fd::fs_read_fd_bytes 0:
        Result::Ok bytes:
            let value unwrap_ok buf::from_utf8 bytes
            text::len value
        Result::Err _: 0
"#;
    compile_resource_source_with_target(source, CompileTarget::Wasi)
        .expect("the returned owner and length describe the bytes read from the file");
}

fn bounded_receive() -> String {
    RECEIVE
        .replace("#import \"core/result\" as *", "#import \"core/result\" as *\n#import \"core/math/bool\" as *")
        .replace("if lt n 0:", "if or lt n 0 gt n limit:")
}

#[test]
fn counted_appends_require_the_same_prefix_on_every_iteration() {
    let receive = bounded_receive();
    let source = format!("{receive}{}", r#"
fn main %impure fn void i32 \void:
    let data alloc_raw 8
    let iov alloc_raw 8
    let count alloc_raw 4
    let mut used 0
    let mut done 0
    while eq done 0:
        do:
            let room sub 8 used
            let tail add data used
            match receive iov count tail room:
                Result::Err _: set done 1
                Result::Ok n:
                    if eq n 0:
                        then: set done 1
                        else: set used add used n
    let byte if ge used 4 load_i32 data 0
    dealloc_raw count 4
    dealloc_raw iov 8
    dealloc_raw data 8
    byte
"#);
    let diagnostics = check_iov_reads(&source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    for invalid in [
        source.replace("let tail add data used", "let tail add data add used 1"),
        source.replace("let tail add data used", "let tail if eq used 0 data add data add used 1"),
        source.replace("set used add used n", "set used add used add n 1"),
        source.replace("Result::Err _: set done 1", "Result::Err _:\n                    set used add used 1\n                    set done 1"),
        source.replace("ge used 4", "gt used 0"),
        source.replace("if or lt n 0 gt n limit:", "if lt n 0:"),
    ] {
        assert_ne!(source, invalid);
        let diagnostics = check_iov_reads(&invalid);
        assert!(diagnostics.iter().any(|d| matches!(d,
            ResourceCheckDiagnostic::CellUnavailable {
                function, operation: ResourceCheckOperation::RawMemoryLoadCell, ..
            } if function.starts_with("main__")
        )), "expected an uninitialized input read in {invalid}\n{diagnostics:#?}");
    }
}

#[test]
fn a_growing_buffer_must_retain_the_written_prefix_on_both_return_paths() {
    // 領域の再確保とオフセット付きの型付きポインタは、格納する要素型を
    // 確定した後の Resource IR で、呼び出し先の要約とともに検査する。
    let check = |source: &str| {
        let (module, types) = monomorphize_resource_source_with_target(source, CompileTarget::Wasi);
        let resource = lower_hir_module(&module, &types);
        check_resource_initialized_moves(&resource, &types).diagnostics
    };
    let receive = bounded_receive().replace(
        "#import \"core/result\" as *",
        "#import \"core/result\" as *\n#import \"core/mem/internal\" as *\n#import \"core/option\" as *",
    );
    let source = format!("{receive}{}", r#"
fn main %impure fn void i32 \void:
    let mut cap 8
    let mut data %RegionToken u8 unwrap_ok alloc_region cap
    let iov alloc_raw 8
    let count alloc_raw 4
    let mut used 0
    let mut done 0
    while eq done 0:
        do:
            if eq used cap:
                then:
                    let next mul cap 2
                    if gt next cap:
                        then:
                            match realloc_region_bytes_keep data next:
                                Result::Err error:
                                    set data region_realloc_error_region error
                                    set done 1
                                Result::Ok grown:
                                    set data grown
                                    set cap next
                        else: set done 1
                else: unit
            if eq done 0:
                then:
                    let room sub cap used
                    let tail mem_ptr_add region_ptr &data used
                    match receive iov count mem_ptr_addr tail room:
                        Result::Err _: set done 1
                        Result::Ok n:
                            if eq n 0:
                                then: set done 1
                                else: set used add used n
                else: unit
    let byte if ge used 4 unwrap load %MemPtr u8 unwrap_ok region_ptr_at &data 3 0
    dealloc_raw count 4
    dealloc_raw iov 8
    unwrap_ok dealloc_region data
    byte
"#);
    let diagnostics = check(&source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    for invalid in [
        source.replace("realloc_region_bytes_keep data next:", "realloc_region_bytes_keep data 1:"),
        source.replace("let tail mem_ptr_add region_ptr &data used", "let tail mem_ptr_add region_ptr &data add used 1"),
        source.replace(
            "set data grown",
            "unwrap_ok dealloc_region grown\n                                    set data unwrap_ok alloc_region next",
        ),
    ] {
        assert_ne!(source, invalid);
        let diagnostics = check(&invalid);
        assert!(diagnostics.iter().any(|d| matches!(d,
            ResourceCheckDiagnostic::CellUnavailable {
                function, operation: ResourceCheckOperation::RawMemoryLoadCell, ..
            } if function.starts_with("main__")
        )), "expected an uninitialized input read in {invalid}\n{diagnostics:#?}");
    }
}

/// 先頭の 8 バイトの領域は既存のフィクスチャと同じである。
/// 追加の要素も同じ領域を指す。長さを省く場合はポインタだけを格納する。
fn array(
    operation: ExternalIoOp,
    count: Option<i32>,
    extra: &[(usize, Option<i32>)],
) -> (ResourceModule, TypeCtx) {
    let (mut module, types) = external_io_iov_owner_resource_with_iov_storage(operation, 8, 8, 24);
    let ops = &mut module.functions[0].blocks[0].ops;
    let call = ops
        .iter()
        .position(|op| matches!(op, ResourceOp::Call { .. }))
        .unwrap();
    let ResourceOp::Call { args, .. } = &ops[call] else {
        unreachable!()
    };
    let iovs = args[1].clone();
    let counter = args[2].clone();
    let payload = ops
        .iter()
        .find_map(|op| match op {
            ResourceOp::RawAddressView { target, .. } => Some(target.clone()),
            _ => None,
        })
        .unwrap();
    for op in &mut ops[..call] {
        if let ResourceOp::Expr { kind, output, .. } = op {
            if *output == counter {
                *kind = count.map_or(ResourceExprKind::Literal, ResourceExprKind::LiteralI32);
            }
        }
    }
    let mut stores = Vec::new();
    for &(index, bytes) in extra {
        let length = bytes.map(|len| {
            let output = Place::temporary(ResourceId(100 + stores.len()), types.i32());
            stores.push(ResourceOp::Expr {
                kind: ResourceExprKind::LiteralI32(len),
                output: output.clone(),
                ty: types.i32(),
                span: Span::dummy(),
            });
            output
        });
        let mut store = |offset: usize, value: Place| {
            let cell = iovs.clone().with_projection(
                PlaceProjection::StorageOffset(ResourceOffset::Known(index * 8 + offset)),
                types.i32(),
            );
            stores.push(ResourceOp::RawMemory {
                operation: RawMemoryOp::Store,
                output: Place::temporary(ResourceId(100 + stores.len()), types.unit()),
                args: vec![cell, value],
                span: Span::dummy(),
            });
        };
        store(0, payload.clone());
        if let Some(len) = length {
            store(4, len);
        }
    }
    ops.splice(call..call, stores);
    (module, types)
}

fn expect_owner(
    operation: ExternalIoOp,
    count: Option<i32>,
    extra: &[(usize, Option<i32>)],
    ok: bool,
) {
    let (module, types) = array(operation, count, extra);
    let report = check_resource_owner_obligations(&module, &types);
    if ok {
        assert!(report.diagnostics.is_empty(), "{operation:?} {count:?} {extra:?}: {:#?}", report.diagnostics);
    } else {
        assert!(report.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            ResourceOwnerDiagnostic::OwnerUnavailable {
                operation: ResourceOwnerOperation::ExternalIoPayloadExtent,
                ..
            }
        )), "{operation:?} {count:?} {extra:?}: {:#?}", report.diagnostics);
    }
}

#[test]
fn count_selects_only_the_requested_payloads_in_both_directions() {
    for operation in [ExternalIoOp::FdRead, ExternalIoOp::FdWrite] {
        expect_owner(operation, Some(1), &[(1, Some(9))], true);
        expect_owner(operation, Some(2), &[(1, Some(9))], false);
        expect_owner(operation, Some(2), &[(1, Some(8)), (2, Some(9))], true);
        expect_owner(operation, Some(3), &[(1, Some(8)), (2, Some(9))], false);
        expect_owner(operation, None, &[(1, Some(9))], false);
    }
}

#[test]
fn a_later_store_does_not_prove_an_earlier_descriptor_was_initialized() {
    let extra = [(2, Some(8))];
    expect_owner(ExternalIoOp::FdRead, Some(3), &extra, false);
    let (module, types) = array(ExternalIoOp::FdRead, Some(3), &extra);
    let report = check_resource_initialized_moves(&module, &types);
    assert!(report.diagnostics.iter().any(|diagnostic| matches!(
        diagnostic,
        ResourceCheckDiagnostic::CellUnavailable {
            operation: ResourceCheckOperation::RawMemoryLoadCell,
            state: CellState::Uninit,
            place,
            ..
        } if matches!(place.projections.as_slice(), [
            PlaceProjection::StorageOffset(ResourceOffset::Known(8)), PlaceProjection::Deref
        ])
    )), "{:#?}", report.diagnostics);
}

#[test]
fn read_checks_descriptor_lengths_only_inside_the_array() {
    for count in [1, 2] {
        let (module, types) = array(ExternalIoOp::FdRead, Some(count), &[(1, None)]);
        let report = check_resource_initialized_moves(&module, &types);
        assert_eq!(report.diagnostics.is_empty(), count == 1, "{:#?}", report.diagnostics);
        if count == 2 {
            assert!(report.diagnostics.iter().any(|diagnostic| matches!(
                diagnostic,
                ResourceCheckDiagnostic::CellUnavailable {
                    operation: ResourceCheckOperation::RawMemoryLoadCell,
                    state: CellState::Uninit,
                    place,
                    ..
                } if matches!(place.projections.as_slice(), [
                    PlaceProjection::StorageOffset(ResourceOffset::Known(12)), PlaceProjection::Deref
                ])
            )), "{:#?}", report.diagnostics);
        }
    }
}

#[test]
fn a_mem_ptr_parameter_keeps_its_offset_through_an_iov_write() {
    let source = r#"#entry main
#target wasi
#no_prelude
#import "core/mem" as *
#import "core/result" as *
#import "core/mem/internal" as *
#import "core/mem/raw" as *
#import "core/math/i32/arith" as *

#extern "wasi_snapshot_preview1" "fd_write" fn submit %impure fn i32 impure fn i32 impure fn i32 impure fn i32 i32

fn send %impure fn &RegionToken u8 impure fn MemPtr u8 impure fn i32 i32 \scratch\data\length:
    let iov mem_ptr_addr region_ptr scratch
    let address mem_ptr_addr data
    store_i32 iov address
    store_i32 add iov 4 length
    let count add iov 8
    store_i32 count 0
    submit 1 iov 1 count

fn relay %impure fn &RegionToken u8 impure fn MemPtr u8 impure fn i32 impure fn i32 i32 \iov\data\length\written:
    let start mem_ptr_add data written
    send iov start length

fn main %impure fn void i32 \void:
    let scratch %RegionToken u8 unwrap_ok alloc_region 12
    let input %RegionToken u8 unwrap_ok alloc_region 4
    unwrap_ok fill region_ptr &input 4 65
    let status relay &scratch region_ptr &input 3 1
    unwrap_ok dealloc_region input
    unwrap_ok dealloc_region scratch
    status
"#;
    // 呼び出し元の 4 バイトのうち、変位 1 から使用できるのは 3 バイトである。
    // 変位を保持しつつ、送信先に領域の解放義務を渡さない。
    for body in [
        "send iov mem_ptr_add data written length",
        "let start mem_ptr_add data written\n    send iov start length",
        "let mut start data\n    set start mem_ptr_add data written\n    send iov start length",
    ] {
        let valid = source.replace("let start mem_ptr_add data written\n    send iov start length", body);
        let invalid = valid.replace("input 3 1", "input 4 1");
        assert_ne!(valid, invalid);
        let check = |program: &str| {
            let (module, types) = monomorphize_resource_source_with_target(program, CompileTarget::Wasi);
            let resource = lower_hir_module(&module, &types);
            check_resource_owner_obligations(&resource, &types).diagnostics
        };
        let diagnostics = check(&valid);
        assert!(diagnostics.is_empty(), "{body}\n{diagnostics:#?}");
        let diagnostics = check(&invalid);
        assert!(diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            ResourceOwnerDiagnostic::OwnerUnavailable {
                operation: ResourceOwnerOperation::ExternalIoPayloadExtent,
                extent_mismatch: Some(mismatch),
                ..
            } if mismatch.required_bytes == 5 && mismatch.available_bytes == 4
        )), "{body}\n{diagnostics:#?}");
    }
}

#[test]
fn zero_count_does_not_read_the_uninitialized_write_payload() {
    for count in [0, 1] {
        let (module, types) = array(ExternalIoOp::FdWrite, Some(count), &[]);
        let report = check_resource_initialized_moves(&module, &types);
        assert_eq!(report.diagnostics.is_empty(), count == 0, "{:#?}", report.diagnostics);
    }
}

#[test]
fn deferred_wrapper_uses_the_callers_zero_count() {
    let (mut module, types) = fd_write_wrapper_owner_resource(false);
    let ops = &mut module.functions.last_mut().unwrap().blocks[0].ops;
    for op in ops {
        if let ResourceOp::Call { args, .. } = op {
            args[2] = Place::i32_constant(0, types.i32());
        }
    }
    let report = check_resource_owner_obligations(&module, &types);
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

#[test]
fn very_large_known_counts_do_not_allocate_a_descriptor_list() {
    for count in [i32::MAX / 8 + 1, i32::MAX, -1] {
        let (module, types) = array(ExternalIoOp::FdRead, Some(count), &[]);
        let report = check_resource_owner_obligations(&module, &types);
        let required = u64::from(count as u32) * 8;
        assert!(report.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            ResourceOwnerDiagnostic::OwnerUnavailable {
                operation: ResourceOwnerOperation::ExternalIoPayloadExtent,
                extent_mismatch: Some(mismatch),
                ..
            } if mismatch.required_bytes == required && mismatch.available_bytes == 24
        )), "{count}: {:#?}", report.diagnostics);
    }
}

#[test]
fn descriptor_indexes_are_relative_to_the_subarray_base() {
    for count in [1, 2] {
        let (mut module, types) = array(
            ExternalIoOp::FdRead,
            Some(count),
            &[(1, Some(8)), (2, Some(9))],
        );
        for op in &mut module.functions[0].blocks[0].ops {
            if let ResourceOp::Call { args, .. } = op {
                args[1] = args[1].clone().with_projection(
                    PlaceProjection::StorageOffset(ResourceOffset::Known(8)),
                    types.i32(),
                );
            }
        }
        let report = check_resource_owner_obligations(&module, &types);
        if count == 1 {
            assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
        } else {
            assert!(report.diagnostics.iter().any(|diagnostic| matches!(
                diagnostic,
                ResourceOwnerDiagnostic::OwnerUnavailable {
                    operation: ResourceOwnerOperation::ExternalIoPayloadExtent,
                    extent_mismatch: Some(mismatch),
                    ..
                } if mismatch.required_bytes == 9 && mismatch.available_bytes == 8
            )), "{:#?}", report.diagnostics);
        }
    }
}
