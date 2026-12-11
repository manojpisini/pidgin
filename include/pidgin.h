#ifndef PIDGIN_H
#define PIDGIN_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/**
 * Parse and syntax-validate a NUL-terminated UTF-8 `.pgn` packet.
 * Returns 0 on success, 1 on parse/syntax error, -1 on null pointer.
 * If out_sha256 != NULL on success, receives a heap-allocated canonical SHA-256 hex string
 * that must be freed with pidgin_free_string().
 */
int32_t pidgin_validate_packet(const char *pgn_utf8, char **out_sha256);

/**
 * Free a string returned by Pidgin FFI functions.
 */
void pidgin_free_string(char *ptr);

#ifdef __cplusplus
}
#endif

#endif /* PIDGIN_H */
