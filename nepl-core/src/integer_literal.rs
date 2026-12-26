//! 整数リテラルの基数と値を字句解析、型検査、LLVM の定数評価で共有する。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IntegerError {
    MissingDigits {
        radix: u32,
    },
    InvalidDigit {
        radix: u32,
        digit: char,
        offset: usize,
    },
    OutOfRange,
}

pub(crate) fn prefixed_radix(bytes: &[u8]) -> Option<u32> {
    match bytes {
        [b'0', b'b' | b'B', ..] => Some(2),
        [b'0', b'o' | b'O', ..] => Some(8),
        [b'0', b'x' | b'X', ..] => Some(16),
        _ => None,
    }
}

/// 負号は構文解析時に付加される。絶対値が i32::MAX を超える最小値も受理する。
pub(crate) fn parse_i32_literal(text: &str) -> Result<i32, IntegerError> {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (radix, digits) = match prefixed_radix(unsigned.as_bytes()) {
        Some(base) => (base, &unsigned[2..]),
        None => (10, unsigned),
    };
    if digits.is_empty() {
        return Err(IntegerError::MissingDigits { radix });
    }
    let mut value = 0_i64;
    for (i, digit) in digits.char_indices() {
        let Some(d) = digit.to_digit(radix) else {
            return Err(IntegerError::InvalidDigit {
                radix,
                digit,
                offset: text.len() - digits.len() + i,
            });
        };
        value = value * i64::from(radix) + i64::from(d);
        if value > -(i32::MIN as i64) {
            return Err(IntegerError::OutOfRange);
        }
    }
    if unsigned.len() < text.len() {
        value = -value;
    }
    i32::try_from(value).map_err(|_| IntegerError::OutOfRange)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i32_limits_are_identical_for_all_bases() {
        for prefix in ["", "0x", "0X", "0b", "0B", "0o", "0O"] {
            for n in [
                i64::from(i32::MIN) - 1,
                i64::from(i32::MIN),
                -1,
                0,
                1,
                i64::from(i32::MAX),
                i64::from(i32::MAX) + 1,
            ] {
                let magnitude = n.unsigned_abs();
                let digits = match prefixed_radix(prefix.as_bytes()) {
                    Some(2) => alloc::format!("{magnitude:b}"),
                    Some(8) => alloc::format!("{magnitude:o}"),
                    Some(16) => alloc::format!("{magnitude:X}"),
                    _ => alloc::format!("{magnitude}"),
                };
                let sign = if n < 0 { "-" } else { "" };
                let text = alloc::format!("{sign}{prefix}00{digits}");
                assert_eq!(
                    parse_i32_literal(&text),
                    i32::try_from(n).map_err(|_| IntegerError::OutOfRange),
                    "{text}"
                );
            }
        }
        assert_eq!(
            parse_i32_literal(&"9".repeat(1000)),
            Err(IntegerError::OutOfRange)
        );
    }

    #[test]
    fn incomplete_or_malformed_literals_keep_their_radix_and_position() {
        assert_eq!(
            parse_i32_literal("-0B"),
            Err(IntegerError::MissingDigits { radix: 2 })
        );
        assert_eq!(
            parse_i32_literal("0O8"),
            Err(IntegerError::InvalidDigit {
                radix: 8,
                digit: '8',
                offset: 2
            })
        );
        assert_eq!(
            parse_i32_literal("-0xfG"),
            Err(IntegerError::InvalidDigit {
                radix: 16,
                digit: 'G',
                offset: 4
            })
        );
        assert_eq!(
            parse_i32_literal("0b10_1"),
            Err(IntegerError::InvalidDigit {
                radix: 2,
                digit: '_',
                offset: 4
            })
        );
    }
}
