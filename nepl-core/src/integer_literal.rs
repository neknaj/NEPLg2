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

pub(crate) fn parse_i32_literal(text: &str) -> Result<i32, IntegerError> {
    let value = parse_signed_literal(text, i64::from(i32::MIN))?;
    i32::try_from(value).map_err(|_| IntegerError::OutOfRange)
}

pub(crate) fn parse_i64_literal(text: &str) -> Result<i64, IntegerError> {
    parse_signed_literal(text, i64::MIN)
}

/// 最小値を表現できるように負の値として桁を積み上げる。
/// 負でも表現できない桁で打ち切り、正の上限だけを超える場合は末尾まで桁を検査する。
fn parse_signed_literal(text: &str, minimum: i64) -> Result<i64, IntegerError> {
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
        value = value
            .checked_mul(i64::from(radix))
            .and_then(|v| v.checked_sub(i64::from(d)))
            .ok_or(IntegerError::OutOfRange)?;
        if value < minimum {
            return Err(IntegerError::OutOfRange);
        }
    }
    if unsigned.len() < text.len() {
        Ok(value)
    } else {
        value.checked_neg().ok_or(IntegerError::OutOfRange)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_limits<T: TryFrom<i128> + core::fmt::Debug + PartialEq>(
        min: i128,
        max: i128,
        parse: fn(&str) -> Result<T, IntegerError>,
    ) {
        for (prefix, base) in [
            ("", 10),
            ("0x", 16),
            ("0X", 16),
            ("0b", 2),
            ("0B", 2),
            ("0o", 8),
            ("0O", 8),
        ] {
            for n in [min - 1, min, min + 1, -1, 0, 1, max - 1, max, max + 1] {
                let magnitude = n.unsigned_abs();
                let digits = match base {
                    2 => alloc::format!("{magnitude:b}"),
                    8 => alloc::format!("{magnitude:o}"),
                    16 => alloc::format!("{magnitude:X}"),
                    _ => alloc::format!("{magnitude}"),
                };
                let sign = if n < 0 { "-" } else { "" };
                let text = alloc::format!("{sign}{prefix}00{digits}");
                assert_eq!(
                    parse(&text),
                    T::try_from(n).map_err(|_| IntegerError::OutOfRange),
                    "{text}"
                );
            }
            for sign in ["", "-"] {
                let digit = match base {
                    2 => "1",
                    8 => "7",
                    16 => "f",
                    _ => "9",
                };
                let text = alloc::format!("{sign}{prefix}{}", digit.repeat(1000));
                assert_eq!(parse(&text), Err(IntegerError::OutOfRange));
                let zero = alloc::format!("{sign}{prefix}{}", "0".repeat(1000));
                assert_eq!(
                    parse(&zero),
                    T::try_from(0).map_err(|_| IntegerError::OutOfRange)
                );
            }
        }
    }

    #[test]
    fn i32_limits_are_identical_for_all_bases() {
        check_limits(i32::MIN.into(), i32::MAX.into(), parse_i32_literal);
    }

    #[test]
    fn i64_limits_are_identical_for_all_bases() {
        check_limits(i64::MIN.into(), i64::MAX.into(), parse_i64_literal);
    }

    #[test]
    fn invalid_digits_take_priority_until_the_magnitude_exceeds_the_negative_limit() {
        assert_eq!(
            parse_i32_literal("0x80000000g"),
            Err(IntegerError::InvalidDigit {
                radix: 16,
                digit: 'g',
                offset: 10
            })
        );
        assert_eq!(
            parse_i32_literal("0x80000001g"),
            Err(IntegerError::OutOfRange)
        );
        assert_eq!(
            parse_i64_literal("0x8000000000000000g"),
            Err(IntegerError::InvalidDigit {
                radix: 16,
                digit: 'g',
                offset: 18
            })
        );
        assert_eq!(
            parse_i64_literal("0x8000000000000001g"),
            Err(IntegerError::OutOfRange)
        );
    }

    #[test]
    fn incomplete_or_malformed_literals_keep_their_radix_and_position() {
        for (text, radix) in [("-0B", 2), ("0o", 8), ("0X", 16)] {
            let error = IntegerError::MissingDigits { radix };
            assert_eq!(parse_i32_literal(text), Err(error));
            assert_eq!(parse_i64_literal(text), Err(error));
        }
        for (text, radix, digit, offset) in [
            ("0O8", 8, '8', 2),
            ("-0xfG", 16, 'G', 4),
            ("0b10_1", 2, '_', 4),
        ] {
            let error = IntegerError::InvalidDigit {
                radix,
                digit,
                offset,
            };
            assert_eq!(parse_i32_literal(text), Err(error));
            assert_eq!(parse_i64_literal(text), Err(error));
        }
    }
}
