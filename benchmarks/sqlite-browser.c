// SQLite の :memory: による受注データの作成、更新、索引作成と集計。
#include <sqlite3.h>
#include <stdint.h>
#include <string.h>

// 両対象に同じ VFS を登録する。固定した SQL だけを扱い、ファイルの操作を拒否する。
static int deny_open(sqlite3_vfs *v, const char *path, sqlite3_file *file, int flags, int *out) {
    file->pMethods = 0;
    return SQLITE_CANTOPEN;
}
static int deny_delete(sqlite3_vfs *v, const char *path, int sync) {
    return SQLITE_IOERR_DELETE;
}
static int no_files(sqlite3_vfs *v, const char *path, int flags, int *out) {
    *out = 0;
    return SQLITE_OK;
}
static int deny_path(sqlite3_vfs *v, const char *path, int size, char *out) {
    return SQLITE_CANTOPEN;
}
static int no_entropy(sqlite3_vfs *v, int size, char *out) {
    memset(out, 0, size);
    return 0;
}
static int no_sleep(sqlite3_vfs *v, int us) {
    return 0;
}
static int no_clock(sqlite3_vfs *v, double *out) {
    *out = 0.0;
    return SQLITE_ERROR;
}
int sqlite3_os_init(void) {
    static sqlite3_vfs vfs = {
        .iVersion = 1, .szOsFile = sizeof(sqlite3_file), .mxPathname = 512,
        .zName = "memory-only", .xOpen = deny_open, .xDelete = deny_delete,
        .xAccess = no_files, .xFullPathname = deny_path, .xRandomness = no_entropy,
        .xSleep = no_sleep, .xCurrentTime = no_clock,
    };
    return sqlite3_vfs_register(&vfs, 1);
}
int sqlite3_os_end(void) {
    return SQLITE_OK;
}

enum { REGIONS = 64, COLUMNS = 4 };
static int32_t results[REGIONS * COLUMNS];

// 接続を閉じた後も集計結果を読み出せるようにする。
const int32_t *output(void) {
    return results;
}

static int populate(sqlite3 *db, int n) {
    int rc = sqlite3_exec(db,
        "BEGIN;"
        "CREATE TABLE customers(id INTEGER PRIMARY KEY, region INTEGER NOT NULL);"
        "CREATE TABLE orders(id INTEGER PRIMARY KEY, customer INTEGER NOT NULL, gross INTEGER NOT NULL);"
        "WITH RECURSIVE seq(i) AS (VALUES(0) UNION ALL SELECT i+1 FROM seq WHERE i<1023)"
        " INSERT INTO customers SELECT i, (i*37+11)%64 FROM seq;", 0, 0, 0);
    if (rc != SQLITE_OK) return rc;

    sqlite3_stmt *stmt = 0;
    rc = sqlite3_prepare_v2(db,
        "WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq WHERE i<?1)"
        " INSERT INTO orders SELECT i, (i*73+19)%1024, (i*7919+104729)%100000+1 FROM seq;",
        -1, &stmt, 0);
    if (rc != SQLITE_OK) return rc;
    rc = sqlite3_bind_int(stmt, 1, n);
    if (rc == SQLITE_OK) rc = sqlite3_step(stmt);
    int end = sqlite3_finalize(stmt);
    if (rc != SQLITE_DONE) return rc;
    if (end != SQLITE_OK) return end;
    return sqlite3_exec(db,
        "UPDATE orders SET gross=gross+75 WHERE id%17=0;"
        "CREATE INDEX sales_by_customer ON orders(customer, gross);"
        "COMMIT;", 0, 0, 0);
}

static int aggregate(sqlite3 *db) {
    sqlite3_stmt *stmt = 0;
    int rc = sqlite3_prepare_v2(db,
        "SELECT c.region, count(*), sum(o.gross), max(o.gross)"
        " FROM customers AS c JOIN orders AS o INDEXED BY sales_by_customer ON o.customer=c.id"
        " WHERE o.gross>=20000 GROUP BY c.region ORDER BY sum(o.gross) DESC, c.region;",
        -1, &stmt, 0);
    if (rc != SQLITE_OK) return -rc;
    int rows = 0;
    while ((rc = sqlite3_step(stmt)) == SQLITE_ROW) {
        if (rows >= REGIONS || sqlite3_column_count(stmt) != COLUMNS) {
            rc = SQLITE_MISMATCH;
            break;
        }
        for (int col = 0; col < COLUMNS; ++col) {
            int type = sqlite3_column_type(stmt, col);
            sqlite3_int64 x = sqlite3_column_int64(stmt, col);
            if (type != SQLITE_INTEGER || x < 0 || x > INT32_MAX) {
                rc = SQLITE_MISMATCH;
                break;
            }
            results[rows * COLUMNS + col] = (int32_t)x;
        }
        if (rc != SQLITE_ROW) break;
        ++rows;
    }
    int end = sqlite3_finalize(stmt);
    if (rc != SQLITE_DONE) return -rc;
    return end == SQLITE_OK ? rows : -end;
}

// 1 回につき 1 個の接続を作成して閉じる。負の返り値は SQLite のエラーを表す。
int run(int kernel, int n, int count) {
    if (kernel != 0 || n < 1 || n > 1000000 || count != 1) return -SQLITE_MISUSE;
    sqlite3 *db = 0;
    int rc = sqlite3_open(":memory:", &db);
    if (rc == SQLITE_OK) rc = populate(db, n);
    int rows = rc == SQLITE_OK ? aggregate(db) : -rc;
    rc = sqlite3_close(db);
    return rc == SQLITE_OK ? rows : -rc;
}

#if defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>

int main(void) {
    LARGE_INTEGER frequency, start, finish;
    if (!QueryPerformanceFrequency(&frequency)) return 1;
    puts("ready");
    fflush(stdout);
    int kernel, n, count;
    while (scanf("%d%d%d", &kernel, &n, &count) == 3) {
        if (!QueryPerformanceCounter(&start)) return 1;
        int rows = run(kernel, n, count);
        if (!QueryPerformanceCounter(&finish)) return 1;
        double ns = (double)(finish.QuadPart - start.QuadPart) * 1e9 / (double)frequency.QuadPart;
        printf("%d %.0f", rows, ns);
        for (int i = 0; i < rows * COLUMNS; ++i) printf(" %d", output()[i]);
        putchar('\n');
        fflush(stdout);
    }
    return ferror(stdin) || ferror(stdout);
}
#endif
