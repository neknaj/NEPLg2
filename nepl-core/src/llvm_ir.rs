extern crate alloc;

use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::ast::LlvmIrBlock;

pub(crate) fn collect_defined_functions_from_llvmir_block(
    block: &LlvmIrBlock,
    out: &mut Vec<String>,
) {
    for line in &block.lines {
        if let Some(name) = parse_defined_function_name(line) {
            if !out.iter().any(|n| n == name) {
                out.push(name.to_string());
            }
        }
    }
}

pub(crate) fn parse_defined_function_name(line: &str) -> Option<&str> {
    parse_signature_function_name(line, true)
}

pub(crate) fn parse_declared_or_defined_function_name(line: &str) -> Option<&str> {
    parse_signature_function_name(line, false)
}

fn parse_signature_function_name(line: &str, define_only: bool) -> Option<&str> {
    let trimmed = line.trim_start();
    let is_define = trimmed.starts_with("define ");
    let is_declare = trimmed.starts_with("declare ");
    if define_only {
        if !is_define {
            return None;
        }
    } else if !is_define && !is_declare {
        return None;
    }
    let at = trimmed.find('@')?;
    let rest = &trimmed[(at + 1)..];
    let end = rest.find('(')?;
    let mut name = rest[..end].trim_end();
    if name.starts_with('"') && name.ends_with('"') && name.len() >= 2 {
        name = &name[1..name.len() - 1];
    }
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

pub(crate) fn collect_global_names(line: &str, names: &mut BTreeSet<String>) {
    for range in global_symbols(line) {
        let name = line[range.start + 1..range.end].trim_matches('"');
        if !name.starts_with("llvm.") {
            names.insert(String::from(name));
        }
    }
}

/// LLVM IR の大域識別子の範囲を返す。文字列定数、局所名、コメントの内部は除外する。
pub(crate) fn global_symbols(line: &str) -> impl Iterator<Item = core::ops::Range<usize>> + '_ {
    let bytes = line.as_bytes();
    let mut pos = 0;
    core::iter::from_fn(move || {
        while pos < bytes.len() {
            let start = pos;
            let global = bytes[pos] == b'@';
            if bytes[pos] == b';' {
                pos = bytes.len();
                return None;
            }
            if global {
                pos += 1;
            }
            if bytes.get(pos) == Some(&b'"') {
                pos += 1;
                while pos < bytes.len() && bytes[pos] != b'"' {
                    pos += 1;
                }
                if pos == bytes.len() {
                    return None;
                }
                pos += 1;
            } else if global {
                while bytes.get(pos).is_some_and(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'$' | b'.' | b'_')
                }) {
                    pos += 1;
                }
            } else {
                pos += 1;
            }
            if global && pos > start + 1 {
                return Some(start..pos);
            }
        }
        None
    })
}
