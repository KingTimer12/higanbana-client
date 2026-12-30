/* hgui.h — API pública do core C do higanbana-gpui. */
#ifndef HGUI_H
#define HGUI_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ---- Erros --------------------------------------------------------- */
typedef int32_t hg_result;
#define HG_OK              0
#define HG_ERR_UNAVAILABLE 1
#define HG_ERR_DEVICE      2
#define HG_ERR_OOM         3
#define HG_ERR_INVALID     4

const char* hg_last_error(void);

/* ---- Geometria ----------------------------------------------------- */
typedef struct hg_rect  { float x, y, w, h; } hg_rect;
typedef struct hg_color { float r, g, b, a; } hg_color;

typedef struct hg_quad {
    hg_rect  rect;
    hg_color fill;
    hg_color border;
    float    radius[4];    /* tl, tr, br, bl */
    float    border_width;
    float    shadow_blur;
    hg_color shadow;
} hg_quad;

/* ---- Draw list ----------------------------------------------------- */
typedef struct hg_draw_list hg_draw_list;

hg_draw_list* hg_draw_list_create(void);
void          hg_draw_list_destroy(hg_draw_list* dl);
void          hg_draw_list_reset(hg_draw_list* dl);
hg_result     hg_draw_quad(hg_draw_list* dl, const hg_quad* quad);
hg_result     hg_push_clip(hg_draw_list* dl, hg_rect clip);
void          hg_pop_clip(hg_draw_list* dl);
uint32_t      hg_draw_list_quad_count(const hg_draw_list* dl);
/* Abre uma camada nova: tudo desenhado depois fica por cima de tudo antes.
 * Dentro de uma camada a ordem é fixa: quads, imagens, texto. */
hg_result     hg_draw_list_layer(hg_draw_list* dl);

/* ---- Backends e contexto --------------------------------------------- */
typedef enum hg_backend_kind {
    HG_BACKEND_AUTO = 0,
    HG_BACKEND_D3D11,
    HG_BACKEND_D3D12,
    HG_BACKEND_VULKAN,
    HG_BACKEND_OPENGL,
    HG_BACKEND_WGPU,
    HG_BACKEND_METAL  /* só macOS */
} hg_backend_kind;

typedef struct hg_backend_info {
    hg_backend_kind kind;
    char            name[32];
    char            adapter[128];
} hg_backend_info;

typedef struct hg_context hg_context;

/* Preenche até `max` backends disponíveis nesta máquina; devolve quantos. */
int             hg_enumerate_backends(hg_backend_info* out, int max);
/* Usa `preferred` se disponível; senão D3D11 -> OpenGL -> WGPU (Windows) ou Metal -> WGPU (macOS). */
hg_result       hg_context_create(hg_backend_kind preferred, hg_context** out);
void            hg_context_destroy(hg_context* ctx);
hg_backend_kind hg_context_backend(const hg_context* ctx);
/* Troca o backend sem fechar janelas: recria superfícies e o atlas de glyphs.
 * Se `kind` falhar, volta ao backend anterior e devolve o erro. */
hg_result       hg_context_switch_backend(hg_context* ctx, hg_backend_kind kind);
/* Adaptador do backend ativo (nome, GPU). */
hg_backend_info hg_context_backend_info(const hg_context* ctx);

/* ---- Janela e eventos ------------------------------------------------- */
typedef struct hg_window hg_window;

/* Posição e tamanho da janela para salvar e restaurar entre sessões, em coordenadas de tela
 * nativas (opacas para o app: servem para devolver a hg_window_set_placement):
 * Win32 = rcNormalPosition de WINDOWPLACEMENT (pixels físicos, coordenadas da área de trabalho);
 * macOS = frame externo em pontos, origem no canto superior esquerdo da tela principal.
 * x, y, width e height são sempre os da janela restaurada, mesmo maximizada ou em tela cheia. */
typedef struct hg_window_placement {
    int32_t  x, y;
    uint32_t width, height;
    int      maximized; /* maximizada (Win32) / com zoom (macOS) */
} hg_window_placement;

typedef struct hg_window_desc {
    const char* title_utf8;
    uint32_t    width, height; /* em pixels lógicos */
    int         resizable;
    /* Ícone RGBA8 sem pré-multiplicar, linhas contíguas (width * 4 bytes); NULL ou tamanho
     * zero = padrão. Win32: WM_SETICON (grande e pequeno); macOS: ícone do app no Dock. */
    const uint8_t* icon_rgba;
    uint32_t       icon_width, icon_height;
    /* Win32: AppUserModelID do processo (agrupa na barra de tarefas, vale para o processo
     * todo); macOS: ignorado (o bundle id vem do Info.plist). NULL = padrão. */
    const char* app_id;
    /* Posição salva (NULL = padrão: centralizada no macOS, CW_USEDEFAULT no Win32).
     * Aplicada antes de mostrar a janela; o SO a puxa para uma tela visível se ela sumiu. */
    const hg_window_placement* placement;
} hg_window_desc;

typedef enum hg_event_kind {
    HG_EVENT_NONE = 0,
    HG_EVENT_CLOSE,
    HG_EVENT_RESIZE,
    HG_EVENT_MOUSE_MOVE,
    HG_EVENT_MOUSE_DOWN,
    HG_EVENT_MOUSE_UP,
    HG_EVENT_SCROLL,
    HG_EVENT_KEY_DOWN,
    HG_EVENT_KEY_UP,
    HG_EVENT_CHAR,
    HG_EVENT_WINDOW_STATE, /* u.state.flags (HG_WINDOW_*) mudou */
    HG_EVENT_WAKE,         /* hg_window_wake (outra thread pediu para acordar) */
    HG_EVENT_APPEARANCE,   /* tema do sistema ou "reduzir movimento" mudou (u.appearance) */
    /* Arquivos do SO arrastados sobre a janela (u.drop; caminhos em hg_window_dropped_path).
     * HOVER repete enquanto o ponteiro anda; LEAVE = saiu ou cancelou; DROP = soltou. */
    HG_EVENT_FILE_HOVER,
    HG_EVENT_FILE_DROP,
    HG_EVENT_FILE_LEAVE
} hg_event_kind;

#define HG_MOD_SHIFT 1u
#define HG_MOD_CTRL  2u
#define HG_MOD_ALT   4u
#define HG_MOD_META  8u  /* Cmd no macOS, tecla Windows no Win32 */
#define HG_MOD_CAPS  16u /* Caps Lock ligado (estado travado, não a tecla segurada) */

typedef struct hg_event {
    hg_event_kind kind;
    uint32_t      mods;
    union {
        struct { float x, y; uint32_t button; } mouse;
        struct { float dx, dy; } scroll;
        struct { uint32_t key; int repeat; } key; /* virtual key do Windows */
        struct { uint32_t codepoint; } text;
        struct { uint32_t width, height; float dpi_scale; } resize;
        struct { uint32_t flags; } state;
        struct { int dark; int reduce_motion; } appearance; /* valores novos (1/0) */
        struct { float x, y; uint32_t count; } drop; /* pixels lógicos; count = nº de caminhos */
    } u;
} hg_event;

hg_result hg_window_create(hg_context* ctx, const hg_window_desc* desc, hg_window** out);
void      hg_window_destroy(hg_window* win);
/* 1 = evento escrito em *out; 0 = fila vazia. Não bloqueia. */
int       hg_window_poll_event(hg_window* win, hg_event* out);
/* Bloqueia até chegar um evento (app ocioso não gasta CPU). */
hg_result hg_window_wait_event(hg_window* win, hg_event* out);
float     hg_window_dpi_scale(const hg_window* win);
/* Espera um evento por até `timeout_ms`. Sem evento no prazo: out->kind = HG_EVENT_NONE.
 * Usado pelo laço enquanto há animação/timer pendente. */
hg_result hg_window_wait_event_timeout(hg_window* win, uint32_t timeout_ms, hg_event* out);

/* Thread-safe: acorda hg_window_wait_event* com HG_EVENT_WAKE (ex.: quadro de vídeo novo). */
void      hg_window_wake(hg_window* win);

/* ---- Decorations e estado da janela ----------------------------------- */
/* Região da janela publicada pelo app (pixels lógicos do cliente). */
typedef enum hg_hit { HG_HIT_CLIENT = 0, HG_HIT_CAPTION, HG_HIT_MAXIMIZE } hg_hit;
typedef struct hg_hit_region { float x, y, w, h; hg_hit kind; } hg_hit_region;

typedef enum hg_window_cmd {
    HG_WINDOW_MINIMIZE = 0,
    HG_WINDOW_MAXIMIZE,
    HG_WINDOW_RESTORE,
    HG_WINDOW_TOGGLE_MAXIMIZE,
    HG_WINDOW_CLOSE,
    HG_WINDOW_ENTER_FULLSCREEN,
    HG_WINDOW_EXIT_FULLSCREEN
} hg_window_cmd;

#define HG_WINDOW_MAXIMIZED  1u
#define HG_WINDOW_MINIMIZED  2u
#define HG_WINDOW_FULLSCREEN 4u
#define HG_WINDOW_FOCUSED    8u

typedef enum hg_decorations {
    HG_DECOR_NATIVE = 0,
    /* Sem barra nativa; o app desenha a barra e publica as regiões. Mantém snap, sombra e
     * animações do Windows. */
    HG_DECOR_CUSTOM,
    /* Como CUSTOM, mas no macOS os três botões do sistema continuam à mostra, sobre o conteúdo.
     * No Windows é igual a CUSTOM. */
    HG_DECOR_CUSTOM_BUTTONS,
} hg_decorations;
hg_result hg_window_set_decorations(hg_window* win, hg_decorations mode);
/* Copia as regiões; a última que contém o ponto vence (ordem de pintura).
 * Bordas de redimensionar (6 px) são do core. */
hg_result hg_window_set_hit_regions(hg_window* win, const hg_hit_region* regions, uint32_t count);
hg_result hg_window_command(hg_window* win, hg_window_cmd cmd);
/* Flags HG_WINDOW_* atuais. */
uint32_t  hg_window_state(const hg_window* win);

/* ---- Cursor ------------------------------------------------------------ */
typedef enum hg_cursor {
    HG_CURSOR_ARROW = 0,
    HG_CURSOR_HAND,
    HG_CURSOR_IBEAM,
    HG_CURSOR_CROSSHAIR,
    HG_CURSOR_NOT_ALLOWED,
    HG_CURSOR_RESIZE_EW,
    HG_CURSOR_RESIZE_NS,
    HG_CURSOR_MOVE,
    HG_CURSOR_WAIT,
    HG_CURSOR_NONE  /* oculto (vídeo em tela cheia) */
} hg_cursor;

/* Cursor mostrado enquanto o mouse está na área cliente (aplicado via WM_SETCURSOR). */
hg_result hg_window_set_cursor(hg_window* win, hg_cursor cursor);
hg_cursor hg_window_cursor(const hg_window* win);

/* Modo de entrada de texto da janela (o runner troca quando o foco muda). */
typedef enum hg_text_input {
    HG_TEXT_INPUT_NORMAL = 0,
    HG_TEXT_INPUT_SECRET  /* campo de senha: sem IME (Win32) e com entrada segura (macOS) */
} hg_text_input;

/* SECRET desliga o IME (Win32 `ImmAssociateContextEx`) ou liga `EnableSecureEventInput`
 * (macOS, só enquanto a janela é a principal). Destruir a janela volta ao normal. */
hg_result hg_window_set_text_input(hg_window* win, hg_text_input mode);
hg_text_input hg_window_text_input(const hg_window* win);

/* Tamanho mínimo da área cliente em pixels lógicos (0, 0 = sem limite). */
hg_result hg_window_set_min_size(hg_window* win, float width, float height);

/* Título da janela (UTF-8). */
hg_result hg_window_set_title(hg_window* win, const char* title_utf8);

/* Posição atual para salvar (ver hg_window_placement). */
hg_result hg_window_get_placement(const hg_window* win, hg_window_placement* out);
/* Restaura uma posição salva (width/height > 0). Em tela cheia só vale ao sair dela. */
hg_result hg_window_set_placement(hg_window* win, const hg_window_placement* placement);

/* Caminho `index` do último FILE_HOVER/FILE_DROP (UTF-8, sem terminador). Escreve em *out_len
 * o tamanho; copia para `buf` só se `cap >= *out_len`. Os caminhos valem até o próximo evento de
 * arquivo (ler logo ao tirar o evento da fila). Índice fora: HG_ERR_INVALID. */
hg_result hg_window_dropped_path(const hg_window* win, uint32_t index, char* buf, size_t cap, size_t* out_len);

/* ---- Preferências do sistema --------------------------------------------- */
/* Mudanças de qualquer uma das duas chegam como HG_EVENT_APPEARANCE em cada janela
 * (só quando o valor muda de fato). */
/* 1 = tema escuro do sistema (Win32: AppsUseLightTheme == 0; macOS: aparência DarkAqua). */
int hg_system_dark(void);
/* 1 = o usuário pediu menos movimento (Win32: SPI_GETCLIENTAREAANIMATION desligado;
 * macOS: accessibilityDisplayShouldReduceMotion). */
int hg_system_reduce_motion(void);

/* ---- Área de transferência -------------------------------------------- */
/* Copia `len` bytes UTF-8 como CF_UNICODETEXT. */
hg_result hg_clipboard_set_text(const char* utf8, size_t len);
/* Caps Lock ligado agora (1/0): estado inicial, antes de qualquer evento de tecla. */
int hg_keyboard_caps_lock(void);
/* Escreve em *out_len o tamanho UTF-8 do texto da área de transferência (0 se vazia).
 * Copia para `out` só se `cap >= *out_len` (sem terminador); senão só informa o tamanho. */
hg_result hg_clipboard_get_text(char* out, size_t cap, size_t* out_len);

/* ---- Shell: abrir URL e mostrar arquivo ------------------------------------ */
/* Abre `url_utf8` no app padrão (navegador, cliente de e-mail...). Exige esquema
 * ("https:", "mailto:"...; letra de unidade "C:" não conta, e "file:" é recusado): caminho
 * solto dá HG_ERR_INVALID, para nunca abrir nem executar um arquivo local. Win32: ShellExecuteW; macOS: NSWorkspace openURL. */
hg_result hg_open_url(const char* url_utf8);
/* Abre a pasta do arquivo com ele selecionado (Explorer/Finder). Caminho inexistente:
 * HG_ERR_INVALID. Win32: SHOpenFolderAndSelectItems (vírgulas no nome não quebram, ao contrário
 * de `explorer /select,`); macOS: activateFileViewerSelectingURLs. */
hg_result hg_reveal_path(const char* path_utf8);

/* Formatos da área de transferência rica. */
typedef enum hg_clipboard_format {
    HG_CLIPBOARD_TEXT = 0, /* texto puro (Win32 CF_UNICODETEXT; macOS public.utf8-plain-text) */
    HG_CLIPBOARD_HTML,     /* fragmento HTML (Win32 "HTML Format" com cabeçalho CF_HTML; macOS public.html) */
    HG_CLIPBOARD_TSV       /* tabela separada por tab (macOS public.utf8-tab-separated-values-text;
                            * Win32 não tem formato padrão: vira o texto se não houver item TEXT) */
} hg_clipboard_format;

typedef struct hg_clipboard_item {
    hg_clipboard_format format;
    const char*         utf8; /* `len` bytes, sem terminador obrigatório */
    size_t              len;
} hg_clipboard_item;

/* Troca o conteúdo da área de transferência por estes itens, de uma vez (um formato de cada;
 * repetido: vale o último). count 0 só esvazia. */
hg_result hg_clipboard_set(const hg_clipboard_item* items, uint32_t count);
/* Como hg_clipboard_get_text, no formato pedido. HTML devolve só o fragmento (no Win32 sem o
 * cabeçalho CF_HTML). Formato ausente: *out_len = 0 e HG_OK. */
hg_result hg_clipboard_get(hg_clipboard_format format, char* out, size_t cap, size_t* out_len);

/* ---- Frame ------------------------------------------------------------ */
hg_result hg_frame_begin(hg_window* win, hg_color clear);
hg_result hg_frame_submit(hg_window* win, const hg_draw_list* dl);
hg_result hg_frame_end(hg_window* win, int vsync);
/* begin + submit + end comparando com o quadro que está na tela. Nada mudou: não desenha nem
 * apresenta (*drawn = 0: o vsync não freou; quem anima espera por conta própria). No D3D11, pouca
 * mudança redesenha só os retângulos que mudaram. *drawn = fração da janela redesenhada, 0..1. */
hg_result hg_frame_draw(hg_window* win, hg_color clear, const hg_draw_list* dl, int vsync, float* drawn);
/* 1 = o present do último quadro não chegou à tela (tela bloqueada, monitor desligado, janela
 * toda coberta: DXGI_STATUS_OCCLUDED no D3D11/D3D12, Occluded no WGPU). Nesse caso o present
 * volta na hora mesmo com vsync: quem anima deve esperar por conta própria. Zerado em
 * hg_frame_begin. No Metal, janela oculta desenha offscreen e não apresenta (também 1).
 * OpenGL e Vulkan não informam oclusão (sempre 0). */
int       hg_window_occluded(const hg_window* win);

/* ---- Imagens ---------------------------------------------------------- */
typedef struct hg_image hg_image;

/* Pixels RGBA8 com alfa pré-multiplicado; `stride` = bytes por linha. O core copia
 * os pixels, cria a textura no primeiro uso e solta a cópia (a imagem que recebe
 * hg_image_update guarda a dela). Na troca de backend, imagem sem cópia volta vazia
 * até ser recriada por quem tem os pixels.
 * Destruir só depois de enviar (hg_frame_submit) os frames que a usam. */
hg_result hg_image_create(hg_context* ctx, uint32_t width, uint32_t height, const uint8_t* rgba,
                          uint32_t stride, hg_image** out);
void      hg_image_destroy(hg_image* img);
/* Troca os pixels (mesmo tamanho e formato de hg_image_create). A textura é atualizada no
 * lugar quando o backend suporta; senão é recriada no próximo desenho. */
hg_result hg_image_update(hg_image* img, const uint8_t* rgba, uint32_t stride);
void      hg_image_size(const hg_image* img, uint32_t* width, uint32_t* height);

typedef struct hg_image_draw {
    hg_rect  rect;      /* destino em pixels */
    hg_rect  uv;        /* região da imagem, 0..1 ({0,0,1,1} = inteira) */
    hg_color tint;      /* multiplica a imagem; {1,1,1,1} = original */
    float    radius[4]; /* tl, tr, br, bl */
} hg_image_draw;

hg_result hg_draw_image(hg_draw_list* dl, hg_image* img, const hg_image_draw* draw);

/* ---- Shaders do usuário ------------------------------------------------ */
typedef struct hg_shader hg_shader;

/* Código já traduzido por alvo (UTF-8 terminado em 0; qualquer um pode ser NULL).
 * glsl_vs/glsl_fs: um fonte por estágio; wgsl e msl: módulo completo. O core copia tudo.
 * msl (Metal): entradas `vs_main`/`ps_main`; uniform em buffer(0), backdrop em texture(0),
 * sampler em sampler(0), nos dois estágios. */
typedef struct hg_shader_code {
    const char*     hlsl;
    const char*     glsl_vs;
    const char*     glsl_fs;
    const char*     wgsl;
    const uint32_t* spirv;
    size_t          spirv_words;
    const char*     msl;
} hg_shader_code;

hg_result   hg_shader_create(hg_context* ctx, const hg_shader_code* code, hg_shader** out);
void        hg_shader_destroy(hg_shader* sh);
/* Erro do compilador nativo no backend atual; NULL = ok. */
const char* hg_shader_error(const hg_shader* sh);

#define HG_SHADER_BACKDROP 1u /* flags: o shader lê o que já foi desenhado atrás */
#define HG_SHADER_PARAMS   16
/* Tamanho do uniform HgShaderUniforms (b0 / binding 0): 4 vec4 + params[16] vec4 = 320 bytes. */
#define HG_SHADER_UNIFORM_BYTES 320u

/* Atenção: zerada (= {0}) não desenha nada, porque opacity 0 é transparente: preencha opacity
 * (1.0 = opaco); scale = fator da janela (1.0 sem DPI). */
typedef struct hg_shader_draw {
    hg_rect  rect;      /* destino em pixels */
    float    radius[4]; /* tl, tr, br, bl */
    float    time;      /* segundos */
    float    scale;     /* fator de escala da janela */
    float    opacity;
    float    params[HG_SHADER_PARAMS][4];
    uint32_t flags;
} hg_shader_draw;

/* Desenha o shader numa camada própria, herdando o clip atual. */
hg_result hg_draw_shader(hg_draw_list* dl, hg_shader* sh, const hg_shader_draw* d);

/* ---- Alvo de vídeo (OpenGL → textura D3D11, só no backend D3D11) ------- */
/* Uma thread de render (mpv) desenha com OpenGL em texturas D3D11 do device da UI
 * (WGL_NV_DX_interop2); a UI desenha a última publicada como hg_image.
 * create, image e destroy: thread da UI; gl_init, gl_proc, begin, end e gl_release: thread de render. */
typedef struct hg_video_target hg_video_target;

/* HG_ERR_UNAVAILABLE se o backend atual não é D3D11. */
hg_result hg_video_target_create(hg_context* ctx, hg_video_target** out);
/* Contexto OpenGL escondido + interop, corrente nesta thread. HG_ERR_UNAVAILABLE sem a extensão. */
hg_result hg_video_target_gl_init(hg_video_target* t);
/* Função GL/WGL pelo nome (para o mpv). NULL se não existir. */
void*     hg_video_target_gl_proc(hg_video_target* t, const char* name);
/* Começa um quadro w×h: *fbo fica ligado com a textura livre como cor. */
hg_result hg_video_target_begin(hg_video_target* t, uint32_t width, uint32_t height, uint32_t* fbo);
/* Termina o quadro e o publica para a UI. */
hg_result hg_video_target_end(hg_video_target* t);
/* Libera GL e interop (antes de a thread de render sair). */
void      hg_video_target_gl_release(hg_video_target* t);
/* Imagem com o último quadro publicado (*out NULL antes do primeiro); *fresh = 1 se trocou
 * desde a chamada anterior. A imagem pertence ao alvo: vale até hg_video_target_destroy. */
hg_result hg_video_target_image(hg_video_target* t, hg_image** out, int* fresh);
/* Depois de hg_video_target_gl_release (ou se o GL nunca iniciou). */
void      hg_video_target_destroy(hg_video_target* t);

/* ---- Estatísticas ----------------------------------------------------- */
typedef struct hg_stats {
    float    frame_ms;      /* intervalo entre os dois últimos hg_frame_end */
    uint64_t gpu_bytes;     /* buffers + texturas do backend */
    uint64_t arena_bytes;   /* memória reservada pela última draw list enviada */
    uint32_t draw_calls;    /* do último frame */
    uint32_t atlas_entries; /* glyphs residentes no atlas */
    uint64_t image_ram_bytes; /* cópias de pixels de imagem ainda na RAM (dinâmicas ou não enviadas) */
    uint32_t shaped_texts;  /* textos moldados (sem cache) no último frame com texto */
    uint64_t shape_bytes;   /* memória do cache de texto moldado (0 no macOS) */
} hg_stats;

void hg_context_stats(const hg_context* ctx, hg_stats* out);

/* ---- Texto ------------------------------------------------------------ */
typedef uint32_t hg_font_id;

typedef struct hg_text_metrics {
    float width, height;
    float baseline; /* distância do topo até a linha de base da 1ª linha */
} hg_text_metrics;

/* weight: 100..900 (400 normal, 700 negrito). Fontes do sistema, com fallback (CJK etc.). */
hg_result hg_font_load(hg_context* ctx, const char* family_utf8, float weight, int italic, hg_font_id* out);
/* Soma um .ttf/.otf às famílias deste contexto (nada é instalado no sistema).
 * Depois disso hg_font_load acha a família pelo nome. Precisa do Windows 10 1703+. */
hg_result hg_font_add_file(hg_context* ctx, const char* path_utf8);
/* *out = 1 se a família existe (sistema ou arquivo somado). */
hg_result hg_font_family_exists(hg_context* ctx, const char* family_utf8, int* out);
/* max_width <= 0: sem quebra de linha. */
hg_result hg_text_measure(hg_context* ctx, hg_font_id font, float size_px, const char* utf8, size_t len,
                          float max_width, hg_text_metrics* out);
/* (x, y) = canto superior esquerdo da caixa de texto. */
hg_result hg_draw_text(hg_draw_list* dl, hg_font_id font, float size_px, float x, float y, float max_width,
                       hg_color color, const char* utf8, size_t len);

/* x (px, relativo ao início, linha única) do cursor antes do byte `byte_index`
 * (fronteira de caractere; == len = fim do texto). */
hg_result hg_text_caret_x(hg_context* ctx, hg_font_id font, float size_px, const char* utf8, size_t len,
                          size_t byte_index, float* out_x);
/* Fronteira de caractere (índice de byte) mais próxima do ponto x (linha única). */
hg_result hg_text_hit_test(hg_context* ctx, hg_font_id font, float size_px, const char* utf8, size_t len,
                           float x, size_t* out_byte_index);
/* x de todas as fronteiras num só layout: `out_x[k]` = x antes do k-ésimo codepoint,
 * `out_x[count-1]` = fim. `count` precisa ser (codepoints + 1). */
hg_result hg_text_caret_positions(hg_context* ctx, hg_font_id font, float size_px, const char* utf8, size_t len,
                                  float* out_x, size_t count);

#ifdef __cplusplus
}
#endif
#endif /* HGUI_H */
