#![cfg_attr(target_family = "wasm", no_std)]

use core::hint::black_box;

// 既存の二つの main.rs から取り出した計算関数を両対象で共有する。
include!("kernels.rs");

// 入力は実行時に渡す。短い計算は Rust 側で反復し、全ての戻り値を合計する。
#[inline(never)]
#[no_mangle]
pub extern "C" fn run(kernel: u32, n: i32, count: u32) -> i32 {
    let mut sum = 0_i32;
    for _ in 0..count {
        let input = black_box(n);
        let result = match kernel {
            0 => fib(input),
            1 => fannkuch(input),
            _ => unreachable!(),
        };
        sum = sum.wrapping_add(black_box(result));
    }
    black_box(sum)
}

#[cfg(target_family = "wasm")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

#[cfg(not(target_family = "wasm"))]
fn main() -> std::io::Result<()> {
    use std::io::{stdin, stdout, BufRead, Write};
    use std::time::Instant;

    let mut output = stdout().lock();
    writeln!(output, "ready")?;
    output.flush()?;
    for line in stdin().lock().lines() {
        let line = line?;
        let mut fields = line.split_ascii_whitespace();
        let kernel = fields.next().unwrap().parse().unwrap();
        let n = fields.next().unwrap().parse().unwrap();
        let count = fields.next().unwrap().parse().unwrap();
        let start = Instant::now();
        let sum = run(kernel, n, count);
        let elapsed_ns = start.elapsed().as_nanos();
        writeln!(output, "{sum} {elapsed_ns}")?;
        output.flush()?;
    }
    Ok(())
}
