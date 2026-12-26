//! NEPL のアロケータが管理するヒープ末尾とページ数の算術モデル。
#![feature(proc_macro_hygiene)]

use vstd::prelude::*;

verus! {

spec fn floor_address(heap: int) -> int {
    if heap < 8 { 8 } else { heap }
}

/// ヘッダーと整列分を含めたブロック長を用いる。
fn heap_end(heap: i32, total: i32) -> (result: Option<i32>)
    requires
        16 <= total <= 2147483640,
        total % 8 == 0,
    ensures
        match result {
            Some(end) => {
                &&& 0 <= heap
                &&& floor_address(heap as int) <= end - total < floor_address(heap as int) + 8
                &&& (end - total) % 8 == 0
                &&& end % 8 == 0
                &&& 8 <= end - total < end - total + 8 < end <= 2147483640
            },
            None => heap < 0 || floor_address(heap as int) + total > 2147483640,
        },
{
    if heap < 0 || heap > 2147483640 {
        return None;
    }
    let base = if heap < 8 { 8i32 } else { heap };
    let start = ((base + 7) / 8) * 8;
    if total > 2147483640 - start {
        None
    } else {
        Some(start + total)
    }
}

fn block_size(size: i32) -> (total: i32)
    requires 1 <= size <= 2147483632,
    ensures
        size + 8 <= total < size + 16,
        16 <= total <= 2147483640,
        total % 8 == 0,
{
    ((size + 8 + 7) / 8) * 8
}

fn extra_pages(end: i32, current: i32) -> (pages: i32)
    requires
        8 <= end <= 2147483640,
        0 <= current <= 65536,
    ensures
        0 <= pages <= 32768,
        end <= (current + pages) * 65536,
        pages == 0 <==> end <= current * 65536,
        pages > 0 ==> (current + pages - 1) * 65536 < end,
{
    let needed = 1 + (end - 1) / 65536;
    if needed <= current { 0 } else { needed - current }
}

fn llvm_grow(current: i32, pages: i32) -> (after: Option<i32>)
    requires 0 <= current <= 1024,
    ensures
        match after {
            Some(n) => 0 <= pages && current <= n <= 1024 && n == current + pages,
            None => pages < 0 || current + pages > 1024,
        }
{
    if pages < 0 || pages > 1024 - current {
        None
    } else {
        Some(current + pages)
    }
}

/// 端数がヘッダーと最小ペイロードを収容できる場合だけ分割する。
fn split_block(start: i32, available: i32, requested: i32) -> (parts: (i32, i32))
    requires
        8 <= start,
        start + available <= 2147483640,
        16 <= requested <= available,
        start % 8 == 0,
        requested % 8 == 0,
        available % 8 == 0,
    ensures
        requested <= parts.0 <= requested + 8,
        parts.0 % 8 == 0,
        parts.1 == 0 || (parts.1 >= 16 && parts.1 % 8 == 0),
        parts.0 + parts.1 == available,
        start + parts.0 <= 2147483640,
        parts.1 > 0 ==> start + parts.0 + 8 < start + available,
{
    let remain = available - requested;
    if remain >= 16 {
        (requested, remain)
    } else {
        (available, 0)
    }
}

/// 挿入位置を含む連続区間の結合で、端点と整列を保存する。
fn coalesce(start: i32, left: i32, next: i32, right: i32) -> (merged: Option<i32>)
    requires
        8 <= start,
        start % 8 == 0,
        left >= 16 && left % 8 == 0,
        right >= 16 && right % 8 == 0,
        start + left <= next,
        next + right <= 2147483640,
    ensures
        match merged {
            Some(size) => {
                &&& start + left == next
                &&& start + size == next + right
                &&& size % 8 == 0
                &&& 32 <= size <= 2147483640 - start
            },
            None => start + left < next,
        },
{
    if start + left == next { Some(left + right) } else { None }
}
}
