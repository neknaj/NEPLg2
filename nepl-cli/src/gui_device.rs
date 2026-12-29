//! Wasm から OS への入出力。画素面とイベントを呼び出し元のインスタンスごとに管理する。
use std::collections::BTreeMap;
use std::ops::Range;

use nepl_gui_native::{
    device::{Display, Transfer},
    NativeFontResourceHost,
};
use wasmi::{Caller, Linker};

use super::AllocState;

const INVALID_GEOMETRY: i32 = -2;
const INVALID_COMMAND: i32 = -3;
const EXHAUSTED: i32 = -4;
const BACKEND_FAILURE: i32 = -5;
const MISSING: i32 = -6;

/// ホストは表示装置の入力と転送を担当する。部品の位置と操作の意味は NEPL が決定する。
trait Output {
    fn present(&mut self, transfer: Transfer<'_>) -> Result<(), i32>;
    fn wait(&mut self, timeout: i32) -> Result<Option<[i32; 8]>, i32>;
}

impl Output for Display {
    fn present(&mut self, transfer: Transfer<'_>) -> Result<(), i32> {
        Display::transfer(self, transfer)
    }

    fn wait(&mut self, timeout: i32) -> Result<Option<[i32; 8]>, i32> {
        Display::wait(self, timeout)
    }
}

struct Window {
    width: i32,
    height: i32,
    port: Box<dyn Output>,
    presented: bool,
}

type Open = dyn FnMut(i32, i32, &str) -> Result<Box<dyn Output>, i32>;

pub(super) struct Devices {
    windows: BTreeMap<i32, Window>,
    next: Option<i32>,
    open: Box<Open>,
    event: [i32; 10],
    fields: usize,
    snapshot: Option<(Vec<u8>, Vec<u8>)>,
}

impl Default for Devices {
    fn default() -> Self {
        Self {
            windows: BTreeMap::new(),
            next: Some(1),
            open: Box::new(|w, h, title| Ok(Box::new(Display::open(w, h, title)?))),
            event: [0; 10],
            fields: 0,
            snapshot: None,
        }
    }
}

fn region(addr: i32, count: i32, capacity: usize) -> Result<Range<usize>, i32> {
    let start = usize::try_from(addr).map_err(|_| INVALID_COMMAND)?;
    let size = usize::try_from(count).map_err(|_| INVALID_COMMAND)?;
    let end = start
        .checked_add(size)
        .filter(|&end| end <= capacity)
        .ok_or(INVALID_COMMAND)?;
    Ok(start..end)
}

fn font_status(code: i32) -> i32 {
    use nepl_gui_native::*;
    match code {
        GUI_NATIVE_FONT_RESOURCE_STATUS_UNSUPPORTED => -1,
        GUI_NATIVE_FONT_RESOURCE_STATUS_MISSING_RESOURCE => MISSING,
        GUI_NATIVE_FONT_RESOURCE_STATUS_RESOURCE_EXHAUSTED => EXHAUSTED,
        GUI_NATIVE_FONT_RESOURCE_STATUS_INVALID_PATH
        | GUI_NATIVE_FONT_RESOURCE_STATUS_PAYLOAD_NOT_BINARY => INVALID_COMMAND,
        _ => BACKEND_FAILURE,
    }
}

impl Devices {
    fn create(&mut self, width: i32, height: i32, title: &[u8]) -> Result<i32, i32> {
        if width <= 0
            || height <= 0
            || width.checked_mul(1000).is_none()
            || height.checked_mul(1000).is_none()
            || width
                .checked_mul(height)
                .and_then(|n| n.checked_mul(4))
                .is_none()
        {
            return Err(INVALID_GEOMETRY);
        }
        let id = self.next.ok_or(EXHAUSTED)?;
        if title.contains(&0) {
            return Err(INVALID_COMMAND);
        }
        let label = std::str::from_utf8(title).map_err(|_| INVALID_COMMAND)?;
        let port = (self.open)(width, height, label)?;
        self.windows.insert(
            id,
            Window {
                width,
                height,
                port,
                presented: false,
            },
        );
        self.next = id.checked_add(1);
        Ok(id)
    }

    fn present(
        &mut self,
        id: i32,
        width: i32,
        height: i32,
        stride: i32,
        pixels: &[u8],
    ) -> Result<i32, i32> {
        let window = self.windows.get(&id).ok_or(INVALID_COMMAND)?;
        if (window.width, window.height) != (width, height) {
            return Err(INVALID_GEOMETRY);
        }
        self.present_region(id, width, height, stride, pixels, [0, 0, width, height])
    }

    fn present_region(
        &mut self,
        id: i32,
        width: i32,
        height: i32,
        stride: i32,
        pixels: &[u8],
        rect: [i32; 4],
    ) -> Result<i32, i32> {
        let window = self.windows.get_mut(&id).ok_or(INVALID_COMMAND)?;
        let transfer = Transfer::new(width, height, stride, pixels, rect)?;
        if transfer.is_empty() {
            return Ok(0);
        }
        if !transfer.is_full()
            && (!window.presented || (width, height) != (window.width, window.height))
        {
            return Err(INVALID_GEOMETRY);
        }
        window.port.present(transfer)?;
        window.presented = true;
        window.width = width;
        window.height = height;
        Ok(0)
    }

    fn close(&mut self, id: i32) -> i32 {
        if self.windows.remove(&id).is_none() {
            return INVALID_COMMAND;
        }
        self.fields = 0;
        0
    }

    fn wait(&mut self, id: i32, timeout: i32) -> Result<i32, i32> {
        self.fields = 0;
        if timeout < 0 {
            return Err(INVALID_COMMAND);
        }
        let window = self.windows.get_mut(&id).ok_or(INVALID_COMMAND)?;
        let Some(raw) = window.port.wait(timeout)? else {
            return Ok(0);
        };
        self.event[..8].copy_from_slice(&raw);
        self.fields = match raw[0] {
            2 => {
                if raw[6] <= 0 || raw[7] <= 0 {
                    return Err(INVALID_GEOMETRY);
                }
                self.event[8] = window.width;
                self.event[9] = window.height;
                10
            }
            3 | 5 => 4,
            4 => 2,
            6 => 3,
            _ => return Err(INVALID_COMMAND),
        };
        Ok(raw[0])
    }

    fn field(&self, index: i32) -> i32 {
        if index > 0 && (index as usize) < self.fields {
            self.event[index as usize]
        } else {
            INVALID_COMMAND
        }
    }

    /// サイズの照会と転送の間にディスク上のファイルが置換されても、同じ内容を返す。
    fn resource(&mut self, host: &NativeFontResourceHost, name: &[u8]) -> Result<&[u8], i32> {
        if !name.starts_with(b"fonts/") {
            return Err(INVALID_COMMAND);
        }
        if self.snapshot.as_ref().is_none_or(|(path, _)| path != name) {
            self.snapshot = None;
            let bytes = host.read_resource_bytes(name).map_err(font_status)?;
            self.snapshot = Some((name.to_vec(), bytes));
        }
        self.snapshot
            .as_ref()
            .map(|(_, bytes)| bytes.as_slice())
            .ok_or(BACKEND_FAILURE)
    }

    fn transfer(
        &mut self,
        host: &NativeFontResourceHost,
        name: &[u8],
        dst: &mut [u8],
    ) -> Result<i32, i32> {
        let bytes = self.resource(host, name)?;
        if bytes.len() != dst.len() {
            return Err(INVALID_COMMAND);
        }
        dst.copy_from_slice(bytes);
        self.snapshot = None;
        Ok(0)
    }
}

/// 転送中だけゲストメモリを借用し、ホストには次回の呼び出しまで参照を保持させない。
fn with_memory(
    mut caller: Caller<'_, AllocState>,
    f: impl FnOnce(&mut [u8], &mut AllocState) -> Result<i32, i32>,
) -> i32 {
    let Some(memory) = caller.get_export("memory").and_then(|e| e.into_memory()) else {
        return INVALID_COMMAND;
    };
    let (bytes, state) = memory.data_and_store_mut(&mut caller);
    f(bytes, state).unwrap_or_else(|code| code)
}

pub(super) fn register(linker: &mut Linker<AllocState>) -> anyhow::Result<()> {
    const MODULE: &str = "nepl_gui";
    let origin = std::time::Instant::now();
    linker.func_wrap(MODULE, "monotonic_clock_ms", move || {
        i64::try_from(origin.elapsed().as_millis()).unwrap_or(i64::from(BACKEND_FAILURE))
    })?;
    linker.func_wrap(
        MODULE,
        "window_open",
        |caller: Caller<'_, AllocState>, width: i32, height: i32, addr: i32, len: i32| {
            with_memory(caller, |mem, state| {
                let range = region(addr, len, mem.len())?;
                state.devices.create(width, height, &mem[range])
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "window_present",
        |caller: Caller<'_, AllocState>,
         id: i32,
         width: i32,
         height: i32,
         stride: i32,
         addr: i32,
         count: i32| {
            with_memory(caller, |mem, state| {
                let range = region(addr, count, mem.len())?;
                state
                    .devices
                    .present(id, width, height, stride, &mem[range])
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "window_transfer",
        |caller: Caller<'_, AllocState>,
         id: i32,
         width: i32,
         height: i32,
         stride: i32,
         addr: i32,
         count: i32,
         x: i32,
         y: i32,
         columns: i32,
         rows: i32| {
            with_memory(caller, |mem, state| {
                let range = region(addr, count, mem.len())?;
                state.devices.present_region(
                    id,
                    width,
                    height,
                    stride,
                    &mem[range],
                    [x, y, columns, rows],
                )
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "window_close",
        |mut caller: Caller<'_, AllocState>, id: i32| caller.data_mut().devices.close(id),
    )?;
    linker.func_wrap(
        MODULE,
        "window_wait",
        |mut caller: Caller<'_, AllocState>, id: i32, timeout: i32| {
            caller
                .data_mut()
                .devices
                .wait(id, timeout)
                .unwrap_or_else(|code| code)
        },
    )?;
    linker.func_wrap(
        MODULE,
        "event_field",
        |caller: Caller<'_, AllocState>, index: i32| caller.data().devices.field(index),
    )?;
    linker.func_wrap(
        MODULE,
        "resource_len",
        |caller: Caller<'_, AllocState>, addr: i32, len: i32| {
            with_memory(caller, |mem, state| {
                let range = region(addr, len, mem.len())?;
                state.devices.snapshot = None;
                let bytes = state
                    .devices
                    .resource(&state.native_font_resources, &mem[range])?;
                i32::try_from(bytes.len()).map_err(|_| EXHAUSTED)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "resource_read",
        |caller: Caller<'_, AllocState>, addr: i32, len: i32, dst: i32, count: i32| {
            with_memory(caller, |mem, state| {
                let range = region(addr, len, mem.len())?;
                if range.len() > nepl_gui_native::GUI_NATIVE_FONT_RESOURCE_MAX_PATH_BYTES {
                    return Err(INVALID_COMMAND);
                }
                let name = mem[range].to_vec();
                let target = region(dst, count, mem.len())?;
                state
                    .devices
                    .transfer(&state.native_font_resources, &name, &mut mem[target])
            })
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
