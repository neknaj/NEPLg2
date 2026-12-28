// 順列、回転数、反転用の配列を一つの領域に確保する。範囲外の入力と確保失敗は -1 とする。
#[unsafe(no_mangle)]
pub extern "C" fn fannkuch(n: i32) -> i32 {
    if !(1..=10).contains(&n) {
        return -1;
    }
    let n = n as usize;
    let mut cells = Vec::<i32>::new();
    if cells.try_reserve_exact(3 * n).is_err() {
        return -1;
    }
    cells.resize(3 * n, 0);
    let rotations = n;
    let work = 2 * n;
    for i in 0..n {
        replace(&mut cells, i, i as i32);
    }

    let mut checksum = 0;
    let mut maximum = 0;
    let mut sign = 1;
    let mut level = 0;
    while level < n {
        // 先頭が 0 のときはコピーを省く。元の順列を残し、作業配列だけを反転する。
        let mut first = cells[0] as usize;
        let mut flips = 0;
        if first != 0 {
            for i in 0..n {
                let value = cells[i];
                replace(&mut cells, work + i, value);
            }
            while first != 0 {
                let mut left = 0;
                let mut right = first;
                while left < right {
                    let value = cells[work + left];
                    let next = cells[work + right];
                    replace(&mut cells, work + left, next);
                    replace(&mut cells, work + right, value);
                    left += 1;
                    right -= 1;
                }
                first = cells[work] as usize;
                flips += 1;
            }
        }
        checksum += sign * flips;
        sign = -sign;
        if flips > maximum {
            maximum = flips;
        }

        // 添字 0 から level までを左に 1 要素回転する。一周したら区間を広げる。
        level = 1;
        let mut carry = true;
        while carry && level < n {
            let head = cells[0];
            for i in 0..level {
                let next = cells[i + 1];
                replace(&mut cells, i, next);
            }
            replace(&mut cells, level, head);
            let count = cells[rotations + level];
            if count < level as i32 {
                replace(&mut cells, rotations + level, count + 1);
                carry = false;
            } else {
                replace(&mut cells, rotations + level, 0);
                level += 1;
            }
        }
    }
    checksum * 128 + maximum
}

// 読み出しには長さ 3*n の配列の添字を使う。範囲外の書き込みでは内容を変更しない。
fn replace(cells: &mut [i32], index: usize, value: i32) {
    if let Some(slot) = cells.get_mut(index) {
        *slot = value;
    }
}
