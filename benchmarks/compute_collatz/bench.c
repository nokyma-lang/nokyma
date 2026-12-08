#include <stdio.h>
#include <stdint.h>

static int64_t collatz_steps(int64_t n) {
    int64_t steps = 0;
    while (n > 1) {
        if ((n & 1) == 0) n >>= 1;
        else n = n * 3 + 1;
        steps++;
    }
    return steps;
}

int main(void) {
    int64_t total = 0;
    for (int64_t i = 1; i <= 200000; i++) total += collatz_steps(i);
    printf("%lld\n", (long long)total);
    return 0;
}
