#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

// 論理長は 3 区画の合計である。負の添字も符号なし比較で範囲外と判定する。
// NEPL の get と unwrap に合わせ、範囲外の読み出しは停止する。
static inline int32_t item(const int32_t *cells, int32_t length, int32_t index) {
    if ((uint32_t)index >= (uint32_t)length) {
#if defined(__clang__) || defined(__GNUC__)
        __builtin_trap();
#else
        abort();
#endif
    }
    return cells[index];
}

// 借用した Vec に対する replace と同様に、範囲外の書き込みでは内容を変更しない。
static inline void replace(int32_t *cells, int32_t length, int32_t index, int32_t value) {
    if ((uint32_t)index < (uint32_t)length) cells[index] = value;
}

// 順列、回転数、反転用の配列を一つの領域に確保する。範囲外の入力と確保失敗は -1 とする。
int32_t fannkuch(int32_t n) {
    if (n < 1 || n > 10) return -1;
    const int32_t cell_count = 3 * n;
    int32_t *cells = malloc((size_t)cell_count * sizeof *cells);
    if (!cells) return -1;
    // 3 区画を 0 で初期化してから、最初の区画に恒等順列を書き込む。
    for (int32_t i = 0; i < cell_count; ++i) cells[i] = 0;
    const int32_t rotations = n;
    const int32_t work = 2 * n;
    for (int32_t i = 0; i < n; ++i) {
        replace(cells, cell_count, i, i);
    }

    int32_t checksum = 0;
    int32_t maximum = 0;
    int32_t sign = 1;
    int32_t level = 0;
    while (level < n) {
        // 先頭が 0 のときはコピーを省く。元の順列を残し、作業配列だけを反転する。
        int32_t first = item(cells, cell_count, 0);
        int32_t flips = 0;
        if (first != 0) {
            for (int32_t i = 0; i < n; ++i) {
                const int32_t value = item(cells, cell_count, i);
                replace(cells, cell_count, work + i, value);
            }
            while (first != 0) {
                for (int32_t left = 0, right = first; left < right; ++left, --right) {
                    const int32_t value = item(cells, cell_count, work + left);
                    const int32_t next = item(cells, cell_count, work + right);
                    replace(cells, cell_count, work + left, next);
                    replace(cells, cell_count, work + right, value);
                }
                first = item(cells, cell_count, work);
                ++flips;
            }
        }
        checksum += sign * flips;
        sign = -sign;
        if (flips > maximum) maximum = flips;

        // 添字 0 から level までを左に 1 要素回転する。一周したら区間を広げる。
        level = 1;
        bool carry = true;
        while (carry && level < n) {
            const int32_t head = item(cells, cell_count, 0);
            for (int32_t i = 0; i < level; ++i) {
                const int32_t next = item(cells, cell_count, i + 1);
                replace(cells, cell_count, i, next);
            }
            replace(cells, cell_count, level, head);
            const int32_t count = item(cells, cell_count, rotations + level);
            if (count < level) {
                replace(cells, cell_count, rotations + level, count + 1);
                carry = false;
            } else {
                replace(cells, cell_count, rotations + level, 0);
                ++level;
            }
        }
    }
    free(cells);
    return checksum * 128 + maximum;
}
