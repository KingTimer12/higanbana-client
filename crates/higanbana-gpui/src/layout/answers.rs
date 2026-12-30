//! O que cada nó já respondeu ao pai, por pergunta. Faz o papel do `taffy::Cache`, mas guarda a
//! pergunta inteira: assim dá para refazê-la depois de uma mudança e ver se a resposta é outra.
//!
//! Cada resposta de um nó tem um bit, e as respostas dos filhos anotam os bits das que as usaram.
//! Quando uma resposta do pai sai, as que só serviam a ela saem junto (`FlatTree::collect`): as
//! larguras por onde a janela já passou não ficam para ser refeitas a cada mudança.
use taffy::{AvailableSpace, LayoutInput, LayoutOutput, RequestedAxis, RunMode, Size};

/// Medidas guardadas por nó, uma por bit. Um nó no fundo de uma cadeia longa usa umas 15.
const MAX_SIZES: usize = 28;
/// O layout alterna entre dois bits: o novo é calculado enquanto o antigo ainda vale.
const LAYOUT: [u32; 2] = [1 << 30, 1 << 31];

struct Answer<T> {
    input: LayoutInput,
    value: T,
    /// Bits das respostas do pai que usaram esta.
    users: u32,
}

/// Respostas em vigor de um nó.
#[derive(Default)]
pub(super) struct Answers {
    /// Layout completo: só o último, que é o que está escrito nos filhos.
    layout: Option<Answer<LayoutOutput>>,
    layout_bit: u32,
    /// A posição é o bit.
    sizes: Vec<Option<Answer<Size<f32>>>>,
    /// Bit da resposta sendo calculada agora (0 = nenhuma): é o que os filhos anotam.
    pub asking: u32,
    /// Bits das respostas do pai que usaram uma já descartada.
    lost: u32,
}

/// As respostas antigas de um nó sujo, para comparar com as novas.
#[derive(Default)]
pub(super) struct Old {
    pub sizes: Vec<(LayoutInput, Size<f32>, u32)>,
    pub layout: Option<(LayoutInput, LayoutOutput, u32)>,
    pub lost: bool,
}

impl Answers {
    pub fn is_empty(&self) -> bool {
        self.layout.is_none() && self.sizes.is_empty()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.sizes.iter().flatten().count()
    }

    pub fn clear(&mut self) {
        self.layout = None;
        self.sizes.clear();
        self.lost = 0;
    }

    /// Resposta pronta para `input`; anota que `user` a usou.
    pub fn get(&mut self, input: &LayoutInput, user: u32) -> Option<LayoutOutput> {
        match input.run_mode {
            RunMode::PerformLayout => {
                let hit = self.layout.as_mut().filter(|a| a.input.axis == input.axis && same_question(&a.input, input))?;
                hit.users |= user;
                Some(hit.value.clone())
            }
            RunMode::ComputeSize => {
                let hit = self.sizes.iter_mut().flatten().find(|a| covers(a.input.axis, input.axis) && same_question(&a.input, input))?;
                hit.users |= user;
                Some(LayoutOutput::from_outer_size(hit.value))
            }
            RunMode::PerformHiddenLayout => None,
        }
    }

    /// Vai calcular `input`: escolhe o bit da resposta. Devolve o bit despejado, se não havia vaga.
    pub fn open(&mut self, input: &LayoutInput) -> u32 {
        if input.run_mode == RunMode::PerformLayout {
            self.asking = if self.layout_bit == LAYOUT[0] { LAYOUT[1] } else { LAYOUT[0] };
            return 0;
        }
        let free = self.sizes.iter().position(Option::is_none).or((self.sizes.len() < MAX_SIZES).then_some(self.sizes.len()));
        let at = free.unwrap_or_else(|| self.sizes.iter().position(|a| a.as_ref().is_some_and(|a| a.users == 0)).unwrap_or(0));
        self.asking = 1 << at;
        let Some(old) = self.sizes.get_mut(at).and_then(Option::take) else { return 0 };
        self.lost |= old.users;
        self.asking
    }

    /// Guarda a resposta aberta por `open`. Devolve se trocou o layout escrito nos filhos por
    /// outro, e o bit que ficou para trás.
    pub fn store(&mut self, input: &LayoutInput, output: LayoutOutput, user: u32) -> (bool, u32) {
        let bit = std::mem::take(&mut self.asking);
        match input.run_mode {
            RunMode::PerformLayout => {
                let old = self.layout.replace(Answer { input: *input, value: output, users: user });
                let old_bit = std::mem::replace(&mut self.layout_bit, bit);
                let Some(old) = old else { return (false, 0) };
                let other = old.input != *input;
                self.lost |= if other { old.users } else { 0 };
                (other, old_bit)
            }
            RunMode::ComputeSize => {
                let at = bit.trailing_zeros() as usize;
                if self.sizes.len() <= at {
                    self.sizes.resize_with(at + 1, || None);
                }
                self.sizes[at] = Some(Answer { input: *input, value: output.size, users: user });
                (false, 0)
            }
            RunMode::PerformHiddenLayout => (false, 0),
        }
    }

    /// Esquece só o layout, devolvendo o bit dele.
    pub fn drop_layout(&mut self) -> Option<u32> {
        self.lost |= self.layout.take()?.users;
        Some(self.layout_bit)
    }

    /// Esvazia, devolvendo o que havia.
    pub fn take(&mut self) -> Old {
        Old {
            sizes: self.sizes.drain(..).flatten().map(|a| (a.input, a.value, a.users)).collect(),
            layout: self.layout.take().map(|a| (a.input, a.value, a.users)),
            lost: std::mem::take(&mut self.lost) != 0,
        }
    }

    /// As respostas `bits` do pai saíram: ninguém mais usa nada por causa delas.
    pub fn release(&mut self, bits: u32) {
        self.lost &= !bits;
        self.sizes.iter_mut().flatten().for_each(|a| a.users &= !bits);
        if let Some(a) = &mut self.layout {
            a.users &= !bits;
        }
    }

    /// Solta as respostas sem uso; devolve os bits delas.
    pub fn drop_unused(&mut self) -> u32 {
        let mut bits = 0;
        for (at, a) in self.sizes.iter_mut().enumerate() {
            if a.take_if(|a| a.users == 0).is_some() {
                bits |= 1 << at;
            }
        }
        if self.layout.take_if(|a| a.users == 0).is_some() {
            bits |= self.layout_bit;
        }
        bits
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
