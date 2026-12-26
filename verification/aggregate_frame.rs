//! Wasm で集成型を反復間に移す際のアドレスとバイト列のモデル。
#![feature(proc_macro_hygiene)]

use vstd::prelude::*;

verus! {

struct Value {
    source: nat,
    size: nat,
}

spec fn slot(bytes: nat) -> nat {
    if bytes == 0 { 4 } else { ((bytes + 3) / 4) * 4 }
}

proof fn slot_bounds(bytes: nat)
    ensures
        bytes <= slot(bytes) <= bytes + 4,
        slot(bytes) > 0,
        slot(bytes) % 4 == 0,
{
}

/// 先頭から n 個分の退避領域。各値のバイト数と末尾の詰め物を区別する。
spec fn offset(values: Seq<Value>, n: int) -> nat
    recommends 0 <= n <= values.len()
    decreases n
{
    if n <= 0 { 0 } else { offset(values, n - 1) + slot(values[n - 1].size) }
}

proof fn contains(values: Seq<Value>, n: int, i: int)
    requires 0 <= i < n <= values.len(),
    ensures offset(values, i) + values[i].size <= offset(values, n),
    decreases n
{
    slot_bounds(values[n - 1].size);
    if i < n - 1 {
        contains(values, n - 1, i);
    }
}

/// memory.copy は領域の重なりによらず命令開始時のバイト列を転送する。
spec fn transfer(m: Seq<u8>, to: int, from: int, size: int) -> Seq<u8> {
    Seq::new(m.len(), |p: int|
        if to <= p < to + size { m[from + p - to] } else { m[p] })
}

spec fn readable(values: Seq<Value>, end: int) -> bool {
    forall|i: int| 0 <= i < values.len() ==>
        #[trigger] values[i].source + values[i].size <= end
}

/// 退避時に送信元と送信先がいずれも利用可能な範囲内にあることを確認する。
proof fn transfer_bounds(m: Seq<u8>, base: int, end: int, values: Seq<Value>, i: int)
    requires
        0 <= base <= end,
        readable(values, end),
        end + offset(values, values.len() as int) <= m.len() <= 4294967295,
        0 <= i < values.len(),
    ensures ({
        let to = end + offset(values, i);
        let size = offset(values, values.len() as int);
        &&& 0 <= values[i].source <= values[i].source + values[i].size <= end
        &&& end <= to <= to + values[i].size <= end + size <= 4294967295
        &&& base + size <= end + size <= m.len()
    }),
{
    contains(values, values.len() as int, i);
}

spec fn save(m: Seq<u8>, end: int, values: Seq<Value>, n: int) -> Seq<u8>
    recommends 0 <= n <= values.len()
    decreases n
{
    if n <= 0 {
        m
    } else {
        transfer(save(m, end, values, n - 1), end + offset(values, n - 1),
            values[n - 1].source as int, values[n - 1].size as int)
    }
}

proof fn save_keeps_original(m: Seq<u8>, end: int, values: Seq<Value>, n: int, p: int)
    requires 0 <= p < end <= m.len(), 0 <= n <= values.len(),
    ensures
        save(m, end, values, n).len() == m.len(),
        save(m, end, values, n)[p] == m[p],
    decreases n
{
    if n > 0 {
        save_keeps_original(m, end, values, n - 1, p);
    }
}

proof fn save_keeps_value(m: Seq<u8>, end: int, values: Seq<Value>, n: int, i: int, b: int)
    requires
        0 <= i < n <= values.len(),
        0 <= b < values[i].size,
        0 <= end,
        readable(values, end),
        end + offset(values, n) <= m.len(),
    ensures
        save(m, end, values, n).len() == m.len(),
        save(m, end, values, n)[end + offset(values, i) + b] == m[values[i].source + b],
    decreases n
{
    contains(values, n, i);
    if i == n - 1 {
        save_keeps_original(m, end, values, n - 1, values[i].source + b);
    } else {
        contains(values, n - 1, i);
        save_keeps_value(m, end, values, n - 1, i, b);
    }
}

/// 退避した全変数をループ先頭へ移す。転送元の順序や相互の重複には条件を課さない。
proof fn compact(m: Seq<u8>, base: int, end: int, values: Seq<Value>, i: int, b: int)
    requires
        0 <= base <= end,
        readable(values, end),
        end + offset(values, values.len() as int) <= m.len(),
        0 <= i < values.len(),
        0 <= b < values[i].size,
    ensures ({
        let size = offset(values, values.len() as int);
        let saved = save(m, end, values, values.len() as int);
        let result = transfer(saved, base, end, size as int);
        &&& base + offset(values, i) + b < base + size <= m.len()
        &&& result[base + offset(values, i) + b] == m[values[i].source + b]
    }),
{
    contains(values, values.len() as int, i);
    save_keeps_value(m, end, values, values.len() as int, i, b);
}

proof fn compact_keeps_prefix(m: Seq<u8>, base: int, end: int, values: Seq<Value>, p: int)
    requires
        0 <= p < base <= end <= m.len(),
        readable(values, end),
        end + offset(values, values.len() as int) <= m.len(),
    ensures ({
        let saved = save(m, end, values, values.len() as int);
        transfer(saved, base, end, offset(values, values.len() as int) as int)[p] == m[p]
    }),
{
    save_keeps_original(m, end, values, values.len() as int, p);
}

/// 変数が一つのときは退避を省く。外側から受け取った値の領域は基点をまたがない。
proof fn compact_one(m: Seq<u8>, base: int, end: int, value: Value, b: int)
    requires
        0 <= base <= end <= m.len(),
        value.source + value.size <= base || base <= value.source,
        value.source + value.size <= end,
        base % 4 == 0,
        end % 4 == 0,
        0 <= b < value.size,
    ensures ({
        let moved = base <= value.source;
        let result = if moved { transfer(m, base, value.source as int, value.size as int) } else { m };
        let target = if moved { base } else { value.source as int };
        let next = if moved { base + slot(value.size) } else { base };
        &&& target + b < next <= end
        &&& result[target + b] == m[value.source + b]
        &&& forall|p: int| 0 <= p < base ==> result[p] == #[trigger] m[p]
    }),
{
    slot_bounds(value.size);
}

}
