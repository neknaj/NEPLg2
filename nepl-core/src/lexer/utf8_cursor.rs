#[cfg(verus_keep_ghost)]
use vstd::{prelude::*, utf8::*};

/// UTF-8 の文字境界から 1 文字分だけ進む。入力の末尾では同じ位置を返す。
#[cfg_attr(verus_keep_ghost, verus_spec(end =>
    requires
        valid_utf8(bytes@),
        start <= bytes.len(),
        is_char_boundary(bytes@, start as int),
    ensures
        start <= end <= bytes.len(),
        start < bytes.len() ==> start < end,
        is_char_boundary(bytes@, end as int),
        forall|j: int| start < j < end ==> !is_char_boundary(bytes@, j),
))]
pub(super) fn next_char_boundary(bytes: &[u8], start: usize) -> usize {
    if start >= bytes.len() {
        return bytes.len();
    }
    let mut end = start + 1;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            valid_utf8(bytes@),
            start < end <= bytes.len(),
            forall|j: int| start < j < end ==> !is_char_boundary(bytes@, j),
        decreases bytes.len() - end,
    ))]
    while end < bytes.len() && 0x80 <= bytes[end] && bytes[end] < 0xc0 {
        #[cfg(verus_keep_ghost)]
        proof! {
            is_char_boundary_iff_not_is_continuation_byte(bytes@, end as int);
        }
        end += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        if end < bytes.len() {
            is_char_boundary_iff_not_is_continuation_byte(bytes@, end as int);
        } else {
            is_char_boundary_start_end_of_seq(bytes@);
        }
    }
    end
}

/// 逆斜線を読み、その直後に文字があればその 1 文字も読み取る。
#[cfg_attr(verus_keep_ghost, verus_spec(end =>
    requires
        valid_utf8(bytes@),
        start < bytes.len(),
        is_char_boundary(bytes@, start as int),
        bytes@[start as int] == 0x5c,
    ensures
        start < end <= bytes.len(),
        is_char_boundary(bytes@, start + 1),
        start + 1 < bytes.len() ==> start + 1 < end,
        is_char_boundary(bytes@, end as int),
        forall|j: int| start + 1 < j < end ==> !is_char_boundary(bytes@, j),
))]
pub(super) fn escape_end(bytes: &[u8], start: usize) -> usize {
    let after = start + 1;
    #[cfg(verus_keep_ghost)]
    proof! {
        valid_utf8_split(bytes@, start as int);
        let tail = bytes@[(start as int)..];
        assert(tail[0] == 0x5c);
        assert(length_of_first_scalar(tail) == 1);
        if after < bytes.len() {
            assert(is_char_boundary(tail, 1)) by {
                reveal_with_fuel(is_char_boundary, 2);
            }
            is_char_boundary_iff_not_is_continuation_byte(tail, 1);
            is_char_boundary_iff_not_is_continuation_byte(bytes@, after as int);
        } else {
            is_char_boundary_start_end_of_seq(bytes@);
        }
    }
    next_char_boundary(bytes, after)
}

#[cfg(test)]
mod tests {
    use super::{escape_end, next_char_boundary};

    #[test]
    fn cursor_matches_rust_for_every_unicode_scalar() {
        let mut buf = [b'\0'; 9];
        buf[..3].copy_from_slice("前".as_bytes());
        buf[3] = b'\\';
        for ch in '\0'..=char::MAX {
            let end = 4 + ch.encode_utf8(&mut buf[4..8]).len();
            buf[end] = b'"';
            let src = &buf[..=end];
            assert_eq!(next_char_boundary(src, 4), end, "{ch:?}");
            assert_eq!(escape_end(src, 3), end, "{ch:?}");
        }
        assert_eq!(next_char_boundary(b"", 0), 0);
        assert_eq!(escape_end(b"\\", 0), 1);
    }
}
