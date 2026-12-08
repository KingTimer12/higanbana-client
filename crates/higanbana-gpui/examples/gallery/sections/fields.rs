//! Seções da F2.2: Form/Field, NumberInput, Combobox, SegmentedControl, FileField,
//! KeyValueList e Callout. Cada uma mostra o normal, vazio, erro e desabilitado.
use super::{preview, row};
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

/// Linguagens do Combobox (o filtro é do app).
const LANGS: [(&str, &str, &str); 6] = [
    ("Rust", "code", "Sistemas, sem GC"),
    ("TypeScript", "square-code", "JavaScript com tipos"),
    ("Python", "code", "Scripts e dados"),
    ("Go", "code", "Serviços de rede"),
    ("Kotlin", "code", "JVM e Android"),
    ("SQL", "list", "Consultas"),
];

/// Estado de todas as demos desta página.
pub struct FieldsDemo {
    pub form: FormState,
    pub form_left: FormState,
    pub name: TextInputState,
    pub host: TextInputState,
    pub port: NumberState,
    pub name_err: Option<&'static str>,
    pub host_err: Option<&'static str>,
    pub advanced: bool,
    pub timeout: NumberState,
    pub submitted: u32,
    pub qty: NumberState,
    pub price: NumberState,
    pub bad: NumberState,
    pub off: NumberState,
    pub lang: ComboboxState,
    pub lang_query: String,
    pub created: Vec<String>,
    pub lang_empty: ComboboxState,
    pub seg: usize,
    pub seg_icons: usize,
    pub cert: TextInputState,
    pub cert_bad: TextInputState,
    pub cert_off: TextInputState,
    pub env: KeyValueState,
    pub env_empty: KeyValueState,
}

impl FieldsDemo {
    pub fn new() -> Self {
        Self {
            form: FormState::new(),
            form_left: FormState::new(),
            name: TextInputState::default(),
            host: TextInputState::with_text("localhost"),
            port: NumberState::new(5432.0),
            name_err: None,
            host_err: None,
            advanced: false,
            timeout: NumberState::new(30.0),
            submitted: 0,
            qty: NumberState::new(3.0),
            price: NumberState::new(19.9),
            bad: NumberState::new(150.0),
            off: NumberState::new(8.0),
            lang: ComboboxState::with_selected(0, "Rust"),
            lang_query: String::new(),
            created: Vec::new(),
            lang_empty: ComboboxState::new(),
            seg: 0,
            seg_icons: 1,
            cert: TextInputState::with_text("C:/certs/servidor.pem"),
            cert_bad: TextInputState::with_text("C:/nao/existe.pem"),
            cert_off: TextInputState::with_text("/etc/ssl/ca.pem"),
            env: KeyValueState::from_pairs([("DATABASE_URL", "postgres://localhost/app"), ("RUST_LOG", "info"), ("PORT", "8080")]),
            env_empty: KeyValueState::new(),
        }
    }
}

impl Default for FieldsDemo {
    fn default() -> Self {
        Self::new()
    }
}

fn labeled(label: &'static str, control: Element<Gallery>) -> Element<Gallery> {
    div().flex_col().gap(6.0).w(260.0).child(text(label).text_size(13.0).font_weight(500)).child(control)
}

/// Valida o formulário de conexão e foca o primeiro erro.
fn submit(v: &mut Gallery, cx: &mut EventCx) {
    let d = &mut v.fields;
    d.name_err = d.name.text().trim().is_empty().then_some("Dê um nome à conexão.");
    d.host_err = d.host.text().trim().is_empty().then_some("Informe o host.");
    if d.name_err.is_some() || d.host_err.is_some() {
        d.form.focus_first_invalid(cx);
    } else {
        d.submitted += 1;
        cx.notify();
    }
}

pub fn form(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.fields;
    let name = Input::new("f-nome", &d.name, |v: &mut Gallery| &mut v.fields.name).placeholder("Produção").invalid(d.name_err.is_some()).render(cx);
    let host = Input::new("f-host", &d.host, |v: &mut Gallery| &mut v.fields.host).invalid(d.host_err.is_some()).render(cx);
    let port = NumberInput::new("f-porta", &d.port, |v: &mut Gallery| &mut v.fields.port).range(1.0, 65535.0).width(160.0).render(cx);
    let timeout = NumberInput::new("f-timeout", &d.timeout, |v: &mut Gallery| &mut v.fields.timeout).range(1.0, 600.0).width(160.0).render(cx);
    let save = Button::new("f-salvar", "Salvar").on_click(|v: &mut Gallery, _, cx| submit(v, cx)).render(cx);
    let status = if d.submitted > 0 {
        Some(Callout::new(CalloutKind::Success, format!("Conexão salva ({}×).", d.submitted)).render(cx))
    } else {
        None
    };
    let advanced = FormSection::new("f-avancado", "Avançado")
        .description("Recolhível; a altura anima com mola.")
        .collapsible(d.advanced, |v: &mut Gallery, open, _| v.fields.advanced = open)
        .field(Field::new("Tempo limite (s)", timeout).control_id("f-timeout").description("Entre 1 e 600 segundos."));
    let mut f = Form::new("f-conexao", &d.form, |v: &mut Gallery| &mut v.fields.form)
        .field(Field::new("Nome", name).control_id("f-nome").required(true).description("Aparece na barra lateral.").error(d.name_err))
        .field(Field::new("Host", host).control_id("f-host").required(true).error(d.host_err))
        .field(Field::new("Porta", port).control_id("f-porta"))
        .section(advanced)
        .on_submit(submit);
    if let Some(s) = status {
        f = f.child(s);
    }
    let f = f.child(div().child(save)).render(cx);
    let left_name = Input::new("f-esq", &d.host, |v: &mut Gallery| &mut v.fields.host).render(cx);
    let left_port = NumberInput::new("f-esq-porta", &d.port, |v: &mut Gallery| &mut v.fields.port).range(1.0, 65535.0).width(160.0).disabled(true).render(cx);
    let left = Form::new("f-lado", &d.form_left, |v: &mut Gallery| &mut v.fields.form_left)
        .label_position(LabelPosition::Left)
        .label_width(120.0)
        .field(Field::new("Host", left_name).control_id("f-esq"))
        .field(Field::new("Porta", left_port).description("Desabilitado."))
        .render(cx);
    vec![
        preview(cx, "Formulário (Enter envia; vazio mostra erro e foca)", div().w(420.0).child(f)),
        preview(cx, "Rótulo à esquerda", div().w(480.0).child(left)),
    ]
}

pub fn number(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.fields;
    let qty = NumberInput::new("n-qtd", &d.qty, |v: &mut Gallery| &mut v.fields.qty).range(0.0, 99.0).render(cx);
    let price = NumberInput::new("n-preco", &d.price, |v: &mut Gallery| &mut v.fields.price).range(0.0, 1000.0).step(0.5).decimals(2).render(cx);
    let bad = NumberInput::new("n-erro", &d.bad, |v: &mut Gallery| &mut v.fields.bad).range(0.0, 200.0).invalid(true).render(cx);
    let off = NumberInput::new("n-off", &d.off, |v: &mut Gallery| &mut v.fields.off).disabled(true).render(cx);
    let muted = cx.theme().muted_foreground;
    let hint = text("Setas ↑↓ (Shift ×10), roda com foco, botões −/+. Texto inválido volta no blur.").text_size(13.0).text_color(muted);
    vec![
        preview(cx, "Inteiro e decimal", div().flex_col().gap(16.0).items_center().child(row().child(labeled("Quantidade (0–99)", qty)).child(labeled("Preço (passo 0,5)", price))).child(hint)),
        preview(cx, "Erro e desabilitado", row().child(labeled("Limite", bad)).child(labeled("Desabilitado", off))),
    ]
}

pub fn combobox(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.fields;
    let q = d.lang_query.to_lowercase();
    let created = d.created.iter().enumerate().map(|(i, l)| (LANGS.len() + i, l.as_str(), "plus", "Criada agora"));
    let all = LANGS.iter().enumerate().map(|(i, (l, ic, desc))| (i, *l, *ic, *desc)).chain(created);
    let items: Vec<ComboItem> = all
        .filter(|(_, l, _, _)| l.to_lowercase().contains(&q))
        .map(|(i, l, ic, desc)| ComboItem::new(i, l.to_owned()).icon(ic).description(desc))
        .collect();
    let lang = Combobox::new("c-lang", &d.lang, |v: &mut Gallery| &mut v.fields.lang)
        .items(items)
        .search_placeholder("Buscar linguagem...")
        .create(|q| format!("Criar \"{q}\""))
        .on_create(|v: &mut Gallery, q, cx| {
            let d = &mut v.fields;
            d.created.push(q.to_owned());
            let value = LANGS.len() + d.created.len() - 1;
            d.lang.set_selected(Some(value), q);
            cx.notify();
        })
        .on_query(|v: &mut Gallery, q, cx| {
            v.fields.lang_query = q.to_owned();
            cx.notify();
        })
        .render(cx);
    let empty = Combobox::new("c-vazio", &d.lang_empty, |v: &mut Gallery| &mut v.fields.lang_empty).placeholder("Sem opções").empty("Nada para escolher").render(cx);
    let off = Combobox::new("c-off", &d.lang, |v: &mut Gallery| &mut v.fields.lang).disabled(true).render(cx);
    let bad = Callout::<Gallery>::new(CalloutKind::Error, "Erro ao carregar a lista").description("Mostre um Callout acima do campo.").render(cx);
    vec![
        preview(cx, "Busca, ícone, descrição e criar", labeled("Linguagem", lang)),
        preview(cx, "Vazio e desabilitado", row().child(labeled("Vazio", empty)).child(labeled("Desabilitado", off))),
        preview(cx, "Erro", div().w(420.0).child(bad)),
    ]
}

pub fn segmented(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.fields;
    let text_seg = SegmentedControl::new("s-texto", d.seg)
        .items(["Dia", "Semana", "Mês", "Ano"])
        .on_change(|v: &mut Gallery, i, cx| {
            v.fields.seg = i;
            cx.notify();
        })
        .render(cx);
    let icons = SegmentedControl::new("s-icones", d.seg_icons)
        .icon_item("layout-list", "Lista")
        .icon_item("layout-grid", "Grade")
        .icon_item("columns-2", "Colunas")
        .on_change(|v: &mut Gallery, i, cx| {
            v.fields.seg_icons = i;
            cx.notify();
        })
        .render(cx);
    let full = SegmentedControl::new("s-cheio", d.seg).items(["Dia", "Semana", "Mês", "Ano"]).full_width().on_change(|v: &mut Gallery, i, cx| {
        v.fields.seg = i;
        cx.notify();
    });
    let full = full.render(cx);
    let off = SegmentedControl::<Gallery>::new("s-off", 1).items(["Sim", "Não"]).disabled(true).render(cx);
    vec![
        preview(cx, "Texto e ícones", div().flex_col().gap(16.0).items_center().child(text_seg).child(icons)),
        preview(cx, "Largura cheia", div().w(420.0).child(full)),
        preview(cx, "Desabilitado", off),
    ]
}

pub fn file_field(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.fields;
    let normal = FileField::new("ff", &d.cert, |v: &mut Gallery| &mut v.fields.cert)
        .placeholder("Nenhum arquivo")
        .on_browse(|v: &mut Gallery, cx| {
            // O crate não abre diálogo nativo (decisão 4); o app usa rfd, como o Violet.
            if let Some(path) = rfd::FileDialog::new().pick_file() {
                v.fields.cert.set_text(path.to_string_lossy().into_owned());
                cx.notify();
            }
        })
        .render(cx);
    let bad = FileField::new("ff-erro", &d.cert_bad, |v: &mut Gallery| &mut v.fields.cert_bad).invalid(true).render(cx);
    let bad = Field::new("Certificado", bad).error(Some("Arquivo não encontrado.")).render(cx);
    let off = FileField::new("ff-off", &d.cert_off, |v: &mut Gallery| &mut v.fields.cert_off).disabled(true).render(cx);
    let w = |e| div().w(460.0).child(e);
    vec![
        preview(cx, "Procurar… (o app abre o seletor) ou solte um arquivo do Explorer/Finder", w(normal)),
        preview(cx, "Erro", w(bad)),
        preview(cx, "Desabilitado", w(off)),
    ]
}

pub fn key_value(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.fields;
    let env = KeyValueList::new("kv", &d.env, |v: &mut Gallery| &mut v.fields.env).key_placeholder("VARIAVEL").render(cx);
    let empty = KeyValueList::new("kv-vazio", &d.env_empty, |v: &mut Gallery| &mut v.fields.env_empty).empty("Nenhum cabeçalho").add_label("Novo cabeçalho").render(cx);
    let off = KeyValueList::new("kv-off", &d.env, |v: &mut Gallery| &mut v.fields.env).disabled(true).render(cx);
    let w = |e| div().w(520.0).child(e);
    vec![
        preview(cx, "Variáveis (arraste pela alça para reordenar)", w(env)),
        preview(cx, "Vazio", w(empty)),
        preview(cx, "Desabilitado", w(off)),
    ]
}

pub fn callout(_: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let retry = Button::new("co-tentar", "Tentar de novo").variant(Variant::Outline).size(ComponentSize::Sm).render(cx);
    let kinds = [
        Callout::new(CalloutKind::Info, "Atualização disponível").description("A versão 2.1 traz o editor novo."),
        Callout::new(CalloutKind::Warning, "Conexão lenta").description("As consultas podem demorar."),
        Callout::new(CalloutKind::Error, "Falha ao conectar").description("Verifique host e porta.").action(retry),
        Callout::new(CalloutKind::Success, "Backup concluído"),
    ];
    let list = kinds.into_iter().map(|c| c.render(cx)).collect::<Vec<_>>();
    vec![preview(cx, "Info, aviso, erro (com ação) e sucesso", div().flex_col().gap(12.0).w(520.0).children(list))]
}
