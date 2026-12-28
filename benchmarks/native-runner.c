// 計算本体は別の翻訳単位に置く。入出力と起動を除き、同じ関数を指定回数実行する。
#include <stdint.h>
#include <stdio.h>
#include <windows.h>

#ifdef NEPL_ENTRY
extern int nepl_test_main(void);
#define compute nepl_test_main
#else
extern int run(void);
#define compute run
#endif

int main(void) {
    LARGE_INTEGER frequency;
    if (!QueryPerformanceFrequency(&frequency)) return 2;
    puts("ready");
    fflush(stdout);
    unsigned count;
    while (scanf_s("%u", &count) == 1 && count > 0) {
        uint32_t total = 0;
        LARGE_INTEGER start, end;
        if (!QueryPerformanceCounter(&start)) return 3;
        for (unsigned i = 0; i < count; ++i) total += (uint32_t)compute();
        if (!QueryPerformanceCounter(&end)) return 4;
        double ms = (double)(end.QuadPart - start.QuadPart) * 1000.0 / (double)frequency.QuadPart;
        printf("%u %.9f\n", total, ms);
        fflush(stdout);
    }
    return 0;
}
