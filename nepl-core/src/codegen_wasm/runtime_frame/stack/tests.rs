use super::{emit, Runtime, MIN_BYTES};
use alloc::vec::Vec;
use wasm_encoder::{
    CodeSection, EntityType, ExportKind, ExportSection, FunctionSection, ImportSection,
    MemorySection, MemoryType, Module, TypeSection, ValType::I32,
};
use wasmi::{Caller, Engine, Linker, Store, TypedFunc};

struct Heap {
    addresses: Vec<i32>,
    requests: Vec<i32>,
    freed: Vec<(i32, i32)>,
}

struct Stack {
    heap: Store<Heap>,
    enter: TypedFunc<i32, i32>,
    leave: TypedFunc<(i32, i32, i32, i32), ()>,
}

/// 呼び出し時に確保要求と解放を記録し、指定した順にアドレスを返す。
fn stack(addresses: &[i32]) -> Stack {
    let mut types = TypeSection::new();
    types.ty().function([I32], [I32]);
    types.ty().function([I32; 2], []);
    let mut imports = ImportSection::new();
    imports.import("heap", "alloc", EntityType::Function(0));
    imports.import("heap", "free", EntityType::Function(1));
    let mut functions = FunctionSection::new();
    let mut memory = MemorySection::new();
    memory.memory(MemoryType {
        minimum: 1,
        maximum: Some(1),
        memory64: false,
        shared: false,
        page_size_log2: None,
    });
    let mut code = CodeSection::new();
    let runtime = Runtime {
        alloc: 0,
        dealloc: 1,
        enter: 2,
    };
    let globals = emit(
        runtime,
        &Default::default(),
        &mut types,
        &mut functions,
        &mut code,
    );
    let mut exports = ExportSection::new();
    exports.export("enter", ExportKind::Func, runtime.enter);
    exports.export("leave", ExportKind::Func, runtime.enter + 1);
    let mut module = Module::new();
    module
        .section(&types)
        .section(&imports)
        .section(&functions)
        .section(&memory)
        .section(&globals)
        .section(&exports)
        .section(&code);
    let engine = Engine::default();
    let module = wasmi::Module::new(&engine, &module.finish()[..]).unwrap();
    let mut heap = Store::new(
        &engine,
        Heap {
            addresses: addresses.iter().copied().rev().collect(),
            requests: Vec::new(),
            freed: Vec::new(),
        },
    );
    let mut linker = Linker::new(&engine);
    linker
        .func_wrap(
            "heap",
            "alloc",
            |mut caller: Caller<'_, Heap>, size: i32| {
                let heap = caller.data_mut();
                heap.requests.push(size);
                heap.addresses.pop().expect("unexpected allocation")
            },
        )
        .unwrap();
    linker
        .func_wrap(
            "heap",
            "free",
            |mut caller: Caller<'_, Heap>, address: i32, size: i32| {
                caller.data_mut().freed.push((address, size));
            },
        )
        .unwrap();
    let instance = linker
        .instantiate(&mut heap, &module)
        .unwrap()
        .start(&mut heap)
        .unwrap();
    Stack {
        enter: instance.get_typed_func(&heap, "enter").unwrap(),
        leave: instance.get_typed_func(&heap, "leave").unwrap(),
        heap,
    }
}

#[test]
fn nested_calls_restore_exact_capacity_and_only_free_owned_regions() {
    let Stack {
        mut heap,
        enter,
        leave,
    } = stack(&[128, 8192, 24576]);
    let available = MIN_BYTES - 8;
    assert_eq!(enter.call(&mut heap, 8).unwrap(), 128);
    assert_eq!(enter.call(&mut heap, available).unwrap(), 136);
    assert_eq!(enter.call(&mut heap, 8).unwrap(), 8192);
    leave
        .call(&mut heap, (8192, 8, 128 + MIN_BYTES, 0))
        .unwrap();
    leave
        .call(&mut heap, (136, available, 136, available))
        .unwrap();
    assert_eq!(enter.call(&mut heap, 16).unwrap(), 136);
    leave.call(&mut heap, (136, 16, 136, available)).unwrap();
    let large = MIN_BYTES * 2;
    assert_eq!(enter.call(&mut heap, large).unwrap(), 24576);
    leave
        .call(&mut heap, (24576, large, 136, available))
        .unwrap();
    leave.call(&mut heap, (128, 8, 0, 0)).unwrap();
    assert_eq!(heap.data().requests, [MIN_BYTES, MIN_BYTES, large]);
    assert_eq!(
        heap.data().freed,
        [(8192, MIN_BYTES), (24576, large), (128, MIN_BYTES)]
    );
}

#[test]
fn failed_reservation_can_use_the_exact_size_at_the_memory_boundary() {
    let Stack {
        mut heap,
        enter,
        leave,
    } = stack(&[0, 65520]);
    assert_eq!(enter.call(&mut heap, 16).unwrap(), 65520);
    leave.call(&mut heap, (65520, 16, 0, 0)).unwrap();
    assert_eq!(heap.data().requests, [MIN_BYTES, 16]);
    assert_eq!(heap.data().freed, [(65520, 16)]);
}

#[test]
fn failed_or_invalid_reservations_leave_the_callers_region_unchanged() {
    let Stack {
        mut heap,
        enter,
        leave,
    } = stack(&[128, 0, 65528, -8, 0, 0]);
    assert_eq!(enter.call(&mut heap, 8).unwrap(), 128);
    for _ in 0..3 {
        assert!(enter.call(&mut heap, MIN_BYTES).is_err());
    }
    assert!(enter.call(&mut heap, MIN_BYTES - 4).is_err());
    let size = MIN_BYTES - 8;
    assert_eq!(enter.call(&mut heap, size).unwrap(), 136);
    leave.call(&mut heap, (136, size, 136, size)).unwrap();
    leave.call(&mut heap, (128, 8, 0, 0)).unwrap();
    assert_eq!(
        heap.data().requests,
        [
            MIN_BYTES,
            MIN_BYTES,
            MIN_BYTES,
            MIN_BYTES,
            MIN_BYTES,
            MIN_BYTES - 4
        ]
    );
    assert_eq!(heap.data().freed, [(128, MIN_BYTES)]);
}
