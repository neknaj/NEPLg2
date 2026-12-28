use super::string_bounds::{next_string_offset, pages_for_string_data};
use super::{codegen_error, LowerResult};
use crate::diagnostic_codes::{BackendDiagnosticCode, DiagnosticCode, WasmDiagnosticCode};
use crate::span::Span;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// 実行時に参照する文字列だけを最初の参照時に配置する。
/// HIR の番号は維持する。フィールド名の検索には元の文字列を使う。
pub(super) struct StringDataLayout<'a> {
    values: &'a [String],
    offsets: Vec<u32>,
    heap_base: u32,
    uses: Option<StringUses>,
}

/// 機械語に埋め込んだアドレスと、フィールド選択時に使用した文字列を区別する。
#[derive(Debug, Clone, Default)]
pub(super) struct StringUses {
    addresses: Vec<(u32, u32)>,
    selectors: Vec<u32>,
}

impl<'a> StringDataLayout<'a> {
    pub(super) fn new(values: &'a [String]) -> Self {
        Self {
            values,
            offsets: vec![0; values.len()],
            heap_base: 8,
            uses: None,
        }
    }

    pub(super) fn offset(&mut self, id: u32, span: Span) -> LowerResult<u32> {
        let Some(slot) = self.offsets.get_mut(id as usize) else {
            return Err(codegen_error(
                "string literal not found during codegen",
                span,
                DiagnosticCode::Backend(BackendDiagnosticCode::Wasm(
                    WasmDiagnosticCode::StringLiteralNotFound,
                )),
            ));
        };
        // 先頭 8 バイトはアロケータが占有するため、0 は未配置を示す。
        if *slot == 0 {
            let start = self.heap_base;
            let len = self.values[id as usize].len();
            self.heap_base = next_string_offset(start, len as u64).ok_or_else(|| {
                codegen_error(
                    format!("string literal {} ({} bytes) exceeds the Wasm static data limit", id as u64 + 1, len),
                    span,
                    DiagnosticCode::Backend(BackendDiagnosticCode::Wasm(
                        WasmDiagnosticCode::StringDataTooLarge,
                    )),
                )
                .with_note("String headers, UTF-8 bytes and alignment padding must fit below byte 2,147,483,640.")
                .with_help("Reduce the total size of string literals or read large data in smaller chunks at run time.")
            })?;
            *slot = start;
        }
        if let Some(uses) = &mut self.uses {
            uses.addresses.push((id, *slot));
        }
        Ok(*slot)
    }

    pub(super) fn literal_value(&mut self, idx: u32) -> Option<&str> {
        if let Some(uses) = &mut self.uses {
            uses.selectors.push(idx);
        }
        self.values.get(idx as usize).map(String::as_str)
    }

    pub(super) fn begin_function(&mut self) {
        self.uses = Some(StringUses::default());
    }

    pub(super) fn finish_function(&mut self) -> StringUses {
        self.uses.take().expect("function string recording started")
    }

    /// 現在の文字列を元の参照順で配置する。配置が異なればこの試行で割り当てた
    /// 領域だけを戻し、通常の生成処理で診断と配置を確定する。
    pub(super) fn replay(&mut self, uses: &StringUses, previous: &[String]) -> bool {
        debug_assert!(self.uses.is_none());
        for &id in &uses.selectors {
            let id = id as usize;
            if previous.get(id) != self.values.get(id) {
                return false;
            }
        }
        let start = self.heap_base;
        for (i, &(id, offset)) in uses.addresses.iter().enumerate() {
            if !matches!(self.offset(id, Span::dummy()), Ok(current) if current == offset) {
                for &(seen, _) in &uses.addresses[..=i] {
                    if let Some(slot) = self.offsets.get_mut(seen as usize) {
                        if *slot >= start {
                            *slot = 0;
                        }
                    }
                }
                self.heap_base = start;
                return false;
            }
        }
        true
    }

    pub(super) fn min_pages(&self) -> u32 {
        pages_for_string_data(self.heap_base)
    }

    pub(super) fn heap_base(&self) -> u32 {
        self.heap_base
    }

    /// 全参照の配置が確定した後、セグメントを一件ずつ生成する。
    pub(super) fn segments(self) -> impl Iterator<Item = (u32, Vec<u8>)> + 'a {
        self.offsets
            .into_iter()
            .zip(self.values)
            .filter_map(|(start, s)| {
                if start == 0 {
                    return None;
                }
                let mut data = Vec::with_capacity(4 + s.len());
                data.extend_from_slice(&(s.len() as u32).to_le_bytes());
                data.extend_from_slice(s.as_bytes());
                Some((start, data))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_segments_use_byte_lengths_and_disjoint_aligned_ranges() {
        let empty = StringDataLayout::new(&[]);
        assert_eq!(empty.heap_base(), 8);
        assert_eq!(empty.min_pages(), 1);
        assert_eq!(empty.segments().count(), 0);
        let strings = ["".into(), "あ\0A".into(), "xy".into()];
        let mut layout = StringDataLayout::new(&strings);
        let span = Span::dummy();
        assert_eq!(layout.offset(0, span).unwrap(), 8);
        assert_eq!(layout.offset(1, span).unwrap(), 12);
        assert_eq!(layout.offset(2, span).unwrap(), 24);
        assert!(layout.offset(3, span).is_err());
        assert_eq!(layout.heap_base(), 32);
        let segments = layout.segments().collect::<Vec<_>>();
        assert_eq!(segments[0].1, [0; 4]);
        assert_eq!(segments[1].1, [5, 0, 0, 0, 0xe3, 0x81, 0x82, 0, b'A']);
        assert_eq!(segments[2].1, [2, 0, 0, 0, b'x', b'y']);
    }

    #[test]
    fn unused_and_compile_time_only_literals_do_not_reserve_storage() {
        let strings = ["x".repeat(65536), "field".into(), "あ".into()];
        let mut layout = StringDataLayout::new(&strings);
        assert_eq!(layout.literal_value(1), Some("field"));
        for _ in 0..2 {
            assert_eq!(layout.offset(2, Span::dummy()).unwrap(), 8);
        }
        assert_eq!(layout.min_pages(), 1);
        assert_eq!(layout.heap_base(), 16);
        assert_eq!(
            layout.segments().collect::<Vec<_>>(),
            [(8, vec![3, 0, 0, 0, 227, 129, 130])]
        );
    }

    #[test]
    fn replay_uses_current_data_and_rejects_changed_field_names() {
        let original = ["field".into(), "cat".into()];
        let mut layout = StringDataLayout::new(&original);
        layout.begin_function();
        assert_eq!(layout.literal_value(0), Some("field"));
        assert_eq!(layout.offset(1, Span::dummy()).unwrap(), 8);
        let uses = layout.finish_function();
        let renamed = ["other".into(), "cat".into()];
        let mut next = StringDataLayout::new(&renamed);
        assert!(!next.replay(&uses, &original));
        assert_eq!(next.heap_base(), 8);
        let changed = ["field".into(), "猫".into()];
        let mut next = StringDataLayout::new(&changed);
        assert!(next.replay(&uses, &original));
        assert_eq!(
            next.segments().collect::<Vec<_>>(),
            [(8, vec![3, 0, 0, 0, 0xe7, 0x8c, 0xab])]
        );
    }

    #[test]
    fn failed_replay_rolls_back_new_offsets_but_keeps_earlier_functions() {
        let old = ["x".into(), "one".into(), "end".into()];
        let span = Span::dummy();
        let mut layout = StringDataLayout::new(&old);
        layout.offset(0, span).unwrap();
        layout.begin_function();
        for id in [1, 0, 1, 2] {
            layout.offset(id, span).unwrap();
        }
        let uses = layout.finish_function();
        for data in [vec!["x".into(), "12345".into(), "end".into()], vec!["x".into(), "one".into()]] {
            let mut next = StringDataLayout::new(&data);
            assert_eq!(next.offset(0, span).unwrap(), 8);
            assert!(!next.replay(&uses, &old));
            assert_eq!(next.heap_base(), 16);
            assert_eq!(next.offset(0, span).unwrap(), 8);
            assert_eq!(next.segments().collect::<Vec<_>>(), [(8, vec![1, 0, 0, 0, b'x'])]);
        }
    }

    #[test]
    fn overflow_does_not_publish_a_partial_segment() {
        let strings = ["a".into()];
        let mut layout = StringDataLayout::new(&strings);
        let limit = (i32::MAX - 7) as u32;
        layout.heap_base = limit - 4;
        assert!(layout.offset(0, Span::dummy()).is_err());
        assert_eq!(layout.heap_base(), limit - 4);
        assert_eq!(layout.segments().count(), 0);
    }

    #[test]
    fn string_data_rejects_invalid_starts_and_out_of_range_lengths() {
        let limit = (i32::MAX - 7) as u32;
        assert_eq!(next_string_offset(4, 0), None);
        assert_eq!(next_string_offset(9, 0), None);
        assert_eq!(next_string_offset(limit - 4, 0), Some(limit));
        assert_eq!(next_string_offset(limit - 4, 1), None);
        assert_eq!(next_string_offset(limit - 8, 1), Some(limit));
        assert_eq!(next_string_offset(limit - 8, 4), Some(limit));
        assert_eq!(next_string_offset(limit - 8, 5), None);
        assert_eq!(next_string_offset(8, u64::MAX), None);
        assert_eq!(next_string_offset(u32::MAX - 3, 0), None);
    }

    #[test]
    fn string_page_counts_round_up_without_wrapping() {
        for page in 1..=65535 {
            let end = page * 65536;
            assert_eq!(pages_for_string_data(end - 1), page);
            assert_eq!(pages_for_string_data(end), page);
            assert_eq!(pages_for_string_data(end + 1), page + 1);
        }
        assert_eq!(pages_for_string_data(u32::MAX), 65536);
    }
}
