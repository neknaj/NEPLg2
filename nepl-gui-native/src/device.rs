//! OS への画素転送と入力の受信。描画、座標変換、終了判断は NEPL が担う。

pub use backend::Display;

const INVALID_GEOMETRY: i32 = -2;

/// 画素数、ABI 上のバイト数と千分の一画素単位の寸法を検査する。
fn pixel_count(width: i32, height: i32) -> Result<usize, i32> {
    if width <= 0 || height <= 0 {
        return Err(INVALID_GEOMETRY);
    }
    width.checked_mul(1000).ok_or(INVALID_GEOMETRY)?;
    height.checked_mul(1000).ok_or(INVALID_GEOMETRY)?;
    let count = width.checked_mul(height).ok_or(INVALID_GEOMETRY)?;
    count.checked_mul(4).ok_or(INVALID_GEOMETRY)?;
    Ok(count as usize)
}

/// 転送が完了するまで呼び出し側の RGBA8888 画素列を借用する。
#[derive(Clone, Copy, Debug)]
pub struct Transfer<'a> {
    size: (usize, usize),
    rect: [usize; 4],
    bytes: &'a [u8],
}

impl<'a> Transfer<'a> {
    pub fn new(
        width: i32,
        height: i32,
        stride: i32,
        bytes: &'a [u8],
        rect: [i32; 4],
    ) -> Result<Self, i32> {
        let count = pixel_count(width, height)?;
        let [x, y, columns, rows] = rect;
        if stride != width * 4
            || bytes.len() != count * 4
            || rect.iter().any(|n| *n < 0)
            || x > width - columns
            || y > height - rows
        {
            return Err(INVALID_GEOMETRY);
        }
        Ok(Self {
            size: (width as usize, height as usize),
            rect: rect.map(|n| n as usize),
            bytes,
        })
    }

    pub fn is_full(self) -> bool {
        self.rect == [0, 0, self.size.0, self.size.1]
    }

    pub fn is_empty(self) -> bool {
        self.rect[2] == 0 || self.rect[3] == 0
    }

    /// 更新する各行の先頭画素の番号と、該当する画素列を返す。
    pub fn rows(self) -> impl Iterator<Item = (usize, &'a [u8])> {
        let [x, y, width, height] = self.rect;
        (y..y + height).map(move |row| {
            let first = row * self.size.0 + x;
            (first, &self.bytes[first * 4..(first + width) * 4])
        })
    }
}

#[cfg(not(all(feature = "window", not(target_arch = "wasm32"))))]
mod backend {
    pub struct Display(std::convert::Infallible);

    impl Display {
        pub fn open(_width: i32, _height: i32, _title: &str) -> Result<Self, i32> {
            Err(-1)
        }

        pub fn present(&mut self, _rgba: &[u8]) -> Result<(), i32> {
            match self.0 {}
        }

        pub fn transfer(&mut self, _frame: super::Transfer<'_>) -> Result<(), i32> {
            match self.0 {}
        }

        pub fn wait(&mut self, _timeout_ms: i32) -> Result<Option<[i32; 8]>, i32> {
            match self.0 {}
        }
    }

    #[test]
    fn window_backend_is_unavailable() {
        assert!(matches!(Display::open(1, 1, "test"), Err(-1)));
    }
}

#[cfg(all(feature = "window", not(target_arch = "wasm32")))]
mod backend {
    use super::{pixel_count, Transfer, INVALID_GEOMETRY};
    use crate::native_pack_rgb0_pixel;
    use minifb::{InputCallback, Key, MouseButton, MouseMode, ScaleMode, Window, WindowOptions};
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    const INVALID_COMMAND: i32 = -3;
    const RESOURCE_EXHAUSTED: i32 = -4;
    const BACKEND_FAILURE: i32 = -5;

    /// 不正な入力は前回の転送領域を変更する前に拒否する。
    fn transfer_opaque(pixels: &mut [u32], rgba: &[u8]) -> Result<(), i32> {
        if pixels.len().checked_mul(4) != Some(rgba.len())
            || rgba.chunks_exact(4).any(|pixel| pixel[3] != 255)
        {
            return Err(INVALID_COMMAND);
        }
        pack_opaque(pixels, rgba);
        Ok(())
    }

    fn pack_opaque(pixels: &mut [u32], rgba: &[u8]) {
        for (out, pixel) in pixels.iter_mut().zip(rgba.chunks_exact(4)) {
            *out = native_pack_rgb0_pixel(pixel[0], pixel[1], pixel[2]);
        }
    }

    fn reserve(buffer: &mut Vec<u32>, count: usize) -> Result<(), i32> {
        buffer.clear();
        buffer
            .try_reserve_exact(count)
            .map_err(|_| RESOURCE_EXHAUSTED)
    }

    fn write_rect(
        pixels: &mut [u32],
        backup: &mut Vec<u32>,
        frame: Transfer<'_>,
    ) -> Result<(), i32> {
        if frame
            .rows()
            .any(|(_, bytes)| bytes.chunks_exact(4).any(|pixel| pixel[3] != 255))
        {
            return Err(INVALID_COMMAND);
        }
        reserve(backup, frame.rect[2] * frame.rect[3])?;
        for (first, bytes) in frame.rows() {
            let target = &mut pixels[first..first + frame.rect[2]];
            backup.extend_from_slice(target);
            pack_opaque(target, bytes);
        }
        Ok(())
    }

    fn restore_rect(pixels: &mut [u32], backup: &[u32], frame: Transfer<'_>) {
        let width = frame.rect[2];
        for ((first, _), row) in frame.rows().zip(backup.chunks_exact(width)) {
            pixels[first..first + width].copy_from_slice(row);
        }
    }

    #[derive(Default)]
    struct Input {
        queue: VecDeque<[i32; 8]>,
        exhausted: bool,
        modifiers: u8,
        high_surrogate: Option<u16>,
    }

    impl Input {
        // minifb のコールバックから返せない確保エラーは wait で通知する。
        fn push(&mut self, event: [i32; 8]) {
            if self.queue.try_reserve(1).is_err() {
                self.exhausted = true;
            } else {
                self.queue.push_back(event);
            }
        }

        fn pop(&mut self) -> Result<Option<[i32; 8]>, i32> {
            if std::mem::take(&mut self.exhausted) {
                return Err(RESOURCE_EXHAUSTED);
            }
            Ok(self.queue.pop_front())
        }

        fn modifier_bits(&self) -> i32 {
            i32::from((self.modifiers | (self.modifiers >> 4)) & 15)
        }
    }

    struct Keys(Rc<RefCell<Input>>);

    impl InputCallback for Keys {
        fn set_key_state(&mut self, key: Key, down: bool) {
            let mut input = self.0.borrow_mut();
            // 左右を別々に保持し、一方を離しても他方の状態を維持する。
            let flag = match key {
                Key::LeftShift => 1,
                Key::LeftAlt => 2,
                Key::LeftCtrl => 4,
                Key::LeftSuper => 8,
                Key::RightShift => 16,
                Key::RightAlt => 32,
                Key::RightCtrl => 64,
                Key::RightSuper => 128,
                _ => 0,
            };
            if down {
                input.modifiers |= flag;
            } else {
                input.modifiers &= !flag;
            }
            let code = match key {
                Key::Tab => 9,
                Key::Enter | Key::NumPadEnter => 13,
                Key::Space => 32,
                Key::Up => 1001,
                Key::Down => 1002,
                Key::Right => 1003,
                Key::Left => 1004,
                Key::A => i32::from(b'A'),
                Key::B => i32::from(b'B'),
                Key::C => i32::from(b'C'),
                Key::D => i32::from(b'D'),
                Key::E => i32::from(b'E'),
                Key::F => i32::from(b'F'),
                Key::G => i32::from(b'G'),
                Key::H => i32::from(b'H'),
                Key::I => i32::from(b'I'),
                Key::J => i32::from(b'J'),
                Key::K => i32::from(b'K'),
                Key::L => i32::from(b'L'),
                Key::M => i32::from(b'M'),
                Key::N => i32::from(b'N'),
                Key::O => i32::from(b'O'),
                Key::P => i32::from(b'P'),
                Key::Q => i32::from(b'Q'),
                Key::R => i32::from(b'R'),
                Key::S => i32::from(b'S'),
                Key::T => i32::from(b'T'),
                Key::U => i32::from(b'U'),
                Key::V => i32::from(b'V'),
                Key::W => i32::from(b'W'),
                Key::X => i32::from(b'X'),
                Key::Y => i32::from(b'Y'),
                Key::Z => i32::from(b'Z'),
                _ => return,
            };
            let bits = input.modifier_bits();
            if bits & 8 == 0 {
                input.push([3, if down { 1 } else { 2 }, code, bits, 0, 0, 0, 0]);
            }
        }

        fn add_char(&mut self, value: u32) {
            let mut input = self.0.borrow_mut();
            // Windows の WM_CHAR は補助平面の文字を UTF-16 の 2 単位で渡す。
            let high = input.high_surrogate.take();
            if input.modifier_bits() & 14 != 0 {
                return;
            }
            let scalar = match value {
                0xd800..=0xdbff => {
                    input.high_surrogate = Some(value as u16);
                    return;
                }
                0xdc00..=0xdfff => {
                    high.and_then(|first| char::decode_utf16([first, value as u16]).next()?.ok())
                }
                _ => char::from_u32(value),
            };
            if let Some(ch) = scalar.filter(|ch| !ch.is_control()) {
                input.push([4, ch as i32, 0, 0, 0, 0, 0, 0]);
            }
        }
    }

    #[derive(Clone, Copy)]
    struct Sample {
        size: (i32, i32),
        open: bool,
        focused: bool,
        point: Option<(i32, i32)>,
        buttons: [bool; 3],
    }

    impl Sample {
        fn read(window: &mut Window) -> Result<Self, i32> {
            let (width, height) = window.get_size();
            let size = (
                i32::try_from(width).map_err(|_| INVALID_GEOMETRY)?,
                i32::try_from(height).map_err(|_| INVALID_GEOMETRY)?,
            );
            let point = window
                .get_unscaled_mouse_pos(MouseMode::Pass)
                .map(|(x, y)| ((x * 1000.0).round() as i32, (y * 1000.0).round() as i32));
            Ok(Self {
                size,
                open: window.is_open(),
                focused: window.is_active(),
                point,
                buttons: [MouseButton::Left, MouseButton::Right, MouseButton::Middle]
                    .map(|button| window.get_mouse_down(button)),
            })
        }

        // 最小化中は表示面の寸法を維持し、ポインター入力を停止する。
        // 閉鎖時だけは OS が返した寸法をそのまま渡す。
        fn visible(mut self, last: (i32, i32)) -> Self {
            if self.open && (self.size.0 == 0 || self.size.1 == 0) {
                self.size = last;
                self.point = None;
                self.buttons = [false; 3];
            }
            self
        }

        // minifb の AspectRatioStretch が表示した矩形を入力座標の基準とする。
        // 画像上の位置への変換と操作の判定は NEPL が行う。
        fn on_surface(mut self, size: (usize, usize)) -> Result<(Self, (i32, i32)), i32> {
            let (w, h) = self.size;
            if !self.open {
                return Ok((self, (0, 0)));
            }
            let aspect = size.0 as f32 / size.1 as f32;
            let (dw, dh) = if aspect > w as f32 / h as f32 {
                (w, (w as f32 / aspect) as i32)
            } else {
                ((h as f32 * aspect) as i32, h)
            };
            let milli = |n: i32| n.checked_mul(1000).ok_or(INVALID_GEOMETRY);
            if dw <= 0 || dh <= 0 {
                self.point = None;
                self.buttons = [false; 3];
                return Ok((self, (milli(w)?, milli(h)?)));
            }
            let left = milli((w - dw) / 2)?;
            let top = milli((h - dh) / 2)?;
            self.point = self
                .point
                .map(|(x, y)| (x.saturating_sub(left), y.saturating_sub(top)));
            Ok((self, (milli(dw)?, milli(dh)?)))
        }

        // minifb はポインタとウィンドウについて最新の観測値だけを返す。
        fn changes(self, previous: Self, extent: (i32, i32), input: &mut Input) {
            let (w, h) = self.size;
            let (dw, dh) = extent;
            // 閉じた OS ウィンドウに対する再転送を促す通知は発行しない。
            if !self.open {
                if previous.open {
                    input.push([5, 4, w, h, 0, 0, 0, 0]);
                }
                return;
            }
            if self.size != previous.size {
                input.push([5, 1, w, h, 0, 0, 0, 0]);
            }
            if !self.focused || self.point.is_none() {
                if previous.open && previous.focused && previous.buttons.contains(&true) {
                    if let Some((x, y)) = previous.point {
                        input.push([2, 4, 1, 0, x, y, dw, dh]);
                    }
                }
            }
            if !self.focused {
                input.modifiers = 0;
                input.high_surrogate = None;
            }
            if self.focused != previous.focused {
                input.push([5, if self.focused { 2 } else { 3 }, w, h, 0, 0, 0, 0]);
            }
            if !self.focused {
                return;
            }
            if let Some((x, y)) = self.point {
                if self.point != previous.point {
                    let button = match self.buttons {
                        [true, _, _] => 1,
                        [_, _, true] => 3,
                        [_, true, _] => 2,
                        _ => 0,
                    };
                    input.push([2, 1, 1, button, x, y, dw, dh]);
                }
                for (index, down) in self.buttons.into_iter().enumerate() {
                    if down != previous.buttons[index] {
                        let kind = if down { 2 } else { 3 };
                        input.push([2, kind, 1, index as i32 + 1, x, y, dw, dh]);
                    }
                }
            }
        }
    }

    /// ウィンドウの所有者。破棄時に minifb が OS のハンドルを解放する。
    pub struct Display {
        window: Window,
        pixels: Vec<u32>,
        scratch: Vec<u32>,
        presented: bool,
        size: (usize, usize),
        input: Rc<RefCell<Input>>,
        previous: Sample,
    }

    impl Display {
        pub fn open(width: i32, height: i32, title: &str) -> Result<Self, i32> {
            let count = pixel_count(width, height)?;
            if title.as_bytes().contains(&0) {
                return Err(INVALID_COMMAND);
            }
            let mut pixels = Vec::new();
            pixels
                .try_reserve_exact(count)
                .map_err(|_| RESOURCE_EXHAUSTED)?;
            pixels.resize(count, 0);
            let size = (width as usize, height as usize);
            let options = WindowOptions {
                resize: true,
                scale_mode: ScaleMode::AspectRatioStretch,
                ..WindowOptions::default()
            };
            let mut window =
                Window::new(title, size.0, size.1, options).map_err(|_| BACKEND_FAILURE)?;
            window.set_target_fps(0);
            let input = Rc::new(RefCell::new(Input::default()));
            window.set_input_callback(Box::new(Keys(Rc::clone(&input))));
            let previous = Sample::read(&mut window)?.visible((width, height));
            Ok(Self {
                window,
                pixels,
                scratch: Vec::new(),
                presented: false,
                size,
                input,
                previous,
            })
        }

        // minifb は同じ窓の update と update_with_buffer の併用を禁止する。
        // 待機中の再転送も入力を処理するため、両経路で同じ受信処理を使う。
        fn pump(&mut self) -> Result<(), i32> {
            let (width, height) = self.size;
            if self.window.is_open() {
                self.window
                    .update_with_buffer(&self.pixels, width, height)
                    .map_err(|_| BACKEND_FAILURE)?;
            }
            let current = Sample::read(&mut self.window)?.visible(self.previous.size);
            let (current, extent) = current.on_surface(self.size)?;
            current.changes(self.previous, extent, &mut self.input.borrow_mut());
            self.previous = current;
            Ok(())
        }

        pub fn present(&mut self, rgba: &[u8]) -> Result<(), i32> {
            let (w, h) = (self.size.0 as i32, self.size.1 as i32);
            self.transfer(Transfer::new(w, h, w * 4, rgba, [0, 0, w, h])?)
        }

        pub fn transfer(&mut self, frame: Transfer<'_>) -> Result<(), i32> {
            if !self.window.is_open() {
                return Err(BACKEND_FAILURE);
            }
            if frame.is_empty() {
                return Ok(());
            }
            if frame.is_full() {
                // 全面は裏面を用いる。表示の完了まで前面を保持する。
                let count = frame.size.0 * frame.size.1;
                reserve(&mut self.scratch, count)?;
                self.scratch.resize(count, 0);
                transfer_opaque(&mut self.scratch, frame.bytes)?;
                let previous = self.size;
                self.size = frame.size;
                std::mem::swap(&mut self.pixels, &mut self.scratch);
                if let Err(error) = self.pump() {
                    self.size = previous;
                    std::mem::swap(&mut self.pixels, &mut self.scratch);
                    return Err(error);
                }
                self.presented = true;
                return Ok(());
            }
            if !self.presented || self.size != frame.size {
                return Err(INVALID_GEOMETRY);
            }
            // 部分更新は指定範囲だけを退避し、転送に失敗した場合に復元する。
            write_rect(&mut self.pixels, &mut self.scratch, frame)?;
            if let Err(error) = self.pump() {
                restore_rect(&mut self.pixels, &self.scratch, frame);
                return Err(error);
            }
            Ok(())
        }

        pub fn wait(&mut self, timeout_ms: i32) -> Result<Option<[i32; 8]>, i32> {
            let timeout =
                Duration::from_millis(u64::try_from(timeout_ms).map_err(|_| INVALID_COMMAND)?);
            if let Some(event) = self.input.borrow_mut().pop()? {
                return Ok(Some(event));
            }
            if !self.previous.open {
                std::thread::sleep(timeout);
                return Ok(None);
            }
            let start = Instant::now();
            loop {
                self.pump()?;
                if let Some(event) = self.input.borrow_mut().pop()? {
                    return Ok(Some(event));
                }
                let remaining = timeout.saturating_sub(start.elapsed());
                if remaining.is_zero() {
                    return Ok(None);
                }
                std::thread::sleep(remaining.min(Duration::from_millis(8)));
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn dimensions_cover_the_whole_transfer_and_millipixel_extent() {
            assert_eq!(pixel_count(2, 3), Ok(6));
            for (w, h) in [(0, 1), (-1, 2), (1, 2_147_484), (32_768, 32_768)] {
                assert_eq!(pixel_count(w, h), Err(INVALID_GEOMETRY));
            }
        }

        #[test]
        fn rejected_pixels_do_not_change_the_previous_transfer() {
            let mut pixels = [0; 2];
            transfer_opaque(&mut pixels, &[1, 2, 3, 255, 4, 5, 6, 255]).unwrap();
            assert_eq!(pixels, [0x010203, 0x040506]);
            let previous = pixels;
            for invalid in [&[255; 7][..], &[255; 9], &[8, 8, 8, 255, 9, 9, 9, 254]] {
                assert_eq!(transfer_opaque(&mut pixels, invalid), Err(INVALID_COMMAND));
                assert_eq!(pixels, previous);
            }
        }

        #[test]
        fn update_rect_observes_only_selected_opaque_pixels_and_can_roll_back() {
            let mut pixels = [1, 2, 3, 4, 5, 6];
            let original = pixels;
            let mut scratch = Vec::new();
            let mut input = [0; 24];
            input[4..8].copy_from_slice(&[1, 2, 3, 255]);
            input[16..20].copy_from_slice(&[4, 5, 6, 255]);
            let frame = Transfer::new(3, 2, 12, &input, [1, 0, 1, 2]).unwrap();
            write_rect(&mut pixels, &mut scratch, frame).unwrap();
            assert_eq!(pixels, [1, 0x010203, 3, 4, 0x040506, 6]);
            assert_eq!(scratch, [2, 5]);
            restore_rect(&mut pixels, &scratch, frame);
            assert_eq!(pixels, original);
            input[19] = 0;
            let invalid = Transfer::new(3, 2, 12, &input, [1, 0, 1, 2]).unwrap();
            assert_eq!(
                write_rect(&mut pixels, &mut scratch, invalid),
                Err(INVALID_COMMAND)
            );
            assert_eq!(pixels, original);
        }

        #[test]
        fn pointer_on_a_letterboxed_surface_uses_the_displayed_extent() {
            let sample = Sample {
                size: (384, 288),
                open: true,
                focused: true,
                point: Some((25_000, 40_000)),
                buttons: [false; 3],
            };
            let (wide, extent) = sample.on_surface((1280, 720)).unwrap();
            assert_eq!(wide.point, Some((25_000, 4_000)));
            assert_eq!(extent, (384_000, 216_000));
            let (narrow, extent) = sample.on_surface((1, 1)).unwrap();
            assert_eq!(narrow.point, Some((-23_000, 40_000)));
            assert_eq!(extent, (288_000, 288_000));
        }

        #[test]
        fn callback_preserves_modifier_and_scalar_order() {
            let queue = Rc::new(RefCell::new(Input::default()));
            let mut keys = Keys(Rc::clone(&queue));
            keys.set_key_state(Key::LeftShift, true);
            keys.set_key_state(Key::RightShift, true);
            keys.set_key_state(Key::LeftShift, false);
            keys.set_key_state(Key::A, true);
            keys.set_key_state(Key::Tab, true);
            keys.add_char(9);
            keys.set_key_state(Key::Tab, false);
            keys.set_key_state(Key::RightShift, false);
            keys.set_key_state(Key::A, false);
            keys.set_key_state(Key::Z, true);
            keys.set_key_state(Key::Z, false);
            keys.add_char('語' as u32);
            keys.add_char(0xd83d);
            keys.add_char(0xde00);
            keys.set_key_state(Key::RightCtrl, true);
            keys.set_key_state(Key::LeftAlt, true);
            keys.set_key_state(Key::Right, true);
            keys.add_char('x' as u32);
            let mut events = queue.borrow_mut();
            for expected in [
                [3, 1, 65, 1, 0, 0, 0, 0],
                [3, 1, 9, 1, 0, 0, 0, 0],
                [3, 2, 9, 1, 0, 0, 0, 0],
                [3, 2, 65, 0, 0, 0, 0, 0],
                [3, 1, 90, 0, 0, 0, 0, 0],
                [3, 2, 90, 0, 0, 0, 0, 0],
                [4, '語' as i32, 0, 0, 0, 0, 0, 0],
                [4, 0x1f600, 0, 0, 0, 0, 0, 0],
                [3, 1, 1003, 6, 0, 0, 0, 0],
            ] {
                assert_eq!(events.pop(), Ok(Some(expected)));
            }
            assert_eq!(events.pop(), Ok(None));
        }

        #[test]
        fn resize_preserves_pixel_extent_and_close_is_reported_once() {
            let mut input = Input::default();
            let extent = (4000, 3000);
            let initial = Sample {
                size: (4, 3),
                open: true,
                focused: true,
                point: Some((0, 0)),
                buttons: [false; 3],
            };
            let pressed = Sample {
                size: (8, 6),
                point: Some((1250, 2200)),
                buttons: [false, true, false],
                ..initial
            };
            let blurred = Sample {
                focused: false,
                ..pressed
            };
            let closed = Sample {
                open: false,
                ..blurred
            };
            pressed.changes(initial, extent, &mut input);
            pressed.changes(pressed, extent, &mut input);
            blurred.changes(pressed, extent, &mut input);
            closed.changes(blurred, extent, &mut input);
            closed.changes(closed, extent, &mut input);
            for expected in [
                [5, 1, 8, 6, 0, 0, 0, 0],
                [2, 1, 1, 2, 1250, 2200, 4000, 3000],
                [2, 2, 1, 2, 1250, 2200, 4000, 3000],
                [2, 4, 1, 0, 1250, 2200, 4000, 3000],
                [5, 3, 8, 6, 0, 0, 0, 0],
                [5, 4, 8, 6, 0, 0, 0, 0],
            ] {
                assert_eq!(input.pop(), Ok(Some(expected)));
            }
            assert_eq!(input.pop(), Ok(None));

            let minimized = Sample {
                size: (0, 0),
                ..pressed
            }
            .visible(pressed.size);
            assert_eq!(minimized.size, pressed.size);
            minimized.changes(pressed, extent, &mut input);
            assert_eq!(input.pop(), Ok(Some([2, 4, 1, 0, 1250, 2200, 4000, 3000])));
            assert_eq!(input.pop(), Ok(None));

            // WM_CLOSE と同じ処理でフォーカスと寸法が変化する場合。
            let closed = Sample {
                size: (0, 0),
                ..closed
            };
            closed.changes(pressed, extent, &mut input);
            assert_eq!(input.pop(), Ok(Some([5, 4, 0, 0, 0, 0, 0, 0])));
            assert_eq!(input.pop(), Ok(None));
        }
    }
}
