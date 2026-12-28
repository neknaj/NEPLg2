//! WASI Preview 1 の引数と戻り値を扱う。
//! ホスト側の更新を始める前に、ゲストが指定した入出力領域を検査する。

use std::ops::Range;

use wasmi::{Caller, Linker};

use super::{
    path_open_mode, DirEntryState, FileState, Mutation, Preopen, WASI_ERRNO_BADF, WASI_ERRNO_ILSEQ,
    WASI_ERRNO_INVAL,
};
use crate::{AllocState, WASI_ERRNO_FAULT};

const MODULE: &str = "wasi_snapshot_preview1";
const WASI_ERRNO_MFILE: i32 = 33;

fn access(
    mut caller: Caller<'_, AllocState>,
    run: impl FnOnce(&mut [u8], &mut AllocState) -> Result<(), i32>,
) -> i32 {
    let Some(memory) = caller.get_export("memory").and_then(|e| e.into_memory()) else {
        return WASI_ERRNO_FAULT;
    };
    let (bytes, state) = memory.data_and_store_mut(&mut caller);
    match run(bytes, state) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

fn range(size: usize, ptr: i32, len: i32) -> Result<Range<usize>, i32> {
    let start = usize::try_from(ptr).map_err(|_| WASI_ERRNO_FAULT)?;
    let length = usize::try_from(len).map_err(|_| WASI_ERRNO_FAULT)?;
    let end = start.checked_add(length).ok_or(WASI_ERRNO_FAULT)?;
    if end > size {
        return Err(WASI_ERRNO_FAULT);
    }
    Ok(start..end)
}

fn path(bytes: &[u8], ptr: i32, len: i32) -> Result<&str, i32> {
    let data = &bytes[range(bytes.len(), ptr, len)?];
    std::str::from_utf8(data).map_err(|_| WASI_ERRNO_ILSEQ)
}

/// fd_readdir の出力が容量未満なら列挙は完了する。残りが少ない場合は最後の項目を
/// 途中まで書き、呼び出し側が直前の d_next から再開できるようにする。
pub(super) fn write_entries(
    entries: &[DirEntryState],
    cookie: i64,
    output: &mut [u8],
) -> Result<usize, i32> {
    let first = usize::try_from(cookie).map_err(|_| WASI_ERRNO_INVAL)?;
    if first > entries.len() {
        return Err(WASI_ERRNO_INVAL);
    }
    let mut used = 0;
    for (idx, entry) in entries.iter().enumerate().skip(first) {
        if used == output.len() {
            break;
        }
        let name_len = u32::try_from(entry.name.len()).map_err(|_| WASI_ERRNO_INVAL)?;
        let next = u64::try_from(idx + 1).map_err(|_| WASI_ERRNO_INVAL)?;
        let mut header = [0u8; 24];
        header[0..8].copy_from_slice(&next.to_le_bytes());
        header[16..20].copy_from_slice(&name_len.to_le_bytes());
        header[20] = entry.filetype;
        for part in [header.as_slice(), entry.name.as_slice()] {
            let size = part.len().min(output.len() - used);
            output[used..used + size].copy_from_slice(&part[..size]);
            used += size;
        }
    }
    Ok(used)
}

pub(crate) fn register(linker: &mut Linker<AllocState>) -> anyhow::Result<()> {
    linker.func_wrap(
        MODULE,
        "path_open",
        |caller: Caller<'_, AllocState>,
         dirfd: i32,
         dirflags: i32,
         path_ptr: i32,
         path_len: i32,
         oflags: i32,
         rights_base: i64,
         rights_inherit: i64,
         fdflags: i32,
         fd_out: i32| {
            access(caller, |bytes, state| {
                if dirflags != 0 || fdflags != 0 {
                    return Err(WASI_ERRNO_INVAL);
                }
                let mode = path_open_mode(oflags, rights_base, rights_inherit)?;
                let root = Preopen::lookup(state.preopen.as_ref(), dirfd)?;
                let output = range(bytes.len(), fd_out, 4)?;
                let name = path(bytes, path_ptr, path_len)?;
                let fd = state.next_fd;
                let next = fd.checked_add(1).ok_or(WASI_ERRNO_MFILE)?;
                let file = root.open(mode, name)?;
                state.files.insert(fd, file);
                state.next_fd = next;
                bytes[output].copy_from_slice(&fd.to_le_bytes());
                Ok(())
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "path_filestat_get",
        |caller: Caller<'_, AllocState>, dirfd: i32, flags: i32, ptr: i32, len: i32, buf: i32| {
            access(caller, |bytes, state| {
                if flags != 0 {
                    return Err(WASI_ERRNO_INVAL);
                }
                let root = Preopen::lookup(state.preopen.as_ref(), dirfd)?;
                let output = range(bytes.len(), buf, 64)?;
                let stat = root.stat(path(bytes, ptr, len)?)?;
                bytes[output].copy_from_slice(&stat);
                Ok(())
            })
        },
    )?;
    for (name, operation) in [
        ("path_create_directory", Mutation::CreateDirectory),
        ("path_unlink_file", Mutation::UnlinkFile),
        ("path_remove_directory", Mutation::RemoveDirectory),
    ] {
        linker.func_wrap(
            MODULE,
            name,
            move |caller: Caller<'_, AllocState>, dirfd: i32, ptr: i32, len: i32| {
                access(caller, |bytes, state| {
                    let root = Preopen::lookup(state.preopen.as_ref(), dirfd)?;
                    root.change(operation, path(bytes, ptr, len)?)
                })
            },
        )?;
    }
    linker.func_wrap(
        MODULE,
        "fd_readdir",
        |caller: Caller<'_, AllocState>, fd: i32, buf: i32, len: i32, cookie: i64, bufused: i32| {
            access(caller, |bytes, state| {
                let output = range(bytes.len(), buf, len)?;
                let count = range(bytes.len(), bufused, 4)?;
                let Some(FileState::Dir { entries }) = state.files.get(&fd) else {
                    return Err(WASI_ERRNO_BADF);
                };
                let used = write_entries(entries, cookie, &mut bytes[output])?;
                bytes[count].copy_from_slice(&(used as u32).to_le_bytes());
                Ok(())
            })
        },
    )?;
    Ok(())
}
