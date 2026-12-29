use super::*;
use crate::{run_wasm_with_devices, CompileTarget};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::rc::Rc;

type Frames = Rc<RefCell<Vec<Vec<u8>>>>;

struct Recorder {
    frames: Frames,
    pending: VecDeque<[i32; 8]>,
}

impl Output for Recorder {
    fn present(&mut self, transfer: Transfer<'_>) -> Result<(), i32> {
        let pixels = transfer
            .rows()
            .flat_map(|(_, row)| row.iter().copied())
            .collect();
        self.frames.borrow_mut().push(pixels);
        Ok(())
    }

    fn wait(&mut self, _: i32) -> Result<Option<[i32; 8]>, i32> {
        Ok(self.pending.pop_front())
    }
}

fn recording(events: Vec<[i32; 8]>) -> (Devices, Frames) {
    let frames = Frames::default();
    let output = frames.clone();
    let open = Box::new(move |_: i32, _: i32, _: &str| {
        let device: Box<dyn Output> = Box::new(Recorder {
            frames: output.clone(),
            pending: events.clone().into(),
        });
        Ok(device)
    });
    (
        Devices {
            open,
            ..Default::default()
        },
        frames,
    )
}

fn run(wasm: &[u8], root: Option<&Path>, devices: Devices) -> i32 {
    run_wasm_with_devices(
        wasm,
        CompileTarget::Wasi,
        vec!["test".into()],
        root,
        #[cfg(any(unix, windows))]
        &Default::default(),
        devices,
    )
    .unwrap()
}

#[test]
fn wasm_reads_the_monotonic_clock_without_opening_a_window() {
    let wasm = wat::parse_str(
        r#"(module
            (import "nepl_gui" "monotonic_clock_ms" (func $now (result i64)))
            (memory (export "memory") 1)
            (func (export "main") (result i32) (local $first i64)
                (local.set $first (call $now))
                (i32.or (i64.lt_s (local.get $first) (i64.const 0))
                        (i64.lt_s (call $now) (local.get $first)))))"#,
    )
    .unwrap();
    assert_eq!(run(&wasm, None, Devices::default()), 0);
}

#[test]
fn presentation_checks_shape_and_retires_each_handle() {
    let (mut ports, frames) = recording(vec![]);
    for (w, h) in [(0, 1), (1, -1), (1 << 23, 1), (65536, 65536)] {
        assert_eq!(ports.create(w, h, b""), Err(INVALID_GEOMETRY));
    }
    for title in [b"\xff", b"\0"] {
        assert_eq!(ports.create(1, 1, title), Err(INVALID_COMMAND));
    }
    let left = ports.create(2, 1, "画像".as_bytes()).unwrap();
    let right = ports.create(2, 1, b"second").unwrap();
    let pixels = [5, 4, 3, 255, 128, 33, 99, 255];
    assert_eq!(ports.present(left, 1, 2, 4, &pixels), Err(INVALID_GEOMETRY));
    assert_eq!(ports.present(left, 2, 1, 9, &pixels), Err(INVALID_GEOMETRY));
    assert_eq!(
        ports.present(left, 2, 1, 8, &pixels[..7]),
        Err(INVALID_GEOMETRY)
    );
    assert_eq!(ports.close(left), 0);
    assert_eq!(ports.close(left), INVALID_COMMAND);
    assert_eq!(ports.present(left, 2, 1, 8, &pixels), Err(INVALID_COMMAND));
    assert_eq!(ports.present(right, 2, 1, 8, &pixels), Ok(0));
    assert_eq!(*frames.borrow(), vec![pixels.to_vec()]);
    assert_ne!(ports.create(2, 1, b"third").unwrap(), left);
    ports.next = Some(i32::MAX);
    assert_eq!(ports.create(1, 1, b""), Ok(i32::MAX));
    assert_eq!(ports.create(1, 1, b""), Err(EXHAUSTED));
}

#[test]
fn frame_resize_and_rectangular_transfer_commit_together() {
    let (mut ports, frames) = recording(vec![
        [2, 3, 34, 1, 500, 500, 3500, 2250],
        [2, 3, 34, 1, 500, 500, 3500, 2250],
    ]);
    let id = ports.create(2, 1, b"frame").unwrap();
    let first = [5, 4, 3, 255, 128, 33, 99, 255];
    let other = [6, 7, 8, 255, 93, 94, 95, 255];
    assert_eq!(
        ports.present_region(id, 2, 1, 8, &first, [1, 0, 1, 1]),
        Err(INVALID_GEOMETRY)
    );
    assert_eq!(
        ports.present_region(id, 2, 1, 8, &first, [0, 0, 2, 1]),
        Ok(0)
    );
    for rect in [
        [-1, 0, 1, 1],
        [0, 0, -1, 1],
        [0, 0, 2, 2],
        [1, 0, i32::MAX, 1],
        [i32::MAX, 0, 1, 1],
    ] {
        assert_eq!(
            ports.present_region(id, 2, 1, 8, &other, rect),
            Err(INVALID_GEOMETRY)
        );
    }
    assert_eq!(
        ports.present_region(id, 2, 1, 8, &other, [2, 1, 0, 0]),
        Ok(0)
    );
    assert_eq!(
        ports.present_region(id, 1, 2, 4, &other, [0, 0, 1, 1]),
        Err(INVALID_GEOMETRY)
    );
    assert_eq!(ports.wait(id, 0), Ok(2));
    assert_eq!([ports.field(8), ports.field(9)], [2, 1]);
    assert_eq!(
        ports.present_region(id, 1, 2, 4, &other, [0, 0, 1, 2]),
        Ok(0)
    );
    assert_eq!(
        ports.present_region(id, 1, 2, 4, &first, [0, 1, 1, 1]),
        Ok(0)
    );
    assert_eq!(ports.wait(id, 0), Ok(2));
    assert_eq!([ports.field(8), ports.field(9)], [1, 2]);
    assert_eq!(
        *frames.borrow(),
        vec![first.to_vec(), other.to_vec(), first[4..].to_vec()]
    );
    assert_eq!(ports.close(id), 0);
    assert_eq!(
        ports.present_region(id, 2, 1, 8, &first, [0, 0, 2, 1]),
        Err(INVALID_COMMAND)
    );
}

#[test]
fn event_fields_expire_at_the_next_wait() {
    let (mut ports, _) = recording(vec![
        [2, 3, 34, 1, -500, 1500, 3500, 2250],
        [5, 4, 0, 0, 0, 0, 0, 0],
        [2, 3, 34, 1, 0, 0, 0, 0],
        [4, 0x1f310, 0, 0, 0, 0, 0, 0],
    ]);
    let id = ports.create(2, 1, b"title").unwrap();
    assert_eq!(ports.wait(id, -1), Err(INVALID_COMMAND));
    assert_eq!(ports.wait(id, 0), Ok(2));
    assert_eq!(
        (1..=9).map(|i| ports.field(i)).collect::<Vec<_>>(),
        vec![3, 34, 1, -500, 1500, 3500, 2250, 2, 1]
    );
    assert_eq!(ports.wait(id, 0), Ok(5));
    assert_eq!(ports.field(1), 4);
    assert_eq!(ports.field(4), INVALID_COMMAND);
    assert_eq!(ports.wait(id, 0), Err(INVALID_GEOMETRY));
    assert_eq!(ports.field(1), INVALID_COMMAND);
    assert_eq!(ports.wait(id, 10), Ok(4));
    assert_eq!(ports.field(1), 0x1f310);
    assert_eq!(ports.wait(id, 0), Ok(0));
    assert_eq!(ports.field(1), INVALID_COMMAND);
    assert_eq!(ports.close(id), 0);
    assert_eq!(ports.wait(id, 0), Err(INVALID_COMMAND));
}

#[test]
fn font_snapshot_retains_content_until_successful_transfer() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("fonts")).unwrap();
    let file = dir.path().join("fonts/Fixture.ttf");
    let name = b"fonts/Fixture.ttf";
    let host = NativeFontResourceHost::with_resource_root(dir.path()).unwrap();
    let mut ports = Devices::default();
    assert_eq!(ports.resource(&host, b"other.ttf"), Err(INVALID_COMMAND));
    assert_eq!(ports.resource(&host, name), Err(MISSING));
    fs::write(&file, [0, 255, 47]).unwrap();
    assert_eq!(ports.resource(&host, name).unwrap(), &[0, 255, 47]);
    fs::write(&file, [7, 8, 9]).unwrap();
    let mut dst = [33; 3];
    assert_eq!(
        ports.transfer(&host, name, &mut dst[..2]),
        Err(INVALID_COMMAND)
    );
    assert_eq!(dst, [33; 3]);
    assert_eq!(ports.transfer(&host, name, &mut dst), Ok(0));
    assert_eq!(dst, [0, 255, 47]);
    assert_eq!(ports.resource(&host, name).unwrap(), &[7, 8, 9]);
}

#[test]
fn wasm_transfers_only_complete_in_bounds_frames() {
    let (ports, frames) = recording(vec![]);
    let wasm = wat::parse_str(r#"(module
        (import "nepl_gui" "window_open" (func $open (param i32 i32 i32 i32) (result i32)))
        (import "nepl_gui" "window_present" (func $present (param i32 i32 i32 i32 i32 i32) (result i32)))
        (import "nepl_gui" "window_close" (func $close (param i32) (result i32)))
        (memory (export "memory") 1)
        (data (i32.const 65532) "\55\aa\00\ff")
        (func (export "main") (result i32) (local $id i32)
            (local.set $id (call $open (i32.const 1) (i32.const 1) (i32.const 0) (i32.const 0)))
            (if (i32.ne (call $present (local.get $id) (i32.const 1) (i32.const 1)
                    (i32.const 4) (i32.const 65533) (i32.const 4)) (i32.const -3))
                (then unreachable))
            (if (call $present (local.get $id) (i32.const 1) (i32.const 1)
                    (i32.const 4) (i32.const 65532) (i32.const 4))
                (then unreachable))
            (call $close (local.get $id))))"#).unwrap();
    assert_eq!(run(&wasm, None, ports), 0);
    assert_eq!(*frames.borrow(), vec![vec![85, 170, 0, 255]]);
}

/// Web 版と同じ Wasm と書体で、実際の入力経路から表示面を記録する。
#[test]
#[ignore = "requires the compiled gui_counter sample and font resources"]
fn counter_device_frames() {
    let wasm = fs::read(std::env::var_os("NEPL_GUI_COUNTER_WASM").unwrap()).unwrap();
    let root = std::env::var_os("NEPL_GUI_FONT_ROOT").unwrap();
    let dst = std::env::var_os("NEPL_GUI_FRAME_DIR").unwrap();
    let pointer = |kind: i32, x: i32| [2, kind, 1, 1, x, 105000, 220000, 142000];
    let down = pointer(2, 110000);
    let up = pointer(3, 110000);
    let mut events = vec![down, pointer(4, 110000), up, down, pointer(3, 202000)];
    for _ in 0..10 {
        events.extend([down, up]);
    }
    events.push([5, 4, 0, 0, 0, 0, 0, 0]);
    let raw: Vec<u8> = events
        .iter()
        .flatten()
        .flat_map(|word| word.to_le_bytes())
        .collect();
    fs::write(Path::new(&dst).join("events.bin"), raw).unwrap();
    let (ports, frames) = recording(events);
    assert_eq!(run(&wasm, Some(Path::new(&root)), ports), 0);
    let frames = frames.borrow();
    assert_eq!(frames.len(), 11);
    for (i, bytes) in frames.iter().enumerate() {
        assert_eq!(bytes.len(), 220 * 142 * 4);
        assert!(bytes.chunks_exact(4).all(|pixel| pixel[3] == 255));
        assert!(!frames[..i].contains(bytes));
        fs::write(Path::new(&dst).join(format!("{i}.rgba")), bytes).unwrap();
    }
}
