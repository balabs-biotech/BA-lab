#ifndef CULTUREOPS_PRODUCT_BRIDGE_H
#define CULTUREOPS_PRODUCT_BRIDGE_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Stable product codes: 1 = Mycology, 2 = Laboratory, 3 = GreenTech. */

/*
 * Returns a newly allocated UTF-8 JSON string containing the canonical product
 * identity and enabled capabilities. Returns NULL for an unknown product code.
 * The caller must release a non-NULL result with cultureops_string_free().
 */
char *cultureops_product_profile_json(uint32_t product_code);

/* Returns 1 only when the product is authorized for the capability code; otherwise 0. */
uint8_t cultureops_product_can_access(uint32_t product_code, uint32_t capability_code);

/* Opens or initializes a private SQLite database; returns 1 on success, 0 on error. */
uint8_t cultureops_sqlite_open(const char *path);

/*
 * Releases a string returned by cultureops_product_profile_json().
 * Pass NULL safely; do not pass arbitrary pointers or release a pointer twice.
 */
void cultureops_string_free(char *value);

#ifdef __cplusplus
}
#endif

#endif /* CULTUREOPS_PRODUCT_BRIDGE_H */
