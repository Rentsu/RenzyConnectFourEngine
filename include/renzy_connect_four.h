#ifndef RENZY_CONNECT_FOUR_H
#define RENZY_CONNECT_FOUR_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

uint32_t renzy_c4_api_version(void);

/* 21 zero-based moves per word, 3 bits each, least significant first.
 * Returns a legal zero-based column, or -1 for invalid/terminal input.
 */
int32_t renzy_c4_best_move(uint64_t low, uint64_t high,
                          uint32_t count, uint8_t max_depth,
                          uint64_t node_budget);

#ifdef __cplusplus
}
#endif

#endif
