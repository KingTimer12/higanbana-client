//! O que cada nó já respondeu ao pai, por pergunta. Faz o papel do `taffy::Cache`, mas guarda a
//! pergunta inteira: assim dá para refazê-la depois de uma mudança e ver se a resposta é outra.
use taffy::{AvailableSpace, LayoutInput, LayoutOutput, RequestedAxis, RunMode, Size};

/// Medidas guardadas por nó. O taffy usa 9; numa cadeia funda uma folha recebe um pouco mais
/// que isso, e perder uma obriga o pai a refazer a conta dele.
const MAX_SIZES: usize = 16;

struct Sized {
    input: LayoutInput,
    size: Size<f32>,
    /// Usada desde o último `begin_use`.
    used: bool,
}

/// Respostas em vigor de um nó.
#[derive(Default)]
pub(super) struct Answers {
    /// Layout completo: só o último, que é o que está escrito nos filhos.
    layout: Option<(LayoutInput, LayoutOutput)>,
    sizes: Vec<Sized>,
    next: u8,
    /// Uma resposta foi descartada e o pai pode ter se baseado nela.
    lost: bool,
}

/// As respostas antigas de um nó sujo, para comparar com as novas.
#[derive(Default)]
pub(super) struct Old {
    pub sizes: Vec<(LayoutInput, Size<f32>)>,
    pub layout: Option<(LayoutInput, LayoutOutput)>,
    pub lost: bool,
}

impl Answers {
    pub fn is_empty(&self) -> bool {
        self.layout.is_none() && self.sizes.is_empty()
    }

    pub fn clear(&mut self) {
        self.layout = None;
        self.sizes.clear();
        self.next = 0;
        self.lost = false;
    }

    pub fn get(&mut self, input: &LayoutInput) -> Option<LayoutOutput> {
        match input.run_mode {
            RunMode::PerformLayout => {
                self.layout.as_ref().filter(|(i, _)| i.axis == input.axis && same_question(i, input)).map(|(_, o)| o.clone())
            }
            RunMode::ComputeSize => {
                let hit = self.sizes.iter_mut().find(|s| covers(s.input.axis, input.axis) && same_question(&s.input, input))?;
                hit.used = true;
                Some(LayoutOutput::from_outer_size(hit.size))
            }
            RunMode::PerformHiddenLayout => None,
        }
    }

    /// Devolve `true` se trocou o layout escrito nos filhos por outro.
    pub fn store(&mut self, input: &LayoutInput, output: LayoutOutput) -> bool {
        let mut replaced = false;
        match input.run_mode {
            RunMode::PerformLayout => {
                replaced = self.layout.as_ref().is_some_and(|(i, _)| i != input);
                self.lost |= replaced;
                self.layout = Some((*input, output));
            }
            RunMode::ComputeSize => {
                let new = Sized { input: *input, size: output.size, used: true };
                if self.sizes.len() < MAX_SIZES {
                    self.sizes.push(new);
                } else {
                    self.sizes[self.next as usize] = new;
                    self.next = (self.next + 1) % MAX_SIZES as u8;
                    self.lost = true;
                }
            }
            RunMode::PerformHiddenLayout => {}
        }
        replaced
    }

    /// Esquece só o layout. Devolve `false` se já não havia.
    pub fn drop_layout(&mut self) -> bool {
        self.layout.take().is_some()
    }

    /// Esvazia, devolvendo o que havia.
    pub fn take(&mut self) -> Old {
        self.next = 0;
        Old { sizes: self.sizes.drain(..).map(|s| (s.input, s.size)).collect(), layout: self.layout.take(), lost: self.lost }
    }

    /// O pai vai refazer todas as perguntas dele: o que não for usado até `end_use` já não vale.
    pub fn begin_use(&mut self) {
        self.lost = false;
        self.sizes.iter_mut().for_each(|s| s.used = false);
    }

    pub fn end_use(&mut self) {
        self.sizes.retain(|s| s.used);
        self.next = 0;
    }
}

/// Medida de um eixo só pode trazer lixo no outro.
fn covers(have: RequestedAxis, want: RequestedAxis) -> bool {
    have == RequestedAxis::Both || have == want
}

/// Como no `taffy::Cache`, com a dimensão conhecida o espaço disponível não importa. A altura do
/// pai conta sempre (lá as medidas a ignoram): custa pouco e não depende de como o taffy a usa.
fn same_question(a: &LayoutInput, b: &LayoutInput) -> bool {
    let axis = |ka: Option<f32>, kb: Option<f32>, da: bool, db: bool, sa: AvailableSpace, sb: AvailableSpace| match (ka, kb) {
        (Some(x), Some(y)) => x == y && da == db,
        (None, None) => sa == sb,
        _ => false,
    };
    let (ka, kb) = (a.known_dimensions, b.known_dimensions);
    let (da, db) = (a.known_dimensions_are_definite, b.known_dimensions_are_definite);
    a.sizing_mode == b.sizing_mode
        && a.vertical_margins_are_collapsible == b.vertical_margins_are_collapsible
        && a.parent_size == b.parent_size
        && axis(ka.width, kb.width, da.width, db.width, a.available_space.width, b.available_space.width)
        && axis(ka.height, kb.height, da.height, db.height, a.available_space.height, b.available_space.height)
}
