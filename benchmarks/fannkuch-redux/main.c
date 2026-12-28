#include <stdbool.h>
#include <stdint.h>
#if !defined(__wasm__)
#include <stdio.h>
#endif

#if defined(_MSC_VER)
__declspec(noinline)
#else
__attribute__((noinline))
#endif
static int fannkuch(int n) {
    // 各要素から 1 を引き、下位からと上位からの両方の順に 4 ビットずつ並べる。
    const uint64_t limit = (uint64_t)n;
    uint64_t order = 0;
    uint64_t mirror = 0;
    for (uint64_t i = 0; i < limit; ++i) {
        const uint64_t offset = 4 * i;
        order |= i << offset;
        mirror |= i << (60 - offset);
    }

    int checksum = 0;
    int maximum = 0;
    int sign = 1;
    uint64_t rotations = 0;
    uint64_t level = 0;
    while (level < limit) {
        uint64_t forward = order;
        uint64_t backward = mirror;
        int flips = 0;
        uint64_t first = forward & 15;
        // 先頭の値に 1 を加えた個数だけ、逆順の側から取り出す。
        while (first != 0) {
            const uint64_t offset = 4 * first;
            const uint64_t width = offset + 4;
            const uint64_t gap = 60 - offset;
            const uint64_t tail = forward & (UINT64_MAX << width);
            const uint64_t rest = backward & (UINT64_MAX >> width);
            const uint64_t next = tail | (backward >> gap);
            backward = rest | (forward << gap);
            forward = next;
            first = forward & 15;
            ++flips;
        }
        checksum += sign * flips;
        sign = -sign;
        if (flips > maximum) {
            maximum = flips;
        }

        // 先頭の 2 要素から左回転を始める。一周したら対象を 1 要素広げる。
        level = 1;
        bool carry = true;
        while (carry && level < limit) {
            const uint64_t shift = 4 * level;
            const uint64_t gap = 60 - shift;
            const uint64_t head = order & 15;
            const uint64_t low = order & (UINT64_MAX >> gap);
            const uint64_t high = mirror & (UINT64_MAX << gap);
            const uint64_t rotated = (low >> 4) | (head << shift);
            const uint64_t reflected = (high << 4) | (head << gap);
            order = (order ^ low) | rotated;
            mirror = (mirror ^ high) | reflected;
            const uint64_t count = (rotations >> shift) & 15;
            if (count < level) {
                rotations += UINT64_C(1) << shift;
                carry = false;
            } else {
                rotations ^= count << shift;
                ++level;
            }
        }
    }
    return checksum * 128 + maximum;
}

#if defined(__wasm__) || defined(NEPL_BENCH_EXPORT)
int run(void) {
    return fannkuch(7);
}
#else
int main(void) {
    volatile int n = 7;
    printf("%d\n", fannkuch(n));
    return 0;
}
#endif
