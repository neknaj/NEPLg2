use alloc::borrow::Cow;
use alloc::string::String;
use core::fmt::Write;

use crate::span::Span;

// $ は識別子に含まれない。利用者が定義した名前と処理系の付加情報を区別する。
const DEFINITION_POSITION: &str = "__def$";

/// 単相化後の関数はシンボルの辞書順に並ぶ。各 u32 を固定幅にすることで、
/// コメントの挿入でバイト位置の桁数が増えても同名の定義の順序を保つ。
pub(crate) fn append_definition_position(name: &mut String, span: Span) {
    write!(
        name,
        "{DEFINITION_POSITION}{:08x}_{:08x}_{:08x}",
        span.file_id.0, span.start, span.end
    )
    .expect("writing to a String cannot fail");
}

/// 定義位置を含む関数名から、位置の前後にある宣言名とシグネチャを得る。
fn split_definition_position(name: &str) -> Option<(&str, &str)> {
    let (base, rest) = name.split_once(DEFINITION_POSITION)?;
    let (position, _) = rest.split_once("__")?;
    let mut fields = position.split('_');
    for _ in 0..3 {
        let field = fields.next()?;
        if field.len() != 8 || !field.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
    }
    if fields.next().is_some() {
        return None;
    }
    Some((base, &rest[position.len()..]))
}

/// 同名の定義を識別する位置情報は、外部から参照する名前に含めない。
pub(crate) fn without_definition_position(name: &str) -> Cow<'_, str> {
    let Some((base, signature)) = split_definition_position(name) else {
        return Cow::Borrowed(name);
    };
    let mut normalized = String::with_capacity(base.len() + signature.len());
    normalized.push_str(base);
    normalized.push_str(signature);
    Cow::Owned(normalized)
}

pub(crate) fn split_leading_qualifier(name: &str) -> Option<(&str, &str)> {
    let mut parts = name.splitn(2, "::");
    let qualifier = parts.next()?;
    let member = parts.next()?;
    Some((qualifier, member))
}

pub(crate) fn member_tail(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

pub(crate) fn split_member_tail(name: &str) -> Option<(&str, &str)> {
    let index = name.rfind("::")?;
    Some((&name[..index], &name[index + 2..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::FileId;

    #[test]
    fn definition_symbols_sort_by_file_and_position() {
        let symbol = |file, start, end| {
            let mut name = String::from("local");
            append_definition_position(&mut name, Span::new(FileId(file), start, end));
            name.push_str("__i32__i32__pure");
            name
        };
        let symbols = [
            symbol(9, 9, 10),
            symbol(9, 9, 0x100),
            symbol(9, 10, 11),
            symbol(9, 0xff, 0x100),
            symbol(9, 0x100, 0x101),
            symbol(9, u32::MAX - 1, u32::MAX),
            symbol(10, 0, 1),
        ];
        assert!(symbols.windows(2).all(|pair| pair[0] < pair[1]));
        for name in symbols {
            assert_eq!(without_definition_position(&name), "local__i32__i32__pure");
            assert_eq!(
                split_definition_position(&name),
                Some(("local", "__i32__i32__pure"))
            );
        }
        assert!(split_definition_position("local__def7_1_2__i32__i32__pure").is_none());
        assert!(split_definition_position("local__def$7_1_2__i32__i32__pure").is_none());
    }

    #[test]
    fn split_leading_qualifier_uses_first_separator() {
        assert_eq!(
            split_leading_qualifier("Result::Ok"),
            Some(("Result", "Ok"))
        );
        assert_eq!(
            split_leading_qualifier("dep::Result::Ok"),
            Some(("dep", "Result::Ok"))
        );
        assert_eq!(split_leading_qualifier("Ok"), None);
    }

    #[test]
    fn member_tail_uses_last_separator() {
        assert_eq!(member_tail("Result::Ok"), "Ok");
        assert_eq!(member_tail("dep::Result::Ok"), "Ok");
        assert_eq!(member_tail("Ok"), "Ok");
    }

    #[test]
    fn split_member_tail_uses_last_separator() {
        assert_eq!(split_member_tail("Result::Ok"), Some(("Result", "Ok")));
        assert_eq!(
            split_member_tail("dep::Result::Ok"),
            Some(("dep::Result", "Ok"))
        );
        assert_eq!(split_member_tail("Ok"), None);
    }
}
