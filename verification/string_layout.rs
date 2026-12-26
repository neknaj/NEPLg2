//! Wasm 版の文字列配置と、検査済み添字を用いる読み出しの算術的な条件。
#![feature(proc_macro_hygiene)]

#[path = "../nepl-core/src/codegen_wasm/string_bounds.rs"]
mod string_bounds;


use vstd::prelude::*;

verus! {
struct StringByteIndex {
    source: int,
    value: int,
}

spec fn checked_index(base: int, length: int, index: int) -> Option<StringByteIndex> {
    if index < 0 || length <= index {
        None
    } else {
        Some(StringByteIndex { source: base, value: index })
    }
}

proof fn checked_index_domain(base: int, length: int, index: int)
    ensures
        checked_index(base, length, index).is_some() <==> 0 <= index < length,
{
}

proof fn checked_read(base: int, length: int, index: int, end: int, witness: StringByteIndex)
    requires
        checked_index(base, length, index) == Some(witness),
        8 <= base,
        base + 4 + length <= end <= 2147483640,
    ensures
        witness.source == base,
        witness.value == index,
        0 <= witness.value < length,
        witness.source + 4 + witness.value == base + 4 + index,
        base + 4 <= witness.source + 4 + witness.value < end,
        0 <= witness.source + 4 + witness.value <= i32::MAX,
{
}
}
