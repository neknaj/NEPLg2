"use strict";

function fannkuch(n) {
    const order = Array.from({ length: n }, (_, i) => i);
    const rotations = new Array(n).fill(0);
    const work = new Array(n);
    let checksum = 0;
    let maximum = 0;
    let sign = 1;
    let level = 0;
    while (level < n) {
        // 元の順列を保ち、先頭の値に 1 を加えた個数だけ反転する。
        let first = order[0];
        let flips = 0;
        if (first !== 0) {
            for (let i = 0; i < n; ++i) {
                work[i] = order[i];
            }
            while (first !== 0) {
                for (let left = 0, right = first; left < right; ++left, --right) {
                    const value = work[left];
                    work[left] = work[right];
                    work[right] = value;
                }
                first = work[0];
                ++flips;
            }
        }
        checksum += sign * flips;
        sign = -sign;
        if (flips > maximum) {
            maximum = flips;
        }

        // 先頭の 2 要素から左回転を始め、一周するたびに対象を 1 要素広げる。
        level = 1;
        while (level < n) {
            const head = order[0];
            for (let i = 0; i < level; ++i) {
                order[i] = order[i + 1];
            }
            order[level] = head;
            if (rotations[level] < level) {
                ++rotations[level];
                break;
            }
            rotations[level] = 0;
            ++level;
        }
    }
    return checksum * 128 + maximum;
}

console.log(fannkuch(7));
