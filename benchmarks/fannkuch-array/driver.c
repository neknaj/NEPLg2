// 計算関数は別の翻訳単位に置く。初回、予備実行、反復のいずれも 1 回だけ呼び出す。
#include <stdint.h>

extern int32_t fannkuch(int32_t n);

int32_t run(int32_t kernel, int32_t n, int32_t count) {
    if (kernel != 0 || count != 1) return -1;
    return fannkuch(n);
}

#if defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>

// 起動と行単位の入出力は計時区間に含めない。Windows の経過時間は ns に換算して返す。
int main(void) {
    LARGE_INTEGER frequency, start, end;
    if (!QueryPerformanceFrequency(&frequency)) return 1;
    puts("ready");
    fflush(stdout);
    int kernel, n, count;
    while (scanf_s("%d%d%d", &kernel, &n, &count) == 3) {
        if (!QueryPerformanceCounter(&start)) return 2;
        int32_t value = run(kernel, n, count);
        if (!QueryPerformanceCounter(&end)) return 3;
        double ns = (double)(end.QuadPart - start.QuadPart) * 1e9 / (double)frequency.QuadPart;
        printf("%d %.0f\n", (int)value, ns);
        fflush(stdout);
    }
    return ferror(stdin) || ferror(stdout);
}
#endif
