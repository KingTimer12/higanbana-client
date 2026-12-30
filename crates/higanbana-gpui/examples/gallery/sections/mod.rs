//! Seções da galeria: tabela com título/grupo/descrição e a moldura de cada página.
pub mod anim;
pub mod basic;
pub mod charts;
pub mod command;
pub mod data;
pub mod doc_tabs;
pub mod fields;
pub mod form;
pub mod glass;
pub mod icons;
pub mod liquid_glass;
pub mod menu;
pub mod overlay;
pub mod password;
pub mod effects;
pub mod polimento;
pub mod popover;
pub mod progress;
pub mod radio;
pub mod screens;
pub mod sidebar;
pub mod splitter;

use crate::Gallery;
use higanbana_gpui::prelude::*;

/// Uma página da galeria.
pub struct Section {
    pub group: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub build: fn(&Gallery, &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>>,
}

const fn s(group: &'static str, title: &'static str, description: &'static str, build: fn(&Gallery, &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>>) -> Section {
    Section { group, title, description, build }
}

pub const SECTIONS: &[Section] = &[
    s("Básicos", "Button", "Dispara uma ação. Seis variantes, quatro tamanhos, ícone e estado desabilitado.", basic::button),
    s("Básicos", "Badge", "Etiqueta curta para status, gênero ou contagem.", basic::badge),
    s("Básicos", "Kbd", "Atalho de teclado, como Ctrl+K.", basic::kbd),
    s("Básicos", "IconButton", "Botão só com ícone: ghost, toggle e dica com o atalho em Kbd.", screens::icon_button),
    s("Básicos", "Card", "Agrupa conteúdo relacionado com cabeçalho, corpo e rodapé.", basic::card),
    s("Básicos", "Separator", "Linha fina que divide conteúdo na horizontal ou vertical.", basic::separator),
    s("Básicos", "Skeleton", "Placeholder com brilho por shader enquanto o conteúdo carrega.", basic::skeleton),
    s("Básicos", "Texto cortado", "line_clamp: limita o texto a N linhas e termina em reticências.", basic::line_clamp),
    s("Básicos", "Formas", "polygon preenchido e imagem cover com zoom e cantos.", basic::shapes),
    s("Básicos", "Avatar", "Imagem do usuário com iniciais como alternativa.", basic::avatar),
    s("Básicos", "Ícones", "Ícones Lucide em SVG, na cor do texto, e gradientes de fundo.", icons::icons),
    s("Básicos", "Progress", "Barra de progresso em quatro alturas e o indicador girando.", progress::progress),
    s("Básicos", "VirtualList", "Lista que só constrói os itens visíveis; alturas variáveis.", basic::virtual_list),
    s("Básicos", "Carousel", "Fileira ou banner com deslize, setas e auto-avanço sem timer.", basic::carousel),
    s("Básicos", "Tag, Link, Breadcrumb, Menu, Abas", "Peças do kit usadas nas telas do acervo.", basic::kit_extras),
    s("Básicos", "EmptyState e Welcome", "Tela vazia com ícone e ações; boas-vindas com cards que entram escalonados e sobem no hover.", screens::empty_state),
    s("Básicos", "Callout", "Aviso em bloco: info, aviso, erro e sucesso, com ação opcional.", fields::callout),
    s("Formulário", "Input", "Campo de texto de uma linha, com senha, inválido e desabilitado.", form::input),
    s("Formulário", "PasswordInput", "Senha com revelar, aviso de Caps Lock, senha salva, barra de força e tremida de erro.", password::password),
    s("Formulário", "Checkbox", "Marca uma opção; aceita estado indeterminado.", form::checkbox),
    s("Formulário", "Switch", "Liga e desliga uma configuração na hora.", form::switch),
    s("Formulário", "RadioGroup", "Escolha única entre poucas opções, empilhadas ou em linha.", radio::radio),
    s("Formulário", "Slider", "Escolhe um valor num intervalo arrastando ou com as setas.", form::slider),
    s("Formulário", "Form e Field", "Rótulo em cima ou à esquerda, obrigatório, ajuda e erro; seção recolhível; Enter envia e o foco vai ao primeiro erro.", fields::form),
    s("Formulário", "NumberInput", "Número com setas, Shift×10, roda com foco e botões; texto inválido volta no blur.", fields::number),
    s("Formulário", "Combobox", "Select com busca no painel; o app filtra; itens com ícone e descrição; criar o que foi digitado.", fields::combobox),
    s("Formulário", "SegmentedControl", "Escolha única em segmentos; o indicador desliza com mola.", fields::segmented),
    s("Formulário", "FileField", "Caminho de arquivo com botão Procurar….", fields::file_field),
    s("Formulário", "ShortcutRecorder", "Grava o próximo atalho com modificador e mostra com Kbd; Backspace limpa; avisa conflitos.", screens::shortcut_recorder),
    s("Formulário", "KeyValueList", "Pares chave e valor com adicionar, remover e reordenar arrastando.", fields::key_value),
    s("Sobreposição", "Dialog", "Janela modal: tamanhos, ocupado, pilha, confirmação e corpo longo; fecha com Escape ou clique fora.", overlay::dialog_section),
    s("Sobreposição", "Tabs", "Alterna entre painéis de conteúdo relacionados.", overlay::tabs),
    s("Sobreposição", "Select", "Lista suspensa para escolher uma opção.", overlay::select),
    s("Sobreposição", "Popover", "Painel preso a um botão; fecha com Escape ou clique fora.", popover::popover),
    s("Sobreposição", "ContextMenu", "Menu no botão direito com submenus, atalhos, ✓ e ●; o DropdownMenu é o mesmo menu preso a um botão.", menu::menu),
    s("Sobreposição", "Command", "Paleta de busca com grupos e navegação por setas.", command::command),
    s("Sobreposição", "Tooltip", "Dica curta que aparece ao parar o mouse em cima.", overlay::tooltip),
    s("Sobreposição", "Toast", "Aviso temporário no canto da tela.", overlay::toast),
    s("Dados", "DataGrid", "Grade virtualizada (10 mil linhas): seleção estilo DBeaver, teclado, larguras arrastáveis, ordenação, edição inline e tons de linha.", data::data_grid),
    s("Dados", "TreeView", "Árvore virtualizada: filtro com destaque, teclado, seleção com Ctrl/Shift, arrastar e soltar, linhas de carregando, erro e carregar mais.", data::tree_view),
    s("Dados", "LogView", "Log grande em monoespaçada: segue o fim, busca com Ctrl+F e copia linhas selecionadas.", screens::log_view),
    s("Dados", "DiffView", "Diff de linhas (Myers) com palavras destacadas: unificado ou lado a lado, trechos iguais recolhidos, virtualizado.", screens::diff_view),
    s("Dados", "TreeTable", "Plano de execução (EXPLAIN) em árvore com barras de custo/tempo, flame graph e comparação colorida; virtualizado.", screens::tree_table),
    s("Dados", "ChatPanel", "Chat com o assistente: markdown somente leitura, blocos de código com Copiar e Inserir no editor, três pontos digitando, streaming seguindo o fim; virtualizado com alturas medidas.", screens::chat),
    s("Gráficos", "Sparkline", "Linha por shader WGSL e área por polygon; desliza ao chegar valor novo e decima séries longas.", charts::sparkline),
    s("Gráficos", "BarChart", "Barras com eixo de ticks redondos, negativos opcionais e valor no hover; crescem animadas.", charts::bar_chart),
    s("Gráficos", "StatTile", "Número com tween e contagem rolando estilo odômetro; delta com seta e cor da tendência.", charts::stat_tile),
    s("Layout", "Splitter", "Painéis redimensionáveis com alça arrastável; duplo clique recolhe.", splitter::splitter),
    s("Navegação", "DocumentTabs", "Abas de documento: fechar, não salvo, carregando, fixadas, renomear, menu, arrastar, transbordo com lista de todas as abas.", doc_tabs::doc_tabs),
    s("Navegação", "Sidebar", "Menu lateral com grupos; recolhe para só ícones.", sidebar::sidebar),
    s("Movimento", "Animações", "Presença, molas, repetição e cores animadas.", anim::anim),
    s("Movimento", "Polimento", "Cursor e rolagem suaves no editor, boas-vindas com gradiente animado, botão com brilho, heatmap do plano e fundo desfocado.", polimento::polimento),
    s("Movimento", "Efeitos e sinais", "Granulado, sombra interna, borda luminosa e luz do cursor; hover, entrada e laço só na pintura; valores ligados e cx.memo.", effects::effects),
    s("Movimento", "Vidro líquido", "Shader WGSL com backdrop: refração na borda, desfoque, tinta e reflexo animado.", glass::glass),
];

/// Título, descrição e os exemplos da seção ativa.
pub fn page(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Element<Gallery> {
    let sec = &SECTIONS[v.section.min(SECTIONS.len() - 1)];
    let demos = (sec.build)(v, cx);
    let theme = cx.theme();
    div()
        .flex_col()
        .gap(20.0)
        .max_w(860.0)
        .child(text(sec.group).text_size(13.0).text_color(theme.primary).font_weight(600))
        .child(text(sec.title).text_size(30.0).font_bold())
        .child(text(sec.description).text_size(16.0).text_color(theme.muted_foreground))
        .children(demos)
}

/// Caixa de exemplo no estilo da doc do shadcn: rótulo + área centralizada com borda.
pub fn preview(cx: &RenderCx<'_, Gallery>, label: &'static str, body: Element<Gallery>) -> Element<Gallery> {
    let theme = cx.theme();
    div()
        .flex_col()
        .gap(8.0)
        .flex_shrink_0()
        .child(text(label).text_size(14.0).font_weight(600))
        .child(
            div()
                .min_h(140.0)
                .p(32.0)
                .rounded(theme.radius)
                .border(1.0, theme.border)
                .items_center()
                .justify_center()
                .child(body),
        )
}

/// Linha com quebra para enfileirar variantes.
pub fn row() -> Element<Gallery> {
    div().flex_wrap().gap(12.0).items_center().justify_center()
}
