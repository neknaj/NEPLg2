#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

extern int32_t nepl_transform(int32_t x);

/* 機械語の i32 演算と同様に、下位 32 ビットだけを比較する。 */
static int check(int32_t x) {
    uint32_t expected = (uint32_t)x * UINT32_C(3) + UINT32_C(1);
    int32_t actual = nepl_transform(x);
    if ((uint32_t)actual == expected) return 0;
    fprintf(stderr, "nepl_transform(%" PRId32 ") = %" PRId32 "\n", x, actual);
    return 1;
}

int main(void) {
    if (check(INT32_MIN) || check(INT32_MAX)) return 1;
    for (int32_t x = -32768; x < 32768; x++) {
        if (check(x)) return 1;
    }
    printf("nepl_transform(7) = %" PRId32 "\n", nepl_transform(7));
    return 0;
}
