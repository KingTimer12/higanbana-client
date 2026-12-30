/* window.h — estado interno de uma janela, compartilhado com os backends. */
#ifndef HG_WINDOW_H
#define HG_WINDOW_H
#include "event_queue.h"
#include "context.h"

/* Aplica novo tamanho: atualiza estado, avisa backend e enfileira evento. */
void hg__window_apply_size(hg_window* win, uint32_t width, uint32_t height);
/* 1 se a janela está minimizada (frame vira no-op). */
int  hg__window_minimized(const hg_window* win);
/* Guarda tema/movimento atuais do sistema (na criação), sem evento. */
void hg__window_appearance_init(hg_window* win);
/* Relê tema/movimento do sistema e enfileira HG_EVENT_APPEARANCE se algo mudou. */
void hg__window_appearance_changed(hg_window* win);

/* Caminhos do último arrasto de arquivos do SO (drop.c): `data` guarda os caminhos UTF-8,
 * cada um seguido de '\0'; `offs[i]` é o início do i-ésimo (offs[count] = fim). */
typedef struct hg_drop_paths {
    char*     data;
    size_t    len, cap;
    size_t*   offs;
    uint32_t  count, offs_cap;
} hg_drop_paths;

/* Solta o que hg_frame_draw guarda (no destroy). */
void      hg__window_frame_free(hg_window* win);
/* Esvazia a lista (começo de um arrasto novo). */
void      hg__drop_clear(hg_window* win);
/* Acrescenta um caminho UTF-8 (`len` bytes). */
hg_result hg__drop_add(hg_window* win, const char* utf8, size_t len);
/* Enfileira FILE_HOVER/FILE_DROP/FILE_LEAVE com a contagem atual (x/y lógicos). */
void      hg__drop_push(hg_window* win, hg_event_kind kind, float x, float y);
void      hg__drop_free(hg_window* win);

#ifdef _WIN32
#include <windows.h>
#include <shellapi.h> /* HDROP */

struct hg_window {
    hg_context*    ctx;
    HWND           hwnd;
    hg_event_queue events;
    uint32_t       width, height; /* pixels físicos da área cliente */
    float          dpi_scale;
    int            skip_frame;    /* frame atual vira no-op (minimizada) */
    struct hg_frame_diff* diff;   /* quadro mostrado, para hg_frame_draw (frame.c) */
    void         (*on_submit)(void* user, hg_window* win); /* testes */
    void*          on_submit_user;
    int            occluded;      /* present do último quadro não chegou à tela (ocluído) */
    hg_cursor      cursor;        /* calloc = HG_CURSOR_ARROW */
    void*          surface;       /* dono: backend->attach/detach */
    hg_window*     next;          /* lista de janelas do contexto */
    /* decorations (decor.c) */
    int            custom;        /* sem barra nativa */
    hg_hit_region* regions;
    uint32_t       region_count, region_cap;
    uint32_t       state;         /* últimas flags HG_WINDOW_* enviadas */
    int            fullscreen;
    int            nc_tracking;   /* TrackMouseEvent(TME_NONCLIENT) ativo */
    int            nc_hover;      /* ponteiro sobre o botão maximizar (não-cliente) */
    int            active;        /* último WM_ACTIVATE */
    WINDOWPLACEMENT saved_place;  /* antes do fullscreen */
    LONG_PTR       saved_style;
    float          min_w, min_h;  /* tamanho mínimo lógico da área cliente (0 = sem) */
    hg_text_input  text_input;    /* calloc = HG_TEXT_INPUT_NORMAL */
    int            sys_dark, sys_reduce_motion; /* últimos valores enviados (appearance.c) */
    HICON          icon;          /* do desc (NULL = padrão); destruído com a janela */
    hg_drop_paths  drop;          /* drop.c */
    void*          drop_target;   /* IDropTarget registrado (drop_win32.c) */
    int            ole_init;      /* OleInitialize deu certo: OleUninitialize no destroy */
};

/* Converte uma mensagem Win32 em evento; 1 se tratou. */
int  hg__window_translate(hg_window* win, UINT msg, WPARAM wp, LPARAM lp);
/* Reaplica o IME conforme win->text_input (depois de recriar a HWND). */
void hg__window_apply_text_input(hg_window* win);
/* WM_SETCURSOR: aplica o cursor da janela na área cliente; 1 se tratou. */
int  hg__window_on_setcursor(hg_window* win, LPARAM lp);
/* Troca a HWND por uma idêntica (antes de prender o OpenGL depois de outro backend). */
hg_result hg__window_recreate_hwnd(hg_window* win);
/* Mensagens das decorations; 1 se tratou (resultado em *out). */
int  hg__decor_wndproc(hg_window* win, UINT msg, WPARAM wp, LPARAM lp, LRESULT* out);
/* Reavalia as flags de estado e enfileira HG_EVENT_WINDOW_STATE se mudaram. */
void hg__decor_update_state(hg_window* win);
/* Reaplica o quadro (SWP_FRAMECHANGED) depois de criar/recriar a HWND. */
void hg__decor_refresh_frame(hg_window* win);
void hg__decor_free(hg_window* win);
/* SetWindowPlacement com a posição pedida (também mostra a janela, conforme `maximized`). */
hg_result hg__window_apply_placement(HWND hwnd, const hg_window_placement* placement);
/* Enfileira evento de mouse com coordenadas de cliente em pixels físicos. */
void hg__window_push_mouse(hg_window* win, hg_event_kind kind, int x, int y, uint32_t button);
/* Arrastar arquivos (drop_win32.c): DragAcceptFiles + IDropTarget na HWND atual. */
void hg__drop_register(hg_window* win);
/* Desfaz o registro na HWND atual (antes de destruí-la ou trocá-la). */
void hg__drop_revoke(hg_window* win);
/* Libera o IDropTarget e o OLE (no destroy, depois do revoke). */
void hg__drop_shutdown(hg_window* win);
/* WM_DROPFILES (fallback sem OLE): lê o HDROP, enfileira FILE_DROP e libera. */
void hg__drop_wm_dropfiles(hg_window* win, HDROP drop);
/* Ativa DPI Per-Monitor V2 uma única vez por processo. */
void hg__dpi_enable_awareness(void);
float hg__dpi_scale_for(HWND hwnd);

#else /* macOS (platform/macos) */
#include <stdatomic.h>

struct hg_window {
    hg_context*    ctx;
    void*          hwnd;          /* NSView* da área cliente (com CAMetalLayer): o "handle" dos backends */
    void*          nswindow;      /* NSWindow* (retido via CFBridgingRetain) */
    hg_event_queue events;
    uint32_t       width, height; /* pixels físicos da área cliente */
    float          dpi_scale;     /* backingScaleFactor */
    int            skip_frame;
    struct hg_frame_diff* diff;   /* quadro mostrado, para hg_frame_draw (frame.c) */
    void         (*on_submit)(void* user, hg_window* win); /* testes */
    void*          on_submit_user;
    int            occluded;
    hg_cursor      cursor;
    void*          surface;       /* dono: backend->attach/detach */
    hg_window*     next;
    int            custom;        /* sem barra nativa (barra transparente, conteúdo até o topo) */
    hg_hit_region* regions;
    uint32_t       region_count, region_cap;
    uint32_t       state;
    int            fullscreen;
    int            active;
    float          min_w, min_h;
    hg_text_input  text_input;    /* calloc = HG_TEXT_INPUT_NORMAL */
    int            secure_on;     /* EnableSecureEventInput pendente (contador global do SO) */
    int            sys_dark, sys_reduce_motion; /* últimos valores enviados (appearance.c) */
    void*          motion_observer; /* observador de "reduzir movimento" (CFBridgingRetain) */
    int            cursor_hidden; /* [NSCursor hide] pendente (HG_CURSOR_NONE) */
    double         normal_frame[4]; /* último frame sem zoom/tela cheia (x, y, w, h; coordenadas Cocoa) */
    double         zoom_target[4];  /* destino do zoom em curso (frames intermediários não são "normais") */
    int            zooming;
    atomic_int     wake_pending;  /* hg_window_wake de outra thread */
    hg_drop_paths  drop;          /* drop.c */
};
#endif
#endif
