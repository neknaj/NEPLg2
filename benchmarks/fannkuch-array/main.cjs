"use strict";

// 順列、回転数、反転用の領域を一つの配列に格納する。
function fannkuch(n) {
    if (!Number.isInteger(n) || n < 1 || n > 10) return -1;
    let cells;
    try {
        cells = new Int32Array(3 * n);
    } catch (error) {
        if (error instanceof RangeError) return -1;
        throw error;
    }
    const rotations = n;
    const work = 2 * n;
    let index = 0;
    while (index < n) {
        cells[index] = index;
        ++index;
    }

    let checksum = 0;
    let maximum = 0;
    let sign = 1;
    let level = 0;
    while (level < n) {
        // 先頭が 0 のときはコピーを省く。元の順列を残し、作業領域だけを反転する。
        let first = cells[0];
        let flips = 0;
        if (first !== 0) {
            let copy = 0;
            while (copy < n) {
                cells[work + copy] = cells[copy];
                ++copy;
            }
            while (first !== 0) {
                let left = 0;
                let right = first;
                while (left < right) {
                    const value = cells[work + left];
                    cells[work + left] = cells[work + right];
                    cells[work + right] = value;
                    ++left;
                    --right;
                }
                first = cells[work];
                ++flips;
            }
        }
        checksum += sign * flips;
        sign = -sign;
        if (flips > maximum) maximum = flips;

        // 添字 0 から level までを左に 1 要素回転する。一周したら区間を広げる。
        level = 1;
        let carry = true;
        while (carry && level < n) {
            const head = cells[0];
            let i = 0;
            while (i < level) {
                cells[i] = cells[i + 1];
                ++i;
            }
            cells[level] = head;
            const count = cells[rotations + level];
            if (count < level) {
                cells[rotations + level] = count + 1;
                carry = false;
            } else {
                cells[rotations + level] = 0;
                ++level;
            }
        }
    }
    return checksum * 128 + maximum;
}

module.exports = { fannkuch };
