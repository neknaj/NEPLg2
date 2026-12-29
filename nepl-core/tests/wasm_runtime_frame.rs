mod harness;

use harness::compile_src;
use wasmi::{Engine, Linker, Module, Store};

fn word(bytes: &[u8], offset: usize) -> usize {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize
}

/// 一時領域と Vec の領域が同じヒープに混在する。反復後も保持した要素を
/// 読めることと、復帰後に全区画が一つの空き領域に戻ることを確認する。
#[test]
fn recursive_and_indirect_aggregate_results_release_only_their_frames() {
    let bytes = compile_src(
        r#"#target core
#entry main
#indent 4
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/math/i32" as *
#import "core/field" as field
#import "core/result" as *
#import "core/option" as *
#import "core/traits/copy" as *

struct Pair:
    left %i32
    right %i32

impl Clone for Pair:
    fn clone %fn &Pair Pair \p:
        *p

impl Copy for Pair:
    fn copy_mark %fn Pair Pair \p:
        p

fn advance %fn Pair Pair \p:
    Pair field::get p "right" add field::get p "left" 1

fn apply %fn fn Pair Pair fn Pair Pair \f\p:
    f p

fn repeat_step %fn i32 fn Pair Pair \n\p:
    if eq n 0:
        then: p
        else: repeat_step sub n 1 advance p

fn main %impure fn void i32 \void:
    let values %Vec i32 unwrap_ok v::with_capacity 1
    let kept unwrap_ok v::push values 17
    let mut pair Pair 3 5
    let before pair
    field::put pair "left" 7
    let mut i 0
    while lt i 200:
        do:
            let buf %Vec i32 unwrap_ok v::with_capacity 1
            let tmp unwrap_ok v::push buf i
            set pair apply @advance pair
            v::free tmp
            set i add i 1
    let after repeat_step 4 pair
    let retained unwrap v::get &kept 0
    v::free kept
    let left %i32 field::get after "left"
    let right %i32 field::get after "right"
    add add field::get before "left" retained add mul 10 left right
"#,
    );
    let engine = Engine::default();
    let module = Module::new(&engine, &bytes[..]).unwrap();
    let mut store = Store::new(&engine, ());
    let instance = Linker::new(&engine)
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    let main = instance.get_typed_func::<(), i32>(&store, "main").unwrap();
    let memory = instance.get_memory(&store, "memory").unwrap();
    let initial = memory.data(&store);
    let start = (word(initial, 0).max(8) + 7) & !7;
    let mut previous_end = None;
    for _ in 0..3 {
        assert_eq!(main.call(&mut store, ()).unwrap(), 3 + 17 + 10 * 109 + 107);
        let data = memory.data(&store);
        let end = word(data, 0);
        assert_eq!(word(data, 4), start);
        assert_eq!(word(data, start), end - start);
        assert_eq!(word(data, start + 4), 0);
        if let Some(previous) = previous_end {
            assert_eq!(end, previous);
        }
        previous_end = Some(end);
    }
}

/// 外部に返した集成型の領域は次の呼び出しで再利用しない。
#[test]
fn exported_aggregate_keeps_its_original_signature_and_storage() {
    let bytes = compile_src(
        r#"#target core
#entry main
#indent 4
#no_prelude
#import "alloc/collections/vec" as v
#import "alloc/collections/vec" as { Vec }
#import "core/result" as *
#import "core/traits/copy" as *

struct Cell:
    value %i32

fn main %impure fn i32 Cell \n:
    let buf %Vec i32 unwrap_ok v::with_capacity 1
    v::free buf
    Cell n
"#,
    );
    let engine = Engine::default();
    let module = Module::new(&engine, &bytes[..]).unwrap();
    let mut store = Store::new(&engine, ());
    let instance = Linker::new(&engine)
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    let main = instance.get_typed_func::<i32, i32>(&store, "main").unwrap();
    let a = main.call(&mut store, 13).unwrap() as usize;
    let b = main.call(&mut store, 37).unwrap() as usize;
    let memory = instance.get_memory(&store, "memory").unwrap();
    assert_ne!(a, b);
    assert_eq!(word(memory.data(&store), a), 13);
    assert_eq!(word(memory.data(&store), b), 37);
}

/// ソースに明示した解放がなくても、暗黙の確保と対になる関数を保持する。
/// 数値だけを渡すホスト関数の索引は、内部関数と同じ番号空間にある。
#[test]
fn implicit_allocation_keeps_the_runtime_pair_after_scalar_imports() {
    let bytes = compile_src(
        r#"#target core
#entry main
#indent 4
#no_prelude
#import "core/mem/allocator" as *
#import "core/field" as field
#extern "env" "visit" fn visit %impure fn i32 i32

struct Cell:
    value %i32

fn cell %fn i32 Cell \n:
    Cell n

fn main %impure fn void i32 \void:
    field::get cell visit 37 "value"
"#,
    );
    let engine = Engine::default();
    let module = Module::new(&engine, &bytes[..]).unwrap();
    let mut store = Store::new(&engine, ());
    let mut linker = Linker::new(&engine);
    linker.func_wrap("env", "visit", |x: i32| x + 5).unwrap();
    let instance = linker
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    let main = instance.get_typed_func::<(), i32>(&store, "main").unwrap();
    let memory = instance.get_memory(&store, "memory").unwrap();
    let start = (word(memory.data(&store), 0).max(8) + 7) & !7;
    assert_eq!(main.call(&mut store, ()).unwrap(), 42);
    let data = memory.data(&store);
    assert_eq!(word(data, 4), start);
    assert_eq!(word(data, start), word(data, 0) - start);
}

/// 集成型の局所変数を保持したままホストへ戻り、ホストから同じ関数を呼び出す。
/// 内側の再帰で個々の区画を使い切った後も、すべての親の値を読み出せる。
#[test]
fn reentry_and_deep_recursion_preserve_live_values_across_regions() {
    let bytes = compile_src(
        r#"#target core
#entry main
#indent 4
#no_prelude
#import "core/mem/allocator" as *
#import "core/math/i32" as *
#import "core/field" as field
#extern "env" "visit" fn visit %impure fn i32 i32

struct Entry:
    depth %i32
    value %i32
    tag %i32
    weight %i32
    index %i32
    count %i32

fn entry %fn i32 Entry \n:
    Entry n 2 3 4 5 6

fn walk %impure fn i32 i32 \n:
    let saved entry n
    let child if eq n 0 0 walk sub n 1
    add child field::get saved "depth"

fn main %impure fn i32 i32 \n:
    let saved entry n
    let nested if eq n 0 walk 256 visit 0
    add nested field::get saved "depth"
"#,
    );
    let engine = Engine::default();
    let module = Module::new(&engine, &bytes[..]).unwrap();
    let mut store = Store::new(&engine, 0);
    let mut linker = Linker::new(&engine);
    linker
        .func_wrap("env", "visit", |mut caller: wasmi::Caller<'_, i32>, n: i32| {
            *caller.data_mut() += 1;
            let f = caller.get_export("main").unwrap().into_func().unwrap();
            f.typed::<i32, i32>(&caller).unwrap().call(&mut caller, n).unwrap()
        })
        .unwrap();
    let instance = linker
        .instantiate(&mut store, &module)
        .unwrap()
        .start(&mut store)
        .unwrap();
    let main = instance.get_typed_func::<i32, i32>(&store, "main").unwrap();
    let memory = instance.get_memory(&store, "memory").unwrap();
    let start = (word(memory.data(&store), 0).max(8) + 7) & !7;
    for n in [17, 61, 1027] {
        assert_eq!(main.call(&mut store, n).unwrap(), n + 256 * 257 / 2);
        let data = memory.data(&store);
        assert_eq!(word(data, 4), start);
        assert_eq!(word(data, start), word(data, 0) - start);
        assert_eq!(word(data, start + 4), 0);
    }
    assert_eq!(*store.data(), 3);
}

#[test]
fn scalar_functions_do_not_reserve_a_frame() {
    let bytes = harness::compile_src_with_options(
        r#"#target core
#entry main
#indent 4
#no_prelude
#import "core/mem/allocator" as * with tests
fn main %impure fn void bool \void:
    coalesces_adjacent_blocks false
"#,
        nepl_core::compiler::CompileOptions {
            test_mode: true,
            ..Default::default()
        },
    );
    for payload in wasmparser::Parser::new(0).parse_all(&bytes) {
        assert!(!matches!(payload.unwrap(), wasmparser::Payload::GlobalSection(_)));
    }
}
