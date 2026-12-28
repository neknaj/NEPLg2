#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct Node {
    struct Node *left;
    struct Node *right;
} Node;

static Node *build(int depth) {
    Node *root = malloc(sizeof *root);
    if (!root) {
        abort();
    }
    root->left = depth > 0 ? build(depth - 1) : NULL;
    root->right = depth > 0 ? build(depth - 1) : NULL;
    return root;
}

static uint32_t walk(Node *root) {
    uint32_t right = root->right ? walk(root->right) : 0;
    uint32_t left = root->left ? walk(root->left) : 0;
    free(root);
    return right + left + 1;
}

#if defined(_MSC_VER)
__declspec(noinline)
#else
__attribute__((noinline))
#endif
static int32_t benchmark(int n) {
    const int maximum = n < 6 ? 6 : n;
    uint32_t result = 0;
    result = 31u * result + walk(build(maximum + 1));
    Node *long_lived = build(maximum);
    for (int depth = 4; depth <= maximum; depth += 2) {
        uint32_t remaining = UINT32_C(1) << (maximum - depth + 4);
        uint32_t check = 0;
        while (remaining > 0) {
            check += walk(build(depth));
            --remaining;
        }
        result = 31u * result + check;
    }
    result = 31u * result + walk(long_lived);
    /* 下位 32 ビットを保ちながら符号付き整数の範囲に戻す。 */
    return result <= INT32_MAX ? (int32_t)result : -1 - (int32_t)(UINT32_MAX - result);
}

#if defined(NEPL_BENCH_EXPORT)
int32_t run(void) {
    return benchmark(10);
}
#else
int main(void) {
    volatile const int n = 10;
    printf("%" PRId32 "\n", benchmark(n));
    return 0;
}
#endif
