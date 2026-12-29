//! エディタ用のソース位置。必要になった本文だけに索引を作り、解析終了時に破棄する。

use alloc::vec::Vec;
use core::cell::OnceCell;

use super::SourceMap;
use crate::span::{FileId, Span};

/// 行と列は 0 起算とし、LF で次の行に進む。CR は直前の行に含める。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColumnUnit {
    /// Web の解析結果は Unicode スカラー値数を返す。
    UnicodeScalar,
    /// LSP の既定の列は UTF-16 符号単位数である。
    Utf16,
}

/// 解析対象と読み込み済みの各ファイルに対して、同一の列単位で位置を求める。
/// 本文の借用期間に限って使えるため、編集後に古い索引を参照しない。
pub struct SourcePositions<'a> {
    source: &'a str,
    unit: ColumnUnit,
    entry: OnceCell<Index>,
    map: Option<&'a SourceMap>,
    files: Vec<OnceCell<Index>>,
    shared_entry: bool,
}

impl<'a> SourcePositions<'a> {
    pub fn new(source: &'a str, unit: ColumnUnit) -> Self {
        Self {
            source,
            unit,
            entry: OnceCell::new(),
            map: None,
            files: Vec::new(),
            shared_entry: false,
        }
    }

    /// 字句解析時に作った入口の索引は、読み込んだ本文が一致するときだけ共有する。
    pub fn with_source_map(mut self, map: &'a SourceMap) -> Self {
        self.shared_entry = self.entry.get().is_some() && map.get(FileId(0)) == Some(self.source);
        self.files = (0..map.data.files.len()).map(|_| OnceCell::new()).collect();
        self.map = Some(map);
        self
    }

    pub fn source_map(&self) -> Option<&'a SourceMap> {
        self.map
    }

    /// 元のバイト範囲を保ち、表示用の開始位置と終了位置を求める。
    /// 未登録のファイルでは呼び出し元の本文を使う。
    pub fn span(&self, span: Span) -> ((usize, usize), (usize, usize)) {
        let (source, index) = match self.map.and_then(|map| map.get(span.file_id)) {
            Some(text) if !self.shared_entry || span.file_id != FileId(0) => {
                (text, &self.files[span.file_id.0 as usize])
            }
            _ => (self.source, &self.entry),
        };
        let index = index.get_or_init(|| Index::new(source, self.unit));
        let position = |byte| index.position(source, self.unit, byte);
        let start = position(span.start);
        let end = if span.is_empty() { start } else { position(span.end) };
        (start, end)
    }
}

/// 64 バイトごとに先頭位置と、改行および列を進めないバイトの位置を記録する。
/// 長い行の途中でも、照会に必要な範囲は一つのブロックである。
#[derive(Default)]
struct Block {
    line: usize,
    column: usize,
    newlines: u64,
    skipped: u64,
}

struct Index {
    blocks: Vec<Block>,
}

impl Index {
    fn new(source: &str, unit: ColumnUnit) -> Self {
        let mut blocks = Vec::with_capacity(source.len() / 64 + 1);
        let (mut line, mut column) = (0, 0);
        let mut block = Block::default();
        let mut surrogate = false;
        for (offset, byte) in source.bytes().enumerate() {
            let bit = offset % 64;
            if byte == b'\n' {
                block.newlines |= 1 << bit;
                line += 1;
                column = 0;
            } else if byte & 0xc0 == 0x80 && !surrogate {
                block.skipped |= 1 << bit;
            } else {
                column += 1;
            }
            // 4 バイト文字は UTF-16 で 2 列を占める。先頭の継続バイトも 1 列と数える。
            surrogate = unit == ColumnUnit::Utf16 && byte >= 0xf0;
            if bit == 63 {
                blocks.push(block);
                block = Block { line, column, ..Block::default() };
            }
        }
        blocks.push(block);
        Self { blocks }
    }

    fn position(&self, source: &str, unit: ColumnUnit, offset: u32) -> (usize, usize) {
        let mut at = (offset as usize).min(source.len());
        // 文字途中の位置でも、Web は完結した文字、LSP は開始済みの文字を数える。
        while !source.is_char_boundary(at) {
            match unit {
                ColumnUnit::UnicodeScalar => at -= 1,
                ColumnUnit::Utf16 => at += 1,
            }
        }
        let block = &self.blocks[at / 64];
        let prefix = (1u64 << (at % 64)) - 1;
        let breaks = block.newlines & prefix;
        let line = block.line + breaks.count_ones() as usize;
        let column = if breaks == 0 { block.column } else { 0 };
        // 接頭部には最大 63 バイトが含まれるので、最後の LF の直後は 0..=63 に収まる。
        let begin = u64::BITS - breaks.leading_zeros();
        let counted = (prefix & !block.skipped) >> begin;
        (line, column + counted.count_ones() as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;
    use alloc::string::String;

    fn scan(text: &str, unit: ColumnUnit, limit: u32) -> (usize, usize) {
        let mut line = 0;
        let mut column = 0;
        for (start, ch) in text.char_indices() {
            let limit = limit as usize;
            if start >= limit || unit == ColumnUnit::UnicodeScalar && start + ch.len_utf8() > limit {
                break;
            }
            if ch == '\n' {
                line += 1;
                column = 0;
            } else if unit == ColumnUnit::Utf16 {
                column += ch.len_utf16();
            } else {
                column += 1;
            }
        }
        (line, column)
    }

    #[test]
    fn every_byte_boundary_matches_the_scalar_and_utf16_protocols() {
        for unit in [ColumnUnit::UnicodeScalar, ColumnUnit::Utf16] {
            for padding in 0..64 {
                let text = format!("{}🦀字\r\né\u{301}ab\r🦀\n\n{}\n", "a".repeat(padding), "文🦀\t".repeat(19));
                let positions = SourcePositions::new(&text, unit);
                for byte in (0..=text.len() as u32 + 2).rev() {
                    let end = text.len() as u32 + 2 - byte;
                    let actual = positions.span(Span::new(FileId(0), byte, end));
                    assert_eq!(actual.0, scan(&text, unit, byte), "padding={padding} byte={byte}");
                    assert_eq!(actual.1, scan(&text, unit, end), "padding={padding} end={end}");
                }
            }
            for text in [String::new(), "x".repeat(64), "\n".repeat(128), "🦀".repeat(64)] {
                let positions = SourcePositions::new(&text, unit);
                let expected = scan(&text, unit, u32::MAX);
                assert_eq!(positions.span(Span::empty(FileId(0), u32::MAX)), (expected, expected));
            }
        }
    }

    #[test]
    fn mapped_files_are_indexed_once_on_first_use_and_missing_files_use_the_entry() {
        let text = "a🦀\r\nb";
        let mut map = SourceMap::new();
        let root = map.add("main.nepl", text.into());
        let imported = map.add("other.nepl", "\n\nあい".into());
        let unused = map.add("unused.nepl", "unused".into());
        let positions = SourcePositions::new(text, ColumnUnit::UnicodeScalar);
        assert!(positions.entry.get().is_none());
        let span = Span::new(root, 5, 7);
        let expected = ((0, 2), (1, 0));
        assert_eq!(positions.span(span), expected);
        let positions = positions.with_source_map(&map);
        assert_eq!(positions.span(span), expected);
        assert!(positions.files[root.0 as usize].get().is_none());
        let from_import = Span::new(imported, 5, 8);
        assert_eq!(positions.span(from_import), ((2, 1), (2, 2)));
        let once = positions.files[imported.0 as usize].get().unwrap().blocks.as_ptr();
        assert_eq!(positions.span(Span::new(FileId(u32::MAX), 5, 7)), expected);
        assert_eq!(positions.span(from_import), ((2, 1), (2, 2)));
        assert_eq!(positions.files[imported.0 as usize].get().unwrap().blocks.as_ptr(), once);
        assert!(positions.files[unused.0 as usize].get().is_none());
    }

    #[test]
    fn a_different_source_for_file_zero_does_not_reuse_the_entry_index() {
        let mut map = SourceMap::new();
        let root = map.add("mapped.nepl", "\n\n🍎".into());
        let positions = SourcePositions::new("abcdef", ColumnUnit::Utf16);
        let span = Span::new(root, 2, 6);
        assert_eq!(positions.span(span), ((0, 2), (0, 6)));
        let positions = positions.with_source_map(&map);
        assert_eq!(positions.span(span), ((2, 0), (2, 2)));
        assert_eq!(positions.span(Span::new(FileId(9), 2, 6)), ((0, 2), (0, 6)));
    }
}
