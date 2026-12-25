//! 字句解析器と同じ Rust ソースに対して、Verus で UTF-8 の復帰位置を検証する。
#![feature(proc_macro_hygiene)]

#[path = "../nepl-core/src/lexer/utf8_cursor.rs"]
mod utf8_cursor;
