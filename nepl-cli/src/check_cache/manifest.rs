//! 成功した検査のファイル一覧を長さ付き UTF-8 と固定幅整数で保存する。
//! 不完全なデータは読み込みの対象から除く。

use super::{fingerprint, Entry};

const MAGIC: &[u8] = b"NEPLCHK2";
const ENTRY_HEADER_BYTES: usize = 4 + 8 + 8;

pub(super) fn encode(entries: &[Entry<'_>], key: u64) -> Option<Vec<u8>> {
    let count = u32::try_from(entries.len()).ok()?;
    let size = entries.iter().try_fold(MAGIC.len() + 12, |size, entry| {
        size.checked_add(ENTRY_HEADER_BYTES)?
            .checked_add(entry.path.len())
    })?;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&fingerprint(key, entries).to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    for entry in entries {
        let len = u32::try_from(entry.path.len()).ok()?;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&entry.source_len.to_le_bytes());
        out.extend_from_slice(&entry.source_hash.to_le_bytes());
        out.extend_from_slice(entry.path.as_bytes());
    }
    Some(out)
}

pub(super) fn decode(bytes: &[u8], key: u64) -> Option<Vec<Entry<'_>>> {
    let mut data = bytes.strip_prefix(MAGIC)?;
    let expected = u64::from_le_bytes(take(&mut data)?);
    let count = u32::from_le_bytes(take(&mut data)?) as usize;
    if count == 0 || count > data.len() / ENTRY_HEADER_BYTES {
        return None;
    }
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let len = u32::from_le_bytes(take(&mut data)?) as usize;
        let source_len = u64::from_le_bytes(take(&mut data)?);
        let source_hash = u64::from_le_bytes(take(&mut data)?);
        let (path, rest) = data.split_at_checked(len)?;
        let path = std::str::from_utf8(path).ok()?;
        if path.is_empty() {
            return None;
        }
        data = rest;
        entries.push(Entry {
            path,
            source_len,
            source_hash,
        });
    }
    (data.is_empty() && fingerprint(key, &entries) == expected).then_some(entries)
}

fn take<const N: usize>(data: &mut &[u8]) -> Option<[u8; N]> {
    let (value, rest) = data.split_first_chunk::<N>()?;
    *data = rest;
    Some(*value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_checks_key_utf8_length_and_complete_input() {
        let entries = [
            Entry {
                path: "src/a b.nepl",
                source_len: 0,
                source_hash: 0,
            },
            Entry {
                path: "資料/改\n行.nepl",
                source_len: u64::MAX,
                source_hash: u64::MAX,
            },
        ];
        let bytes = encode(&entries, 73).unwrap();
        assert_eq!(decode(&bytes, 73).as_deref(), Some(entries.as_slice()));
        assert!(decode(&bytes, 72).is_none());
        for len in 0..bytes.len() {
            assert!(decode(&bytes[..len], 73).is_none());
        }
        let mut bad = bytes.clone();
        bad.push(0);
        assert!(decode(&bad, 73).is_none());
        for i in 0..bytes.len() {
            let mut bad = bytes.clone();
            bad[i] ^= 0xff;
            assert!(decode(&bad, 73).is_none(), "byte {i}");
        }
        assert!(decode(&encode(&[], 73).unwrap(), 73).is_none());
    }
}
