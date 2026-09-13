#ifndef AMBIENT_CT2HOST_H
#define AMBIENT_CT2HOST_H

#if defined(_WIN32)
#if defined(CT2HOST_BUILDING)
#define CT2H_API __declspec(dllexport)
#else
#define CT2H_API __declspec(dllimport)
#endif
#else
#define CT2H_API __attribute__((visibility("default")))
#endif

#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef void* ct2h_t;

CT2H_API ct2h_t ct2h_open(const char* model_dir);
CT2H_API void ct2h_close(ct2h_t host);

/* Returns a malloc'd JSON string the caller frees with
 * ct2h_free_string. Never returns NULL except on OOM. */
CT2H_API const char* ct2h_translate(ct2h_t host, const char* request_json);

CT2H_API char* ct2h_string_dup(const char* s);
CT2H_API void ct2h_free_string(char* s);

#ifdef __cplusplus
}
#endif

#endif /* AMBIENT_CT2HOST_H */
