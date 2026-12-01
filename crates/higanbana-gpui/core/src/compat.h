/* compat.h — o pouco de CRT do MSVC que o core usa, para compilar também fora do Windows. */
#ifndef HG_COMPAT_H
#define HG_COMPAT_H
#include <stddef.h>
#include <string.h>

#ifdef _WIN32
#define HG_THREAD_LOCAL __declspec(thread)
#else
#define HG_THREAD_LOCAL _Thread_local
#ifndef _TRUNCATE
#define _TRUNCATE ((size_t)-1)
#endif
/* Só o uso do core: strncpy_s(dst, sizeof dst, src, _TRUNCATE) copia truncando e termina em 0. */
static inline int hg__strncpy_s(char* dst, size_t size, const char* src, size_t count) {
    if (!dst || size == 0) return 1;
    size_t n = src ? strlen(src) : 0;
    if (count != _TRUNCATE && count < n) n = count;
    if (n >= size) n = size - 1;
    if (n) memcpy(dst, src, n);
    dst[n] = 0;
    return 0;
}
#define strncpy_s(dst, size, src, count) hg__strncpy_s((dst), (size), (src), (count))
#endif
#endif
