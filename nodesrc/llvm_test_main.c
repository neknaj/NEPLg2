// 関数の戻り値をプロセス終了時の変換前に保存する。
// 実行ファイルはテストごとに異なるディレクトリに置かれる。
// 標準入出力、引数、作業ディレクトリは検査対象のプログラムが使用する。
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <wchar.h>
#endif

extern int32_t nepl_test_main(void);

#ifdef _WIN32
int wmain(int argc, wchar_t **argv) {
    const wchar_t suffix[] = L".ret";
    const size_t size = wcslen(argv[0]) * sizeof(wchar_t);
    wchar_t *path = malloc(size + sizeof(suffix));
#else
int main(int argc, char **argv) {
    const char suffix[] = ".ret";
    const size_t size = strlen(argv[0]);
    char *path = malloc(size + sizeof(suffix));
#endif
    (void)argc;
    if (!path) return EXIT_FAILURE;
    memcpy(path, argv[0], size);
    memcpy((unsigned char *)path + size, suffix, sizeof(suffix));
    const int32_t result = nepl_test_main();
    const uint32_t value = (uint32_t)result;
    const unsigned char bytes[4] = {
        (unsigned char)value, (unsigned char)(value >> 8),
        (unsigned char)(value >> 16), (unsigned char)(value >> 24)
    };
#ifdef _WIN32
    FILE *file = NULL;
    _wfopen_s(&file, path, L"wb");
#else
    FILE *file = fopen(path, "wb");
#endif
    free(path);
    if (!file) return EXIT_FAILURE;
    const size_t written = fwrite(bytes, 1, sizeof(bytes), file);
    if (fclose(file) != 0 || written != sizeof(bytes)) return EXIT_FAILURE;
    return result;
}
