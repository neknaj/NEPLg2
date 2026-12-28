#![cfg_attr(target_family = "wasm", no_std)]

#[inline(never)]
fn fannkuch(n: i32) -> i32 {
    // 各要素から 1 を引き、下位からと上位からの両方の順に 4 ビットずつ並べる。
    let limit = n as u64;
    let mut order = 0_u64;
    let mut mirror = 0_u64;
    for i in 0..limit {
        let offset = 4 * i;
        order |= i << offset;
        mirror |= i << (60 - offset);
    }

    let mut checksum = 0;
    let mut maximum = 0;
    let mut sign = 1;
    let mut rotations = 0_u64;
    let mut level = 0;
    while level < limit {
        let mut forward = order;
        let mut backward = mirror;
        let mut flips = 0;
        let mut first = forward & 15;
        // 先頭の値に 1 を加えた個数だけ、逆順の側から取り出す。
        while first != 0 {
            let offset = 4 * first;
            let width = offset + 4;
            let gap = 60 - offset;
            let tail = forward & (u64::MAX << width);
            let rest = backward & (u64::MAX >> width);
            let next = tail | (backward >> gap);
            backward = rest | (forward << gap);
            forward = next;
            first = forward & 15;
            flips += 1;
        }
        checksum += sign * flips;
        sign = -sign;
        if flips > maximum {
            maximum = flips;
        }

        // 先頭の 2 要素から左回転を始める。一周したら対象を 1 要素広げる。
        level = 1;
        let mut carry = true;
        while carry && level < limit {
            let shift = 4 * level;
            let gap = 60 - shift;
            let head = order & 15;
            let low = order & (u64::MAX >> gap);
            let high = mirror & (u64::MAX << gap);
            let rotated = (low >> 4) | (head << shift);
            let reflected = (high << 4) | (head << gap);
            order = (order ^ low) | rotated;
            mirror = (mirror ^ high) | reflected;
            let count = (rotations >> shift) & 15;
            if count < level {
                rotations += 1_u64 << shift;
                carry = false;
            } else {
                rotations ^= count << shift;
                level += 1;
            }
        }
    }
    checksum * 128 + maximum
}

#[cfg(target_family = "wasm")]
#[no_mangle]
pub extern "C" fn run() -> i32 {
    fannkuch(7)
}

#[cfg(target_family = "wasm")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    println!("{}", fannkuch(std::hint::black_box(7)));
}
