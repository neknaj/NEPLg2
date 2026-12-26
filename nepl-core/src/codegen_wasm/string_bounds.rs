//! Wasm の文字列は長さを表す 4 バイトに続けて本文を配置する。
//! 先頭の 8 バイトにはヒープの先頭と空き領域のリストを格納する。

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// 次の文字列を配置する先頭位置を返す。最後の位置はアロケータが
/// 符号付き 32 ビット整数のまま 8 バイト境界に整列できる範囲に収める。
#[cfg_attr(verus_keep_ghost, verus_spec(next =>
    ensures
        match next {
            Some(end) => {
                &&& 8 <= start
                &&& start % 4 == 0
                &&& start + 4 + length <= end < start + 4 + length + 4
                &&& end % 4 == 0
                &&& end + 7 <= i32::MAX
            },
            None => start < 8 || start % 4 != 0 || start + 4 + length > 2147483640,
        },
))]
pub(super) fn next_string_offset(start: u32, length: u64) -> Option<u32> {
    if start < 8 || start % 4 != 0 || length > i32::MAX as u64 {
        return None;
    }
    let end = start as u64 + 4 + length;
    if end > (i32::MAX - 7) as u64 {
        return None;
    }
    Some(((end + 3) / 4 * 4) as u32)
}

/// データの末尾までを含む最小ページ数。ページ境界の直前で加算があふれない。
#[cfg_attr(verus_keep_ghost, verus_spec(pages =>
    requires end >= 8,
    ensures
        1 <= pages <= 65536,
        (pages - 1) * 65536 < end <= pages * 65536,
))]
pub(super) fn pages_for_string_data(end: u32) -> u32 {
    (end - 1) / 65536 + 1
}
