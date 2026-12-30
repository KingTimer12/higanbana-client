//! `RowOrder`: permutação das linhas da `DataGrid` (ordenar e filtrar sem mexer nos dados).
//!
//! Coordenadas, com ou sem ordem:
//! - **tela**: tudo que é `Selection` (e `EditState::cell`), porque os blocos são retângulos
//!   do que se vê; é o que chega em `on_select`, `on_context_menu` e `on_copy`;
//! - **origem**: toda linha ou célula avulsa que a grade pede ou entrega (`cell`, `row_style`,
//!   `cell_style`, `cell_text`, `editable`, `on_edit`, `on_follow`, `flash_row`).
//!
//! `source`/`cell` levam da tela à origem e `screen`, da origem à tela.
use super::selection::CellPos;
use std::cell::OnceCell;
use std::rc::Rc;

#[derive(Debug, Default)]
struct Inner {
    order: Rc<[usize]>,
    /// Origem → tela (`usize::MAX` = fora da tela), montada na primeira consulta.
    inverse: OnceCell<Vec<usize>>,
}

/// Linha de origem de cada linha da tela. Clonar é barato (compartilha o vetor), então o app
/// guarda um e o entrega a cada render. O padrão (vazio) é a ordem natural.
///
/// Linhas da tela além do vetor valem por si mesmas: páginas que chegam depois de ordenar
/// aparecem no fim. Para filtrar, passe só as linhas que ficam e `rows` igual ao tamanho.
#[derive(Clone, Debug, Default)]
pub struct RowOrder(Rc<Inner>);

impl RowOrder {
    pub fn new(order: impl Into<Rc<[usize]>>) -> Self {
        RowOrder(Rc::new(Inner { order: order.into(), inverse: OnceCell::new() }))
    }

    /// Linha de origem mostrada na linha `screen` da tela.
    pub fn source(&self, screen: usize) -> usize {
        self.0.order.get(screen).copied().unwrap_or(screen)
    }

    /// Célula de origem mostrada na célula `screen` da tela (as colunas não mudam).
    pub fn cell(&self, screen: CellPos) -> CellPos {
        (self.source(screen.0), screen.1)
    }

    /// Linha da tela que mostra a linha `source` da origem; `None` se ela não aparece.
    pub fn screen(&self, source: usize) -> Option<usize> {
        let order = &self.0.order;
        let inverse = self.0.inverse.get_or_init(|| {
            let mut inv = vec![usize::MAX; order.iter().max().map_or(0, |m| m + 1)];
            for (screen, &source) in order.iter().enumerate() {
                inv[source] = screen;
            }
            inv
        });
        match inverse.get(source) {
            Some(&usize::MAX) | None => (source >= order.len()).then_some(source),
            Some(&s) => Some(s),
        }
    }
}

impl From<&[usize]> for RowOrder {
    fn from(o: &[usize]) -> Self {
        RowOrder::new(o)
    }
}

impl From<Vec<usize>> for RowOrder {
    fn from(o: Vec<usize>) -> Self {
        RowOrder::new(o)
    }
}

impl From<&Vec<usize>> for RowOrder {
    fn from(o: &Vec<usize>) -> Self {
        RowOrder::new(o.as_slice())
    }
}

impl From<Rc<[usize]>> for RowOrder {
    fn from(o: Rc<[usize]>) -> Self {
        RowOrder::new(o)
    }
}

impl From<&RowOrder> for RowOrder {
    fn from(o: &RowOrder) -> Self {
        o.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traduz_nos_dois_sentidos() {
        let o = RowOrder::from(vec![2, 0, 1]);
        assert_eq!([o.source(0), o.source(1), o.source(2)], [2, 0, 1]);
        assert_eq!(o.cell((0, 4)), (2, 4));
        for r in 0..5 {
            assert_eq!(o.screen(o.source(r)), Some(r), "ida e volta, até nas páginas novas");
        }
        assert_eq!(RowOrder::default().source(9), 9);
        assert_eq!(RowOrder::default().screen(9), Some(9));
    }

    #[test]
    fn filtro_deixa_linhas_fora_da_tela() {
        let o = RowOrder::from(&[5usize, 9][..]);
        assert_eq!(o.screen(9), Some(1));
        assert_eq!(o.screen(0), None);
    }
}
