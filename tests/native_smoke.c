#include "renzy_connect_four.h"
#include <assert.h>

int main(void) {
    uint64_t position = (1ULL << 3) | (1ULL << 9) | (2ULL << 15);
    assert(renzy_c4_api_version() == 0x00010000);
    assert(renzy_c4_best_move(position, 0, 6, 6, 100) == 0);
    assert(renzy_c4_best_move(7, 0, 1, 6, 100) == -1);
    return 0;
}
