//! WASI Preview 1 のファイル操作を、起動時に開いた一つのディレクトリに限定する。
//! 作業ディレクトリの所有権と操作の許可はホストが保持する。

use std::io;
use std::path::{Path, PathBuf};

use anyhow::Context;
use cap_std::fs::{Dir, FileType, OpenOptions};
use clap::Args;
use nepl_core::CompileTarget;
use wasmi::Module;

use super::{DirEntryState, FileState, WASI_ERRNO_BADF};

mod abi;
pub(super) use abi::register;
#[cfg(test)]
mod tests;

const PREOPEN_FD: i32 = 3;
const WASI_ERRNO_EXIST: i32 = 20;
const WASI_ERRNO_ILSEQ: i32 = 25;
const WASI_ERRNO_IO: i32 = 29;
const WASI_ERRNO_ISDIR: i32 = 31;
const WASI_ERRNO_NOTDIR: i32 = 54;
const WASI_ERRNO_NOTEMPTY: i32 = 55;
const WASI_ERRNO_INVAL: i32 = 28;
const WASI_ERRNO_NOENT: i32 = 44;
const WASI_ERRNO_NOTCAPABLE: i32 = 76;
const WASI_RIGHT_FD_READ: i64 = 1 << 1;
const WASI_RIGHT_FD_WRITE: i64 = 1 << 6;
const WASI_RIGHT_FD_READDIR: i64 = 1 << 14;
const WASI_OFLAGS_CREAT: i32 = 1 << 0;
const WASI_OFLAGS_DIRECTORY: i32 = 1 << 1;
const WASI_OFLAGS_TRUNC: i32 = 1 << 3;
const WASI_FILETYPE_UNKNOWN: u8 = 0;
const WASI_FILETYPE_DIRECTORY: u8 = 3;
const WASI_FILETYPE_REGULAR_FILE: u8 = 4;
const WASI_FILETYPE_SYMBOLIC_LINK: u8 = 7;

#[derive(Args, Debug, Default)]
pub(super) struct DirectoryOptions {
    #[arg(
        long,
        requires = "run",
        value_name = "DIRECTORY",
        conflicts_with = "wasi_work_dir",
        help = "Preopen one directory for read-only WASI file access"
    )]
    wasi_dir: Option<PathBuf>,

    #[arg(
        long,
        requires = "run",
        value_name = "DIRECTORY",
        help = "Preopen one WASI directory for reading, writing, creating and removing entries"
    )]
    wasi_work_dir: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    ReadOnly,
    // 従来のファイル作成と切り詰めを許可する。ディレクトリの作成と項目の削除は許可しない。
    Compatibility,
    Work,
}

pub(super) struct Preopen {
    dir: Dir,
    access: Access,
}

impl DirectoryOptions {
    /// 明示したディレクトリを開けない場合は、カレントディレクトリに切り替えず実行を中止する。
    pub(super) fn open(
        &self,
        module: &Module,
        target: CompileTarget,
    ) -> anyhow::Result<Option<Preopen>> {
        let (path, access) = match (&self.wasi_dir, &self.wasi_work_dir) {
            (Some(_), Some(_)) => anyhow::bail!("choose one WASI directory"),
            (Some(path), None) => (path.as_path(), Access::ReadOnly),
            (None, Some(path)) => (path.as_path(), Access::Work),
            (None, None) => {
                if !module.imports().any(|import| {
                    import.module() == "wasi_snapshot_preview1" && import.name().starts_with("path_")
                }) {
                    return Ok(None);
                }
                (Path::new("."), Access::Compatibility)
            }
        };
        if !matches!(target, CompileTarget::Wasi | CompileTarget::Wasix) {
            anyhow::bail!("a WASI directory requires a wasi or wasix program");
        }
        let dir = Dir::open_ambient_dir(path, cap_std::ambient_authority())
            .with_context(|| format!("failed to preopen WASI directory {}", path.display()))?;
        Ok(Some(Preopen { dir, access }))
    }
}

enum PathOpenMode {
    Read,
    WriteCreateTruncate,
    ReadDir,
}

fn path_open_rights_within(rights_base: i64, rights_inherit: i64, allowed: i64) -> bool {
    let base_ok = rights_base == 0 || (rights_base & !allowed) == 0;
    let inherit_ok = rights_inherit == 0 || (rights_inherit & !allowed) == 0;
    base_ok && inherit_ok
}

fn path_open_mode(oflags: i32, rights_base: i64, rights_inherit: i64) -> Result<PathOpenMode, i32> {
    if oflags == 0
        && (rights_base & WASI_RIGHT_FD_READ) != 0
        && path_open_rights_within(rights_base, rights_inherit, WASI_RIGHT_FD_READ)
    {
        return Ok(PathOpenMode::Read);
    }

    if (oflags == 0 || oflags == WASI_OFLAGS_DIRECTORY)
        && (rights_base & WASI_RIGHT_FD_READDIR) != 0
        && path_open_rights_within(rights_base, rights_inherit, WASI_RIGHT_FD_READDIR)
    {
        return Ok(PathOpenMode::ReadDir);
    }

    let write_oflags = WASI_OFLAGS_CREAT | WASI_OFLAGS_TRUNC;
    if oflags == write_oflags
        && (rights_base & WASI_RIGHT_FD_WRITE) != 0
        && path_open_rights_within(rights_base, rights_inherit, WASI_RIGHT_FD_WRITE)
    {
        return Ok(PathOpenMode::WriteCreateTruncate);
    }

    if oflags == 0 || oflags == WASI_OFLAGS_DIRECTORY || oflags == write_oflags {
        Err(WASI_ERRNO_NOTCAPABLE)
    } else {
        Err(WASI_ERRNO_INVAL)
    }
}

#[derive(Clone, Copy)]
enum Mutation {
    CreateDirectory,
    RemoveDirectory,
    UnlinkFile,
}

fn errno(error: io::Error) -> i32 {
    match error.kind() {
        io::ErrorKind::NotFound => WASI_ERRNO_NOENT,
        io::ErrorKind::AlreadyExists => WASI_ERRNO_EXIST,
        io::ErrorKind::NotADirectory => WASI_ERRNO_NOTDIR,
        io::ErrorKind::IsADirectory => WASI_ERRNO_ISDIR,
        io::ErrorKind::DirectoryNotEmpty => WASI_ERRNO_NOTEMPTY,
        io::ErrorKind::PermissionDenied => WASI_ERRNO_NOTCAPABLE,
        io::ErrorKind::InvalidInput => WASI_ERRNO_INVAL,
        io::ErrorKind::InvalidData => WASI_ERRNO_ILSEQ,
        io::ErrorKind::OutOfMemory => 48,
        io::ErrorKind::StorageFull => 51,
        io::ErrorKind::Unsupported => 58,
        io::ErrorKind::ReadOnlyFilesystem => 69,
        _ => WASI_ERRNO_IO,
    }
}

fn filetype(kind: FileType) -> u8 {
    if kind.is_dir() {
        WASI_FILETYPE_DIRECTORY
    } else if kind.is_file() {
        WASI_FILETYPE_REGULAR_FILE
    } else if kind.is_symlink() {
        WASI_FILETYPE_SYMBOLIC_LINK
    } else {
        WASI_FILETYPE_UNKNOWN
    }
}

/// ホスト固有の絶対パスや区切りを受け付けない。リンクの解決は Dir の境界内で行う。
fn relative(path: &str) -> Result<&Path, i32> {
    if path.is_empty()
        || path.starts_with('/')
        || path.bytes().any(|byte| matches!(byte, 0 | b':' | b'\\'))
        || path.split('/').any(|part| part == "..")
    {
        return Err(WASI_ERRNO_NOTCAPABLE);
    }
    Ok(Path::new(path))
}

/// ルート自体と空の末尾成分は更新対象にできない。
fn entry_name(path: &str) -> Result<&Path, i32> {
    let relative = relative(path)?;
    if matches!(path.rsplit('/').next(), None | Some("" | ".")) {
        return Err(WASI_ERRNO_INVAL);
    }
    Ok(relative)
}

impl Preopen {
    fn lookup(preopen: Option<&Self>, fd: i32) -> Result<&Self, i32> {
        preopen.filter(|_| fd == PREOPEN_FD).ok_or(WASI_ERRNO_BADF)
    }

    fn open(&self, mode: PathOpenMode, name: &str) -> Result<FileState, i32> {
        match mode {
            PathOpenMode::Read => {
                let path = entry_name(name)?;
                let metadata = self.dir.symlink_metadata(path).map_err(errno)?;
                if metadata.is_dir() {
                    return Err(WASI_ERRNO_ISDIR);
                }
                if !metadata.is_file() {
                    return Err(WASI_ERRNO_NOTCAPABLE);
                }
                let data = self.dir.read(path).map_err(errno)?;
                Ok(FileState::Read { data, pos: 0 })
            }
            PathOpenMode::WriteCreateTruncate => {
                if self.access == Access::ReadOnly {
                    return Err(WASI_ERRNO_NOTCAPABLE);
                }
                let path = entry_name(name)?;
                match self.dir.symlink_metadata(path) {
                    Ok(metadata) if metadata.is_dir() => return Err(WASI_ERRNO_ISDIR),
                    Ok(metadata) if !metadata.is_file() => return Err(WASI_ERRNO_NOTCAPABLE),
                    Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(errno(error)),
                    _ => {}
                }
                let mut options = OpenOptions::new();
                options.write(true).create(true).truncate(true);
                let file = self.dir.open_with(path, &options).map_err(errno)?.into_std();
                Ok(FileState::Write { file })
            }
            PathOpenMode::ReadDir => {
                let path = relative(name)?;
                let mut entries = Vec::new();
                for entry in self.dir.read_dir(path).map_err(errno)? {
                    let entry = entry.map_err(errno)?;
                    let name = entry.file_name().into_string().map_err(|_| WASI_ERRNO_ILSEQ)?;
                    entries.push(DirEntryState {
                        name: name.into_bytes(),
                        filetype: filetype(entry.file_type().map_err(errno)?),
                    });
                }
                entries.sort_by(|a, b| a.name.cmp(&b.name));
                Ok(FileState::Dir { entries })
            }
        }
    }

    fn stat(&self, name: &str) -> Result<[u8; 64], i32> {
        let metadata = self.dir.symlink_metadata(relative(name)?).map_err(errno)?;
        let mut stat = [0; 64];
        stat[16] = filetype(metadata.file_type());
        stat[32..40].copy_from_slice(&metadata.len().to_le_bytes());
        Ok(stat)
    }

    /// ディレクトリ作成は一階層、削除はファイル一件または空ディレクトリ一件に限る。
    fn change(&self, operation: Mutation, name: &str) -> Result<(), i32> {
        if self.access != Access::Work {
            return Err(WASI_ERRNO_NOTCAPABLE);
        }
        let path = entry_name(name)?;
        if matches!(operation, Mutation::CreateDirectory) {
            return self.dir.create_dir(path).map_err(errno);
        }
        let metadata = self.dir.symlink_metadata(path).map_err(errno)?;
        if metadata.file_type().is_symlink() {
            return Err(WASI_ERRNO_NOTCAPABLE);
        }
        match operation {
            Mutation::RemoveDirectory if !metadata.is_dir() => Err(WASI_ERRNO_NOTDIR),
            Mutation::RemoveDirectory => self.dir.remove_dir(path).map_err(errno),
            Mutation::UnlinkFile if metadata.is_dir() => Err(WASI_ERRNO_ISDIR),
            Mutation::UnlinkFile if metadata.is_file() => self.dir.remove_file(path).map_err(errno),
            _ => Err(WASI_ERRNO_NOTCAPABLE),
        }
    }
}
