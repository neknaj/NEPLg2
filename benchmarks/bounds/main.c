#include <stdint.h>
#include <stdlib.h>

// 検査を通過した場合に限り、要素のアドレスを計算する。
static int32_t element(const int32_t *values, int32_t length, int32_t index) {
    if (index < 0 || index >= length) return -1;
    return values[index];
}

static int32_t sum(const int32_t *values, int32_t length) {
    int32_t total = 0;
    for (int32_t i = 0; i < length; ++i) {
        total += element(values, length, i);
    }
    return total;
}

int32_t run(int32_t mode, int32_t length, int32_t index) {
    if (mode < 0 || mode > 1 || length < 0 || length > 4096) return -2;
    int32_t *values = malloc(((size_t)length + 1) * sizeof *values);
    if (!values) return -3;
    for (int32_t i = 0; i < length; ++i) values[i] = i * 17 + 3;
    int32_t result = mode == 0 ? sum(values, length) : element(values, length, index);
    free(values);
    return result;
}
