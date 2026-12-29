//! native 版の `--check` が成功した入力だけを記録する。
//! 検査規則の版または依存先が異なる場合は通常の読み込みと検査を実行する。

mod manifest;

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use nepl_core::{
    loader::{canonical_source_path, Loader, SourceMap},
    resource_summary_proof_compiler_identity_hash, BuildProfile, CompileTarget,
};

const NEPL_CHECK_CACHE_SCHEMA: &str = "neplcheck-v2";
const NEPL_CHECK_CACHE_DIR_ENV: &str = "NEPL_CHECK_CACHE_DIR";

pub(crate) struct ExactCheckCacheProbe {
    path: PathBuf,
    key: u64,
    entry: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
struct Entry<'a> {
    path: &'a str,
    source_len: u64,
    source_hash: u64,
}

impl ExactCheckCacheProbe {
    /// CLI で指定した条件と、ソースの宣言に従う場合を区別する。
    pub(crate) fn for_input(
        input_path: &Path,
        std_root: &Path,
        target: Option<CompileTarget>,
        profile: Option<BuildProfile>,
        test_mode: bool,
    ) -> Option<Self> {
        if exact_check_cache_disabled() {
            return None;
        }
        let entry = canonical_source_path(input_path)?;
        let std_root = canonical_source_path(std_root)?;
        let mut key = fnv1a64(NEPL_CHECK_CACHE_SCHEMA.as_bytes());
        exact_check_hash_str(&mut key, target.map_or("source", CompileTarget::as_str));
        exact_check_hash_str(&mut key, profile.map_or("source", profile_cache_tag));
        exact_check_hash_u64(&mut key, u64::from(test_mode));
        exact_check_hash_compiler(&mut key, resource_summary_proof_compiler_identity_hash())?;
        exact_check_hash_str(&mut key, entry.to_str()?);
        exact_check_hash_str(&mut key, std_root.to_str()?);
        let path = exact_check_cache_dir()?.join(format!("{key:016x}.neplcheck"));
        Some(Self { path, key, entry })
    }

    pub(crate) fn hit(&self) -> bool {
        let Ok(bytes) = fs::read(&self.path) else {
            return false;
        };
        let Some(entries) = manifest::decode(&bytes, self.key) else {
            return false;
        };
        if !entries.iter().any(|e| Path::new(e.path) == self.entry) {
            return false;
        }
        verify_files(&entries)
    }

    /// 完全な検査が成功した後に、検査に使用したソースから一覧を作成する。
    pub(crate) fn store_success(&self, loader: &Loader) -> io::Result<()> {
        let source_map = loader.source_map();
        if !loader.imports_use_direct_paths(source_map) {
            return Ok(());
        }
        let Some(entries) = source_entries(source_map) else {
            return Ok(());
        };
        if !entries.iter().any(|e| Path::new(e.path) == self.entry) {
            return Ok(());
        }
        let Some(body) = manifest::encode(&entries, self.key) else {
            return Ok(());
        };
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = self
            .path
            .with_extension(format!("neplcheck.{}.tmp", std::process::id()));
        let result = fs::write(&tmp, body).and_then(|()| fs::rename(&tmp, &self.path));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

// 読み込み済みの一覧は各スレッドで共有し、ファイルの読み込み領域だけを分ける。
fn verify_files(entries: &[Entry<'_>]) -> bool {
    const MAX_READERS: usize = 4;
    const FILES_PER_READER: usize = 16;
    let limit = (entries.len() / FILES_PER_READER).min(MAX_READERS);
    if limit < 2 {
        return verify_slice(entries);
    }
    let readers = std::thread::available_parallelism()
        .map(|n| n.get().min(limit))
        .unwrap_or(1);
    if readers == 1 {
        return verify_slice(entries);
    }
    std::thread::scope(|scope| {
        let mut chunks = entries.chunks(entries.len().div_ceil(readers));
        let first = chunks.next().unwrap_or_default();
        let mut workers = Vec::with_capacity(readers - 1);
        let mut valid = true;
        for chunk in chunks {
            match std::thread::Builder::new().spawn_scoped(scope, move || verify_slice(chunk)) {
                Ok(worker) => workers.push(worker),
                Err(_) => valid &= verify_slice(chunk),
            }
        }
        valid &= verify_slice(first);
        for worker in workers {
            valid &= worker.join().unwrap_or(false);
        }
        valid
    })
}

fn verify_slice(entries: &[Entry<'_>]) -> bool {
    let mut source = Vec::new();
    for entry in entries {
        let path = Path::new(entry.path);
        // 同じ内容を持つリンク先でも、そのファイルからの相対 import は異なり得る。
        if canonical_source_path(path).as_deref() != Some(path) {
            return false;
        }
        source.clear();
        if fs::File::open(path)
            .and_then(|mut f| f.read_to_end(&mut source))
            .is_err()
            || source.len() as u64 != entry.source_len
            || fnv1a64(&source) != entry.source_hash
        {
            return false;
        }
    }
    true
}

fn source_entries(sources: &SourceMap) -> Option<Vec<Entry<'_>>> {
    let mut entries = sources
        .iter_paths()
        .map(|(id, path)| {
            let source = sources.get(id)?.as_bytes();
            Some(Entry {
                path: path.as_str(),
                source_len: source.len() as u64,
                source_hash: fnv1a64(source),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    entries.sort_unstable_by_key(|entry| entry.path);
    Some(entries)
}

/// 保存時と照合時に、同じ入力条件と同じ順序の依存ファイルを参照する。
fn fingerprint(mut key: u64, entries: &[Entry<'_>]) -> u64 {
    exact_check_hash_u64(&mut key, entries.len() as u64);
    for entry in entries {
        exact_check_hash_str(&mut key, entry.path);
        exact_check_hash_u64(&mut key, entry.source_len);
        exact_check_hash_u64(&mut key, entry.source_hash);
    }
    key
}

fn exact_check_cache_disabled() -> bool {
    std::env::var_os("NEPL_COMPILE_STAGE_TIMING").is_some()
        || std::env::var_os("NEPL_RESOURCE_PER_FUNCTION_TIMING").is_some()
        || std::env::var_os("NEPL_RESOURCE_OP_TIMING").is_some()
        || std::env::var_os("NEPL_DISABLE_CHECK_CACHE").is_some()
        || std::env::var_os("NEPL_BOOTSTRAP_PROOF_CACHE").is_some()
}

fn exact_check_cache_dir() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(NEPL_CHECK_CACHE_DIR_ENV) {
        return Some(PathBuf::from(path));
    }
    std::env::current_dir()
        .ok()
        .map(|cwd| cwd.join("target").join("neplg2").join("check-cache-v2"))
}

fn exact_check_hash_compiler(hash: &mut u64, proof_rules: u64) -> Option<()> {
    exact_check_hash_u64(hash, proof_rules);
    let exe = std::env::current_exe().ok()?;
    exact_check_hash_str(hash, exe.to_str()?);
    let metadata = fs::metadata(exe).ok()?;
    exact_check_hash_u64(hash, metadata.len());
    exact_check_hash_system_time(hash, metadata.modified().ok()?)?;
    Some(())
}

fn exact_check_hash_system_time(hash: &mut u64, time: SystemTime) -> Option<()> {
    let duration = time.duration_since(UNIX_EPOCH).ok()?;
    exact_check_hash_u64(hash, duration.as_secs());
    exact_check_hash_u64(hash, u64::from(duration.subsec_nanos()));
    Some(())
}

fn profile_cache_tag(profile: BuildProfile) -> &'static str {
    match profile {
        BuildProfile::Debug => "debug",
        BuildProfile::Release => "release",
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325;
    exact_check_hash_bytes(&mut hash, bytes);
    hash
}

fn exact_check_hash_str(hash: &mut u64, value: &str) {
    exact_check_hash_u64(hash, value.len() as u64);
    exact_check_hash_bytes(hash, value.as_bytes());
}

fn exact_check_hash_bytes(hash: &mut u64, bytes: &[u8]) {
    exact_check_hash_u64(hash, bytes.len() as u64);
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x100000001b3);
    }
}

fn exact_check_hash_u64(hash: &mut u64, value: u64) {
    for byte in value.to_le_bytes() {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(0x100000001b3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_proof_rules_invalidate_success_with_identical_executable_metadata() {
        let key = |rules| {
            let mut hash = fnv1a64(NEPL_CHECK_CACHE_SCHEMA.as_bytes());
            exact_check_hash_compiler(&mut hash, rules).unwrap();
            hash
        };
        let entries = [Entry {
            path: "main.nepl",
            source_len: 0,
            source_hash: fnv1a64(b""),
        }];
        let rules = resource_summary_proof_compiler_identity_hash();
        let bytes = manifest::encode(&entries, key(rules)).unwrap();
        assert_eq!(
            manifest::decode(&bytes, key(rules)).as_deref(),
            Some(entries.as_slice())
        );
        assert!(manifest::decode(&bytes, key(rules ^ 1)).is_none());
    }
}
