/* hgui_internal.h — símbolos internos (prefixo hg__) expostos só para testes.
 * Não fazem parte da API estável. */
#ifndef HGUI_INTERNAL_H
#define HGUI_INTERNAL_H
#include "hgui.h"

#ifdef __cplusplus
extern "C" {
#endif

/* ---- Atlas (skyline + LRU) ------------------------------------------ */
typedef struct hg_atlas hg_atlas;
typedef void (*hg_atlas_evict_fn)(void* user, uint64_t key);

hg_atlas* hg__atlas_create(uint32_t width, uint32_t height);
void      hg__atlas_destroy(hg_atlas* atlas);
void      hg__atlas_on_evict(hg_atlas* atlas, hg_atlas_evict_fn fn, void* user);
/* out_uv em pixels. out_inserted=1 quando o espaço é novo (precisa upload). */
hg_result hg__atlas_get_or_insert(hg_atlas* atlas, uint64_t key, uint32_t w, uint32_t h,
                                  uint64_t frame, hg_rect* out_uv, int* out_inserted);
int       hg__atlas_contains(const hg_atlas* atlas, uint64_t key);
uint32_t  hg__atlas_entry_count(const hg_atlas* atlas);
/* Dado livre por entrada (ex.: offset do glyph). 0 se a chave não existe. */
int       hg__atlas_get_user(const hg_atlas* atlas, uint64_t key, uint64_t* out);
void      hg__atlas_set_user(hg_atlas* atlas, uint64_t key, uint64_t user);
/* Esquece todas as entradas (ex.: textura de GPU recriada na troca de backend). */
void      hg__atlas_clear(hg_atlas* atlas);

/* ---- Texto (testes e medição; só Windows) ------------------------------ */
/* on = 0: todo texto é moldado de novo a cada frame (comparar com o cache). */
void      hg__text_shape_cache(hg_context* ctx, int on);

/* ---- Backends externos ------------------------------------------------ */
/* Registra um backend implementado fora do core (ex.: WGPU em Rust). Ponteiro
 * para `hg_backend_vtbl` (backend.h). Chamar antes do primeiro
 * hg_enumerate_backends/hg_context_create; depois disso devolve HG_ERR_INVALID. */
hg_result hg__backend_register(const void* vtbl);

/* Checagens baratas para o `detect` dos backends (não carregam driver de GPU). */
/* 1 se a DLL de sistema `name` existe (carrega e solta, sem DllMain de driver). */
int hg__detect_dll(const wchar_t* name);
/* 1 se há adaptador de hardware; escreve o nome em info->adapter (info pode ser NULL). */
int hg__detect_adapter(hg_backend_info* info);

/* ---- Área de transferência (CF_HTML, puro) ------------------------------ */
/* Monta o CF_HTML do Windows em volta de `fragment` (UTF-8): cabeçalho "Version:0.9" com
 * StartHTML/EndHTML/StartFragment/EndFragment em bytes desde o início. Devolve o tamanho
 * total (sem terminador); escreve em `out` só se `cap` cabe o total + 1 (com '\0'). */
size_t hg__cf_html_build(const char* fragment, size_t len, char* out, size_t cap);
/* Acha o fragmento num CF_HTML (StartFragment/EndFragment). 1 = achou, em [*start, *end). */
int    hg__cf_html_fragment(const char* cf, size_t len, size_t* start, size_t* end);

/* ---- Shell (puro) ---------------------------------------------------------- */
/* 1 se `url` começa com um esquema de URL (RFC 3986: letra, depois letras/dígitos/+-. e ':')
 * de 2 letras ou mais (exclui "C:\\...") e diferente de "file:". */
int hg__url_has_scheme(const char* url);

/* ---- Janela (testes) -------------------------------------------------- */
void hg__window_inject_resize(hg_window* win, uint32_t width, uint32_t height);
void hg__window_request_close(hg_window* win);
/* Enfileira HG_EVENT_APPEARANCE com estes valores (como se o sistema tivesse mudado). */
void hg__window_inject_appearance(hg_window* win, int dark, int reduce_motion);
/* Enfileira FILE_HOVER/FILE_DROP (com `count` caminhos UTF-8 terminados em zero) ou
 * FILE_LEAVE, como se o SO tivesse arrastado arquivos. x/y em pixels lógicos. */
hg_result hg__window_inject_file(hg_window* win, hg_event_kind kind, float x, float y,
                                 const char* const* paths_utf8, uint32_t count);
/* Troca a HWND por uma idêntica (como na troca para OpenGL). */
hg_result hg__window_recreate_hwnd(hg_window* win);
/* `fn` roda dentro de hg_frame_draw, entre o submit e o end (para ler os pixels). */
void hg__window_on_submit(hg_window* win, void (*fn)(void* user, hg_window* win), void* user);
/* Esquece o quadro mostrado: o próximo hg_frame_draw desenha tudo. */
void hg__window_invalidate(hg_window* win);
/* Backbuffer inteiro, BGRA8, linhas contíguas de `width` pixels (só D3D11; entre submit e end). */
hg_result hg__window_read_all(hg_window* win, uint32_t* out_bgra, size_t pixels);
/* Lê um pixel (BGRA8) do backbuffer atual; chamar entre submit e end. */
hg_result hg__window_read_pixel(hg_window* win, uint32_t x, uint32_t y, uint32_t* out_bgra);

#ifdef __cplusplus
}
#endif
#endif
