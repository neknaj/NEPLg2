use super::string_bounds::{next_string_offset, pages_for_string_data};
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone)]
pub(super) struct StringDataLayout {
    values: Vec<String>,
    offsets: Vec<u32>,
    segments: Vec<(u32, Vec<u8>)>,
    min_pages: u32,
    heap_base: u32,
}

impl StringDataLayout {
    pub(super) fn offset(&self, idx: u32) -> Option<u32> {
        self.offsets.get(idx as usize).copied()
    }

    pub(super) fn literal_value(&self, idx: u32) -> Option<&str> {
        self.values.get(idx as usize).map(String::as_str)
    }

    pub(super) fn min_pages(&self) -> u32 {
        self.min_pages
    }

    pub(super) fn heap_base(&self) -> u32 {
        self.heap_base
    }

    pub(super) fn segments(&self) -> &[(u32, Vec<u8>)] {
        &self.segments
    }
}

/// 文字列本体を複製する前に全領域の終端を検査する。
/// 配置できない場合は最初に上限を超える文字列の番号を返す。
pub(super) fn lower_strings(strings: &[String]) -> Result<StringDataLayout, usize> {
    let mut offsets = Vec::with_capacity(strings.len());
    let mut cursor = 8;
    for (index, s) in strings.iter().enumerate() {
        offsets.push(cursor);
        cursor = next_string_offset(cursor, s.len() as u64).ok_or(index)?;
    }
    let mut segments = Vec::with_capacity(strings.len());
    for (&start, s) in offsets.iter().zip(strings) {
        let bytes = s.as_bytes();
        let mut data = Vec::with_capacity(4 + bytes.len());
        data.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        data.extend_from_slice(bytes);
        segments.push((start, data));
    }
    Ok(StringDataLayout {
        values: strings.to_vec(),
        offsets,
        segments,
        min_pages: pages_for_string_data(cursor),
        heap_base: cursor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_segments_use_byte_lengths_and_disjoint_aligned_ranges() {
        let empty = lower_strings(&[]).unwrap();
        assert_eq!(empty.heap_base(), 8);
        assert_eq!(empty.min_pages(), 1);
        assert!(empty.segments().is_empty());
        let layout = lower_strings(&["".into(), "あ\0A".into(), "xy".into()]).unwrap();
        assert_eq!(layout.heap_base(), 32);
        assert_eq!(layout.offset(0), Some(8));
        assert_eq!(layout.offset(1), Some(12));
        assert_eq!(layout.offset(2), Some(24));
        assert_eq!(layout.offset(3), None);
        assert_eq!(layout.segments()[0].1, [0; 4]);
        assert_eq!(layout.segments()[1].1, [5, 0, 0, 0, 0xe3, 0x81, 0x82, 0, b'A']);
        assert_eq!(layout.segments()[2].1, [2, 0, 0, 0, b'x', b'y']);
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
