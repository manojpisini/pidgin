#ifndef PIDGIN_H
#define PIDGIN_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/**
 * Return the static NUL-terminated core version string (do not free).
 */
const char *pidgin_version(void);

/**
 * Parse and syntax-validate a NUL-terminated UTF-8 `.pgn` packet.
 * Returns 0 on success, 1 on parse/syntax error, -1 on null pointer.
 * If out_sha256 != NULL on success, receives a heap-allocated canonical SHA-256 hex string
 * that must be freed with pidgin_free_string().
 */
int32_t pidgin_validate_packet(const char *pgn_utf8, char **out_sha256);

/**
 * Return the deterministic canonical `.pgn` text for a valid packet.
 * Returns 0 on success, 1 on parse error, -1 on null pointer.
 * Free out_canonical with pidgin_free_string().
 */
int32_t pidgin_canonical_pgn(const char *pgn_utf8, char **out_canonical);

/**
 * Parse a `.pgn` packet and serialize its AST as JSON.
 * Returns 0 on success, 1 on parse error, -1 on null pointer.
 * Free out_json with pidgin_free_string().
 */
int32_t pidgin_parse_json(const char *pgn_utf8, char **out_json);

/**
 * Run syntax, schema, and safety checks against a host `.pidgin/` directory.
 * Returns 0 if allowed, 1 on parse/validation error, 2 if safety blocked,
 * 4 on host config error, or -1 on null pointer.
 * Free out_json with pidgin_free_string().
 */
int32_t pidgin_check_json(const char *pgn_utf8, const char *host_root_utf8, char **out_json);

/**
 * Run the full pipeline (parse, validate, safety, resolve, expand, route) and return JSON.
 * Returns 0 on success, 1 on validation error, 2 on safety block, 3 on unresolved
 * required input, 4 on host config error, or -1 on null pointer.
 * Free out_json with pidgin_free_string().
 */
int32_t pidgin_expand_json(const char *pgn_utf8, const char *host_root_utf8, char **out_json);

/**
 * Encode a `.pgn` packet into deterministic RFC 8949 CBOR bytes.
 * Returns 0 on success, 1 on parse error, or -1 on null pointer.
 * Free the returned buffer with pidgin_free_bytes().
 */
int32_t pidgin_cbor_encode(const char *pgn_utf8, uint8_t **out_ptr, size_t *out_len);

/**
 * Free a byte buffer allocated by pidgin_cbor_encode().
 */
void pidgin_free_bytes(uint8_t *ptr, size_t len);

/**
 * Free a string returned by Pidgin FFI functions.
 */
void pidgin_free_string(char *ptr);

#ifdef __cplusplus
}
#endif

#endif /* PIDGIN_H */
