# Componentes para o Violet — Roadmap

> **For agentic workers:** este é o plano-mestre. Cada fase (F0…F6) vira um plano detalhado próprio
> (`2026-12-xx-gpui-<fase>.md`, no formato de `2026-11-27-gpui-shaders.md`) antes de ser executada.
> Não implementar direto daqui.

**Goal:** dar ao `higanbana-gpui` tudo o que falta para portar a UI egui do Violet
(`~/app/violet/src/ui`, ~30 mil linhas) para a shell gpui que já existe em `~/app/violet/src/gpui/`.

**Fonte:** o pedido "componentes que faltam no higanbana-gpui (para o Violet)" e três levantamentos
feitos em 2026-12-02 (APIs do crate, core C, UI do Violet). As referências `arquivo:linha` abaixo
vêm deles.

**Plataformas:** só Windows (Win32) e macOS (Cocoa/Metal). Não há backend Linux
(`higanbana-gpui-sys/build/core.rs:79-84` aborta). Todo recurso de plataforma é feito nos dois.

## Global Constraints

- Convenções de `src/components/basic/mod.rs:3-21`: um arquivo por componente, cores só do `Theme`,
  raio de `theme.radius`, alturas de `ComponentSize::height()`, anel de foco só com
  `cx.focus().visible`, e desabilitado com `opacity(0.5)` + `.disabled(true)`.
- Estado na view e componente com `new(id, &State, lens)`. A lente é `Rc<dyn Fn(&mut V) -> &mut S>`
  (`overlay/common.rs:11`), os callbacks são `Rc<dyn Fn(&mut V, T, &mut EventCx)>`, e os sub-ids
  vêm de `sub`/`sub_i`.
- A lógica de teclado e de seleção fica pura no `*_state.rs`, testável sem árvore
  (`SelectState::key -> KeyOutcome`, `select_state.rs:48`).
- Animação só por `cx.animate*`/`presence` com `Transition`. Em repouso não há rebuild por quadro.
  Com `reduce_motion` ligado, toda animação vai direto ao alvo (ver F0.5).
- Tudo que lista dados é virtualizado. Metas: `DataGrid` com 1M × 50 a 60 fps no Metal, e
  `TreeView` com 100 mil nós visíveis.
- Docs e comentários em português. Uma linha por componente na tabela do `README.md` (seção
  componentes, `README.md:516`), com pipes escapados `\|`.
- Galeria: uma seção em `examples/gallery/sections/` registrada em `SECTIONS`, mostrando vazio,
  carregando, erro, desabilitado, claro e escuro (`HGUI_GALLERY_THEME`).
- Testes: `tests_*.rs` ao lado do código ou `components/overlay/tests/` com o `Harness`
  (`overlay/tests/mod.rs:20-74`). Suíte: `cargo test --workspace`.
- Commits sem trailer `Co-Authored-By`, um por tarefa, sem push. Branch por fase
  (`feat/gpui-f0-fundacoes`, …).

## Decisões (aprovadas em 2026-12-02: as quatro propostas)

1. **Cmd × Ctrl no macOS.** Hoje Cmd e Control caem os dois em `ctrl` (`mac_window.m:25-31`).
   Proposta: adicionar `Modifiers.meta` (Cmd/Win) e `Modifiers.caps_lock`, mais o helper
   `Modifiers::command()` (Cmd no macOS, Ctrl no resto). O `ctrl` continua ligado para Cmd numa
   fase de transição, marcado como obsoleto, para não quebrar `ev.ctrl('c')` em todo o crate.
   Depois que tudo usar `command()`, o `ctrl` passa a significar só Control.
   **Alternativa:** quebrar de uma vez e ajustar os usos.
2. **`DropdownMenu`.** Ele vira um caso de `ContextMenu` (proposta), o que muda a API de `.item`.
   O Violet não usa `DropdownMenu` hoje.
3. **Desenho das células.** Uma `div` com texto por célula visível (~40 × 15 = 600 elementos por
   quadro), ou uma linha desenhada como um elemento só, com as células como runs de texto
   posicionados. Proposta: começar com `div` por célula e medir no `frame_bench`. O plano B só
   entra se o custo por quadro passar de ~4 ms em release.
4. **Escopo de plataforma.** O diálogo nativo de arquivo fica fora (o Violet continua com `rfd`).
   O mesmo vale para atalhos globais do SO (`RegisterHotKey`): o pedido fala de atalhos da janela,
   que já são despachados pela raiz.

---

## F0 — Fundações (pré-requisito de quase tudo)

O que falta no runtime e trava os componentes. Cada item é uma tarefa com testes.

### F0.1 Scroll nos dois eixos
- **Hoje:** `Overflow { Scroll, ScrollX }` tem um eixo por contêiner, e o offset é um único `f32`
  (`layout/position.rs:11`). `scroll_view()` devolve a altura mesmo em `ScrollX`
  (`tree/scroll.rs:27`, bug). Não há contêiner 2D.
- **Fazer:**
  - `Overflow::ScrollXY`, com offsets guardados como `Point` por id;
  - `cx.scroll_offset_xy(id) -> Point`, `cx.scroll_view_size(id) -> Option<Size>` e
    `scroll_to_xy`;
  - roteamento da roda nos dois eixos e Shift+roda para o horizontal (`input/dispatch.rs:153`);
  - `scroll_into_view` nos dois eixos;
  - corrigir `scroll_view` para devolver o eixo certo.
- **Scrollbars arrastáveis:** hoje são só desenho (`paint/painter.rs:156,232`). Precisam de hit
  test, arraste do thumb e clique na trilha. Sem isso não dá para navegar 1M de linhas.
- **Testes:** `tree/tests_scroll.rs` (offsets, clamp, roda com e sem Shift, into_view 2D).

### F0.2 Virtualização O(log n)
- **Hoje:** `visible_range` varre a lista inteira a cada render (`virtual_list.rs:26`). Com 1M de
  linhas são 1M de iterações por quadro.
- **Fazer:**
  - `VirtualList::uniform(id, count, height)`, em O(1);
  - para alturas variáveis, `Arc<[f32]>` de somas prefixas com busca binária;
  - extrair `Axis1D { offsets }` reutilizável para as colunas do `DataGrid` (larguras variáveis).
- **Testes:** casos de borda do `visible_range` (vazio, fim, gap, overscan) nos dois modos.

### F0.3 `measure_text` no cx
- **Hoje:** existe só em `gfx::Context` e no `GpuMeasurer` (`app/measurer.rs:16`).
- **Fazer:** `RenderCx::measure_text(&str, size, family) -> Size` e o mesmo no `EventCx`, usando o
  measurer do frame. Nos testes, o `FakeMeasurer` responde.

### F0.4 Modificadores e Caps Lock (core C)
- `hgui.h:105-107`: `HG_MOD_META = 8`, `HG_MOD_CAPS = 16`.
- Win32 (`window/input.c:5-11`): `GetKeyState(VK_LWIN|VK_RWIN)` e `GetKeyState(VK_CAPITAL) & 1`.
- macOS (`mac_window.m:25-31`): separar `NSEventModifierFlagCommand` de `Control` e adicionar
  `NSEventModifierFlagCapsLock`. O `flagsChanged` (:280-293) também emite o estado novo.
- Rust (`gfx/event.rs:24-55`): campos `meta` e `caps_lock`, e `Modifiers::command()` (decisão 1).
- `Key` (`input/key.rs:6`): adicionar `Insert` e `CapsLock`, e tirar Caps de `Other(0x14)`.
- **Testes:** `higanbana-gpui-sys/tests/platform.rs` com a conversão de flags.

### F0.5 `reduce_motion`
- **Hoje:** não existe no crate. Há um precedente no app desktop (`desktop/motion.rs:80-95`).
- **Fazer:**
  - `App::reduce_motion(bool)` e `EventCx::set_reduce_motion`;
  - o `Animator` resolve tudo centralmente: com a flag ligada, `animate*` devolve o alvo,
    `presence` devolve `Some(1.0)`/`None` sem fade, e `animate_loop` devolve um valor fixo;
  - nenhum componente precisa tratar o caso;
  - a leitura da preferência do SO vai para F3.
- **Testes:** `anim/` (tween, spring, presence e loop com a flag ligada).

### F0.6 Overlays: flip, foco e pilha
- **Flip no ponto:** `Anchor::Point` só faz clamp (`tree/overlay.rs:8-44`). Fazer o espelhamento
  horizontal e vertical quando não couber (menu de contexto no canto inferior direito).
- **Ancoragem lateral para submenus:** `Anchor::right_of(id)` com `align(Start)` já existe. Garantir
  que ela vira para `left_of` sem caber, como o `beside()`.
- **Foco ao abrir e restaurar ao fechar:** cada overlay modal guarda quem tinha o foco e devolve no
  fechamento. `Overlay::autofocus(id)`.
- **Dismiss em cascata:** um clique num overlay ancestral fecha só os filhos dele
  (`input/dismiss.rs:10`, que já funciona assim). Adicionar `Overlay::group(id)` para que um menu e
  seus submenus contem como "dentro" uns dos outros.

### F0.7 Arrastar e soltar entre elementos
- **Hoje:** só existe captura do ponteiro (`dispatch.rs:78-80`). Não há payload, alvo nem preview.
- **Fazer, no `Tree`:**
  - `DragSession { source: ElementId, payload: Box<dyn Any>, start, threshold 4px }`;
  - `.draggable(payload_fn)` e `.drop_target(accept_fn, on_drop)`;
  - `cx.drag_state()` devolve a posição, o alvo sob o cursor e a posição relativa (para o
    indicador antes/dentro/depois);
  - preview como overlay `Anchor::at(cursor)`; Esc cancela.
- **Uso:** `TreeView`, `DocumentTabs`, `KeyValueList` e, em F3, o drop de arquivos do SO.
- **Testes:** limiar, alvo, cancelamento e drop fora.

### F0.8 Clipboard e cursor no cx
- `EventCx::clipboard_set_text`/`clipboard_get_text`, por cima de `gfx/clipboard.rs:6,11`. Nos
  testes vira um clipboard falso.
- Os formatos ricos ficam para F3, mas a assinatura já é `ClipboardItem`.

### F0.9 Mapa de teclas da janela
- **Hoje:** atalhos ficam em `on_key_down` na raiz. Um campo focado engole a tecla antes.
- **Fazer:**
  - `App::bind("cmd-enter", Command)` e `cx.bind`;
  - parser `"ctrl-shift-k"`, com `cmd` resolvendo para Cmd/Ctrl via `command()`;
  - despacho antes dos handlers do elemento quando a combinação tem modificador, e depois quando é
    tecla simples;
  - `Command` é `Rc<dyn Fn(&mut V, &mut EventCx)>`.
- O `ShortcutRecorder` (P1) e o `Kbd` reaproveitam o mesmo parser e formatação (`⌘⇧K` × `Ctrl+Shift+K`).

**Ordem dentro de F0:** 0.2 → 0.1 → 0.3 → 0.4 → 0.5 → 0.8 → 0.6 → 0.7 → 0.9.

---

## F1 — Lote principal (DataGrid, TreeView, ContextMenu, Splitter)

Sem estes quatro, nenhuma tela principal porta. Ordem: Splitter (pequeno, valida F0.1 e o
arraste), ContextMenu (o DataGrid e o TreeView usam), DataGrid, TreeView.

### F1.1 `Splitter` — `src/components/layout/splitter.rs` (grupo novo `layout`)
- **Estado:** `SplitterState { sizes: Vec<PanelSize>, collapsed: Vec<bool>, drag: Option<Drag> }`,
  com `PanelSize::{Px(f32), Fraction(f32)}`.
- **API:** a do pedido (`horizontal`/`vertical`, `.panel(Panel::new(el).min().max().collapsible().flex())`,
  `.on_resize`).
- **Lógica pura:** `layout(total, panels) -> Vec<f32>` (min/max, redistribuição quando a janela
  muda e painel flex) e `drag(handle, delta)`. São o foco dos testes.
- **Interação:**
  - a alça tem hit de 8 px e linha de 1 px, com `CursorStyle::Resize*`;
  - a linha acende com `ring` no hover e no arraste (`animate_value` em `Color`);
  - duplo clique recolhe ou restaura com `Transition::spring`;
  - o atalho é opcional, via `SplitterState::toggle(i)` e F0.9.

### F1.2 `ContextMenu` — `src/components/overlay/context_menu.rs` + `menu_state.rs`
- **Modelo:** `MenuItem { label, icon, shortcut, kind: Action | Check(bool) | Radio(bool) | Submenu(Vec<MenuItem>) | Separator, disabled, destructive }`.
  Como é uma árvore de dados, `menu_state.rs` testa a navegação sem render.
- **Estado:** `MenuState { open: Option<Point|Anchor>, path: Vec<usize> (submenus abertos), highlighted, typeahead }`.
- **Abertura:** `on_mouse_down` com `MouseButton::Right` e `Anchor::at(p)` (F0.6 faz o flip).
- **Submenu:**
  - abre no hover depois de ~150 ms (`spawn_timer`);
  - triângulo de tolerância: guarda o ponto de saída e não troca de submenu enquanto o cursor estiver
    dentro do triângulo (saída, canto superior e canto inferior do submenu) e não tiver passado
    300 ms. Testável em `menu_state` com pontos sintéticos.
- **Teclado:** ↑↓ pulando separador e desabilitado, → abre, ← fecha, Enter, Esc e type-ahead
  (reusar `SelectState::type_ahead`).
- **Visual:** atalho com `Kbd`; destrutivo com `destructive`; animação de escala 0,96 → 1 com fade
  de 120 ms a partir da origem. O transform de escala existe em `tree/transform.rs`; confirmar se
  aceita origem.
- **`DropdownMenu`:** reescrito como trigger + `ContextMenu` ancorado `below(id)` (decisão 2).
- **Testes:** navegação, type-ahead, submenu por teclado, triângulo e dismiss em cascata.

### F1.3 `DataGrid` — `src/components/data/` (grupo novo `data`)
- **Arquivos:**
  - `grid_state.rs`: `DataGridState`, `Selection` portada e navegação;
  - `selection.rs`: port 1:1 de `~/app/violet/src/ui/selection.rs`;
  - `columns.rs`: larguras, somas prefixas e auto-ajuste;
  - `data_grid.rs`: render;
  - `cells.rs`: `CellContent` e o visual;
  - `edit.rs`: edição inline.
- **Seleção (port exato):**
  - `CellPos = (row, col)`, `Mode { Replace, Toggle, Extend, AddExtend }` e
    `Mode::from_modifiers` com `command()`;
  - `Selection { cells: BTreeSet, focus, anchor }` com `click`, `click_row`, `select_all` e
    `add_block`;
  - os 5 testes do Violet entram literalmente: `a_click_picks_one_cell`,
    `ctrl_adds_and_removes_cells`, `shift_picks_the_block_from_the_anchor`,
    `ctrl_shift_adds_a_block`, `row_numbers_pick_whole_rows`.
- **Extensões, com testes novos:**
  - `click_column` (simétrico a `click_row`) e `drag_to(cell)` (retângulo desde a âncora);
  - teclado: setas, PgUp/PgDn (página = linhas visíveis), Home/End, Ctrl+Home/End e Shift+mover,
    que estende pela âncora como `Extend`.
- **`BTreeSet` com 1M de linhas:** Ctrl+A sobre 1M × 50 colocaria 50M entradas no conjunto.
  - **Proposta:** guardar a seleção como lista de retângulos (`Vec<Block>`) com toggle por
    subtração, mantendo a API e o comportamento do Violet.
  - Os testes portados validam a equivalência.
  - Decidir no plano detalhado de F1.3. É o maior risco de desempenho do lote.
- **Layout:**
  - um contêiner `ScrollXY` (F0.1) com um espaçador do tamanho total;
  - as células visíveis ficam posicionadas em absoluto;
  - linhas com altura uniforme, via `VirtualList::uniform` / `Axis1D` (F0.2);
  - colunas por somas prefixas com busca binária;
  - o cabeçalho e a coluna `#` ficam fora do contêiner de rolagem e são deslocados pelo offset lido
    no rebuild (`rerender_on_scroll`), o que dá cabeçalho e coluna fixos sem sticky no runtime;
  - sombra do cabeçalho com `offset.y > 0`, animada.
- **Larguras:**
  - arrastar a borda do cabeçalho usa captura e `ResizeHorizontal`;
  - o duplo clique faz auto-ajuste pela amostra das primeiras 64 linhas visíveis ou carregadas, com
    `cx.measure_text` (F0.3), clamp 72..380 e o padrão inicial do Violet (`results.rs:1349`);
  - `DataGridState::widths()`/`set_widths()` para o app persistir.
- **Células (`CellContent`):**
  - `Text`, `Null` (itálico esmaecido) e `Bool` (checkbox de 14 px);
  - `Link` (sublinhado no hover, `command()`+clique chama `on_follow`);
  - `Custom(Element)`;
  - número alinhado à direita via `GridColumn.align`;
  - reticências e tooltip quando o texto não cabe (o `Tooltip` já existe);
  - `RowStyle` e `CellStyle` coloridos com `success`/`destructive`/`warning` em alpha, como no
    Violet (0,15 / 0,18 / 0,22).
- **Edição:**
  - duplo clique, Enter ou F2 abre um `Input` sobre a célula (retângulo da célula, em overlay);
  - Enter confirma e Esc cancela; Tab e Shift+Tab avançam com `on_edit` e reabrem a edição;
  - valor multilinha ganha botão que abre `Popover` com `TextArea`.
- **Callbacks:** `on_sort`, `on_reach_end` (dispara a 4 linhas do fim, uma vez por `row_count`),
  `on_edit`, `on_context_menu(Selection, Point)` (clique direito fora da seleção troca a seleção
  antes, como no Violet), `on_copy` e `on_follow`.
- **Helper de cópia:** `Selection::to_delimited(sep, headers, cell_fn)`, com os testes
  `copies_what_is_picked` e `copies_whole_rows` portados de `results.rs:1493-1522`.
- **Animações:**
  - retângulo da célula ativa com `animate_value::<Rect>`;
  - flash de 600 ms em linha inserida (alpha de `success` animado a partir do momento em que o
    `RowStyle` muda; o estado guarda `HashMap<row, Instant>`);
  - risco e opacidade em linha deletada;
  - seta de sort girando 180° (precisa de rotação em `tree/transform.rs`, confirmar);
  - skeleton no fim enquanto `.loading(true)`.
- **Bench:** `frame_bench` ganha `grid=1000000x50`; meta < 8 ms/quadro em release (rolagem
  contínua).

### F1.4 `TreeView` — `src/components/data/tree_view.rs` + `tree_state.rs`
- **Estado:** `TreeState { expanded: HashSet<NodeId>, selected: BTreeSet<NodeId>, anchor, focus, typeahead }`,
  com `NodeId = u64` (o app faz o hash da `NodeKey` dele).
- **Achatamento:** `flatten(roots, children, expanded, filter) -> Vec<FlatRow { id, depth, kind }>`,
  com linhas sintéticas Loading, Error(retry) e LoadMore(n).
  - Vai para `VirtualList::uniform(26px)`.
  - É recalculado só quando `expanded`, o filtro ou uma `generation: u64` do app mudam, com cache
    no estado.
- **Filtro:** casa sem diferenciar maiúsculas (`matches_filter` do Violet, `sidebar.rs:1986`),
  mantém os ancestrais e destaca o trecho com spans no texto.
- **Teclado:** a navegação pura em `tree_state` (↑↓→←, Enter, type-ahead), com testes.
- **Seleção:** simples, com Ctrl/Shift sobre a lista achatada.
- **Drag & drop:** F0.7. `draggable(|id| bool)`, `on_drop(dragged, target, DropPosition::{Before, Inside, After})`
  por terço da altura da linha, e Esc cancela.
- **Animações:**
  - chevron girando;
  - filhos com `presence` em ~150 ms; com virtualização, entram só por opacidade e deslocamento,
    porque altura animada numa lista uniforme deslocaria tudo;
  - ponto de status com `animate_loop` enquanto conecta e spring para a cor final;
  - shimmer no Loading.
- **Bench:** `frame_bench tree=100000`.

**Integração no Violet ao fim de F1:**
- trocar `src/gpui/grid.rs` (166 linhas, só leitura) pelo `DataGrid`;
- trocar as linhas feitas à mão (`src/gpui/mod.rs:716`) pelo `TreeView`;
- envolver a shell em `Splitter`.

---

## F2 — Formulários, diálogos e abas

### F2.1 `PasswordInput` — evoluir `form/password.rs`
- **Revelar:** botão `eye`/`eye-off` como sufixo; `.remask_on_blur(true)` por padrão.
- **Caps Lock:**
  - ícone e tooltip quando há foco e `mods.caps_lock` (F0.4);
  - o estado vem do último evento de tecla ou de modificador;
  - falta uma consulta inicial `hg_keyboard_caps_lock()` (Win32 `GetKeyState`, macOS
    `[NSEvent modifierFlags]`) para o caso de foco sem tecla.
- **Segurança:**
  - copiar e recortar bloqueados enquanto mascarado (já existe, `input_keys.rs:55-85`);
  - **buffer:** `TextInputState` ganha um modo `secret` que usa `zeroize::Zeroizing<String>`;
    - reserva capacidade fixa (por exemplo 256) para não realocar;
    - ao crescer, aloca o novo, copia e zera o antigo à mão;
    - `Drop` e `clear` zeram;
  - **undo:** `TextInputState` não tem undo hoje, então não há nada a desligar; um teste garante
    que continue assim;
  - **IME:** desligar por janela enquanto o campo tem foco, com
    `hg_window_set_text_input(win, HG_TEXT_INPUT_SECRET)`;
    - Win32: `ImmAssociateContextEx(hwnd, NULL, 0)` e adicionar `imm32` a `WINDOWS_LIBS`;
    - macOS: `EnableSecureEventInput`/`DisableSecureEventInput`;
    - chamado pelo runner quando o foco muda (`app/events.rs:60`);
  - **dependência nova:** `zeroize`.
- **Senha salva:** `.saved(true)` mostra o placeholder `••••••••  (salva)` sem a senha; digitar
  substitui; o botão Esquecer chama `on_forget`.
- **Força:** `.strength(|s| Strength)`, com barra de 4 segmentos e cor via `animate_value<Color>`.
- **Tremida:** `PasswordState::shake(cx)` grava um `Instant` e, enquanto ativo, a translação x usa
  um spring amortecido.

### F2.2 `Form`, `Field` e campos novos — `src/components/form/`
- `form.rs`:
  - `Form`, `FormSection` (recolhível com altura animada; aqui não há virtualização, então dá para
    medir a altura) e `Field` (rótulo em cima ou à esquerda, `required`, `description`, `error`);
  - `on_submit` com Enter em campo de uma linha;
  - `Form::focus_first_invalid(cx)` percorre os campos com `error` e chama `cx.focus`.
- **`NumberInput`:**
  - parse e clamp puros, testados;
  - ↑↓ e Shift×10; roda do mouse só com foco; botões +/−; texto inválido reverte no blur.
- **`Combobox`:** `Select` + `Input` de busca no topo do painel, com filtro feito pelo app (como o
  `Command`), itens com ícone e descrição, e `.create(|q| label)`. O estado reaproveita `SelectState`.
- **`SegmentedControl`:** o indicador é um `Rect` animado com spring, a partir dos `bounds` das
  opções (`track_bounds`).
- **`FileField`:** `Input` + "Procurar…" (callback). Aceita drop de arquivo do SO depois de F3.
- **`KeyValueList`:** linhas de dois `Input` com adicionar, remover e reordenar por arraste (F0.7).
- **`Callout`:** variantes info, aviso, erro e sucesso, com ícone e ação opcional. Vai em `basic/`.

### F2.3 `Dialog`
- **Pilha:** o Esc já fecha só o overlay do topo (`dismiss_top`); o foco preso e devolvido vem de
  F0.6. Falta testar dois diálogos empilhados.
- **Estrutura:**
  - `.size(DialogSize::{Sm, Md, Lg, Xl, Full})`;
  - cabeçalho e rodapé fixos com corpo em `scroll` e `max_h` da viewport;
  - `.busy(bool)` desabilita os botões e põe spinner no primário.
- **`ConfirmDialog`:** título, texto, botão destrutivo e `dont_ask_again: Option<bool>`.
- **Animação:** backdrop com fade (já existe) e conteúdo com escala 0,95 → 1 em spring.

### F2.4 `DocumentTabs` — `src/components/nav/document_tabs.rs` + `doc_tabs_state.rs`
- **Estado:** `DocTabsState { order: Vec<TabId>, active, pinned, renaming: Option<(TabId, TextInputState)>, drag }`,
  com os métodos puros `next`, `prev`, `close`, `close_others`, `close_right`, `select_index(n)` e
  `move_tab(from, to)`, que são o foco dos testes.
- **Aba:** fechar (no hover e na ativa), clique do meio fecha (`on_mouse_down` Middle), ponto de
  "não salvo", ícone e spinner; duplo clique renomeia.
- **Overflow:** `ScrollX` com setas e botão "todas as abas", que abre um `Combobox` com busca.
- **Menu:** `ContextMenu` (F1.2).
- **Reordenar:** F0.7; as vizinhas abrem espaço com spring no `x`.
- **Animações:** largura nasce de 0 na aba nova e colapsa na fechada (`presence` + largura
  interpolada); o indicador da ativa desliza com `Rect` animado.

---

## F3 — Plataforma (core C + app)

Cada item toca `hgui.h`, Win32 e macOS, o wrapper em `gfx/*.rs` e o cx (`app/events.rs` /
`cx/*`). As bindings saem do bindgen sozinhas (`build/bindings.rs:36-45`).

| Item | C | Win32 | macOS | Rust |
|---|---|---|---|---|
| Tema do sistema | `hg_system_dark()` + `HG_EVENT_APPEARANCE` | registro `AppsUseLightTheme` + `WM_SETTINGCHANGE "ImmersiveColorSet"` | `viewDidChangeEffectiveAppearance` no HGView | `cx.system_dark()`, `Event::Appearance`; cross-fade do tema com `animate_value<Color>` em cada token (helper `Theme::lerp`) |
| reduce motion do SO | `hg_system_reduce_motion()` | `SPI_GETCLIENTAREAANIMATION` | `accessibilityDisplayShouldReduceMotion` | alimenta F0.5; o código do desktop (`desktop/motion.rs`) migra para cá |
| Drop de arquivos | `HG_EVENT_FILE_DROP/HOVER/LEAVE` + `hg_window_dropped_path(win, i, buf, cap, &len)`, buffer em `struct hg_window` | `DragAcceptFiles` (também em `recreate_hwnd`), `WM_DROPFILES`; hover exige `IDropTarget` com `ole32` | `registerForDraggedTypes:FileURL`, `draggingEntered/Updated/Exited`, `performDragOperation` | `Event::FileDrop { paths, point }`, `.on_file_drop` no elemento sob o ponto e destaque via `cx.file_drag()` |
| Clipboard rico | `hg_clipboard_set(items, n)` / `hg_clipboard_get(fmt, …)` | uma `OpenClipboard` com vários `SetClipboardData`; HTML com o cabeçalho CF_HTML | `setString:forType:` String/HTML/TabularText | `ClipboardItem::text().html().tsv()` e `on_copy` do grid com um helper `grid_html` |
| Ícone, app id e título | `hg_window_desc.icon_rgba/app_id`, `hg_window_set_title` | `WM_SETICON` (big e small), `SetCurrentProcessExplicitAppUserModelID`, `SetWindowTextW` | `NSApp.applicationIconImage`, `w.title` | `WindowOptions.icon/app_id`, `cx.set_title` |
| Bounds da janela | `hg_window_get/set_placement` | `WINDOWPLACEMENT` (já usado em `decor.c:194`) | `frame`/`setFrame:` + zoom | `WindowOptions.placement`, `cx.window_placement()`, `Event::Close` com chance de salvar (hoje `events.rs:14` sai direto) |
| open_url / revelar | `hg_open_url`, `hg_reveal_path` | `ShellExecuteW`, `SHOpenFolderAndSelectItems` (corrige o `explorer /select,` com vírgulas) | `NSWorkspace openURL` / `activateFileViewerSelectingURLs` | `cx.open_url`, `cx.reveal_path`; o desktop deixa de usar o crate `open` |
| Caps Lock | F0.4 + consulta inicial de F2.1 | | | |
| Modo de texto (IME) | `hg_window_set_text_input` (F2.1) | | | |

**Testes:** `higanbana-gpui-sys/tests/` com o padrão de `platform.rs`/`window.rs`. Os testes de
drop e appearance usam injeção de evento por `hgui_internal.h`.

---

## F4 — Telas secundárias (P1)

Cada um vira um plano curto. Dependências entre parênteses.

- **`IconButton`** + `Tooltip` com `Kbd` (F0.9 formata o atalho), variantes ghost e toggle. Fazer
  **primeiro em F4**, ou antecipar para o fim de F1 porque é barato.
- **`EmptyState` / `Welcome`:** cards com SVG (registry de ícones), elevação no hover e entrada
  escalonada com `.delay(i*40)`.
- **`LogView`** (F0.2):
  - `LogState` com `Vec<(Level, Range)>` sobre um `String` só, o que deixa o append barato;
  - `VirtualList::uniform` em monoespaçada;
  - segue o fim enquanto `offset == max`, com botão "↓ ir ao fim";
  - Ctrl+F reaproveita `code/find.rs`;
  - seleção de linhas com cópia.
- **`DiffView`:**
  - diff de linhas por Myers num módulo puro `diff.rs` (testes), e intra-linha por palavras;
  - modos unificado e lado a lado (dois eixos, F0.1), destaque com `Highlighter`;
  - trechos iguais recolhidos.
  - Dependência possível: o crate `similar`; avaliar contra uma implementação própria.
- **`TreeTable` / plano:**
  - `TreeView` com colunas, via `DataGrid` com uma coluna em árvore, ou componente próprio sobre
    `tree_state`;
  - barras proporcionais crescendo da esquerda;
  - flame graph com `div`s posicionadas;
  - delta colorido para comparar planos.
- **Gráficos** (`src/components/chart/`):
  - **`Sparkline`:** não há traço nem caminho no runtime (`element/mod.rs:34-49`). Opções:
    - área via `polygon` (rasterizado na CPU, com cache, então ruim para atualizar sempre);
    - linha via shader WGSL de polilinha, com pontos em `params` (até 16 `vec4` = 64 pontos;
      bastante para uma sparkline);
    - **recomendado:** shader para a linha e `polygon` para a área; deslocamento com
      `animate_value`.
  - **`BarChart`:** `div`s.
  - **`StatTile`:** número com tween e contagem rolando.
- **`ChatPanel`:**
  - `VirtualList` de altura variável com cache de altura por mensagem (só a última é re-medida no
    streaming);
  - markdown via `RichTextState::from_markdown` somente leitura;
  - blocos de código com Copiar e "Inserir no editor";
  - três pontos com `animate_loop`;
  - entrada com `TextArea`, onde Enter envia e Shift+Enter quebra linha (hoje `on_submit` é
    Ctrl+Enter: adicionar `.submit_on_enter()`).
- **`ShortcutRecorder`:** captura o próximo `KeyEvent` com modificador, mostra com `Kbd` (parser de
  F0.9), Backspace limpa e `on_conflict`.

---

## F5 — Polimento e diferenciais

- **Execução viva:** barra indeterminada (o `Progress` já existe? confirmar o modo indeterminado)
  e cronômetro com `request_redraw_in(100ms)` + `Transition::fps(10)`.
- **Status de conexão com física:** fica pronto em F1.4. A tremida é a mesma de F2.1, extraída
  para `anim::shake`.
- **Toasts com pilha física:** `Toaster` com spring no `y`, arrastar para dispensar (captura) e
  pausa no hover.
- **Caret e rolagem suaves no editor:** `CodeEditor` com `animate_value<Point>` no caret e
  `scroll_to` com easing. Opcional por setting.
- **Shaders:**
  - gradiente da tela de boas-vindas;
  - brilho no Run;
  - heatmap do plano;
  - shimmer do `Skeleton` como shader (troca o tween de opacidade atual).
  - O blur de fundo do Command e dos diálogos usa o backdrop dos shaders, com a limitação de
    margem de 64 px já documentada no README.
- **Auditoria de `reduce_motion`:** todo `animate_loop` e shader animado precisa parar com a flag
  ligada.

---

## F6 — Migração no Violet (em paralelo, ao fim de cada fase)

Fora deste repositório, mas é ela que valida as APIs. No fim de cada fase:
1. Subir a rev do `higanbana-gpui` no `Cargo.toml:89` do Violet.
2. Portar as telas que a fase destrava:
   - F1: resultados, sidebar e layout;
   - F2: `connection_form`, `vault_flow` e `tasks`;
   - F4: `plan_view`, `revisions_flow`, `health_flow`, `agent_flow`, `ai_flow` e `shortcuts`.
3. Anotar os atritos de API e corrigir antes da fase seguinte.

O kit compartilhado do Violet (`src/ui/widgets.rs`, 438 linhas: button com tons, icon_button,
text_input, field, checkbox, segmented, pill, caption, empty_state, dot, elided) é o checklist de
equivalência: cada item precisa de um par no gpui ao fim de F4.

---

## Riscos

1. **Desempenho do `DataGrid`:** seleção como `BTreeSet` (Ctrl+A), número de elementos por quadro
   e medição de texto. São mitigados pelas decisões 3 e F1.3 e pelo bench desde o primeiro commit.
2. **Scroll 2D (F0.1)** mexe em layout, hit test e roda, que são o núcleo do crate. Exige uma
   regressão completa da galeria e dos testes de scroll.
3. **Modificadores (F0.4)** podem quebrar atalhos no macOS. A transição pela decisão 1 evita isso.
4. **IME e secure input no macOS:** `EnableSecureEventInput` é global ao processo e precisa ser
   pareado sempre, inclusive em pânico. Usar um guard RAII no runner.
5. **Transform com rotação e origem** (seta do sort, escala do menu a partir do canto): confirmar o
   suporte em `tree/transform.rs` no plano de F1. Se faltar, vira um item de F0.

## Estimativa grosseira

| Fase | Tamanho |
|---|---|
| F0 | 9 tarefas; o maior é o scroll 2D |
| F1 | 4 componentes; o DataGrid sozinho é metade |
| F2 | 4 itens, uns 10 componentes |
| F3 | 8 recursos × 2 plataformas |
| F4 | 9 componentes, a maioria independente (paraleliza bem) |
| F5 | polimento contínuo |

**Próximo passo:** responder às decisões 1–4 e então escrever o plano detalhado de F0
(`2026-12-xx-gpui-f0-fundacoes.md`).
