//! LogState: append barato, linhas, seguir o fim, seleção e busca.
use super::log_state::*;

fn sample() -> LogState {
    let mut s = LogState::new();
    s.push(LogLevel::Info, "servidor iniciado");
    s.push(LogLevel::Warn, "porta 80 ocupada\ntentando 8080");
    s.push(LogLevel::Error, "falha ao abrir Banco");
    s
}

#[test]
fn push_divide_em_linhas_sobre_um_texto_so() {
    let s = sample();
    assert_eq!(s.len(), 4);
    assert_eq!(s.line(0), Some((LogLevel::Info, "servidor iniciado")));
    assert_eq!(s.line(1), Some((LogLevel::Warn, "porta 80 ocupada")));
    assert_eq!(s.line(2), Some((LogLevel::Warn, "tentando 8080")));
    assert_eq!(s.line(3), Some((LogLevel::Error, "falha ao abrir Banco")));
    assert_eq!(s.line(4), None);
    assert_eq!(s.text(), "servidor iniciado\nporta 80 ocupada\ntentando 8080\nfalha ao abrir Banco");
}

#[test]
fn push_ignora_quebra_final_e_cr() {
    let mut s = LogState::new();
    s.push(LogLevel::Debug, "a\r\nb\n");
    assert_eq!(s.len(), 2);
    assert_eq!(s.line(0), Some((LogLevel::Debug, "a")));
    assert_eq!(s.line(1), Some((LogLevel::Debug, "b")));
}

#[test]
fn clear_esvazia_tudo() {
    let mut s = sample();
    s.select_line(1, false);
    s.clear();
    assert!(s.is_empty());
    assert_eq!(s.text(), "");
    assert_eq!(s.selection(), None);
}

#[test]
fn segue_o_fim_so_no_maximo() {
    assert!(follows_end(0.0, 0.0));
    assert!(follows_end(300.0, 300.0));
    assert!(follows_end(299.7, 300.0));
    assert!(!follows_end(250.0, 300.0));
}

#[test]
fn selecao_de_linhas_com_shift_e_copia() {
    let mut s = sample();
    s.select_line(2, false);
    assert_eq!(s.selection(), Some(2..=2));
    s.select_line(0, true);
    assert_eq!(s.selection(), Some(0..=2));
    assert!(s.is_selected(1));
    assert!(!s.is_selected(3));
    assert_eq!(s.selected_text(), "servidor iniciado\nporta 80 ocupada\ntentando 8080");
    s.select_all();
    assert_eq!(s.selection(), Some(0..=3));
    s.clear_selection();
    assert_eq!(s.selected_text(), "");
}

#[test]
fn busca_acha_linhas_e_anda_em_volta() {
    let mut s = sample();
    s.open_find();
    s.find.query.set_text("porta");
    assert_eq!(s.find_matches().iter().map(|m| m.0).collect::<Vec<_>>(), vec![1]);
    s.find.query.set_text("BANCO");
    assert_eq!(s.find_matches().len(), 1);
    s.find.case_sensitive = true;
    assert_eq!(s.find_matches().len(), 0);
    s.find.case_sensitive = false;
    s.find.query.set_text("a");
    let lines: Vec<usize> = s.find_matches().iter().map(|m| m.0).collect();
    assert!(lines.windows(2).all(|w| w[0] <= w[1]));
    let n = lines.len();
    assert_eq!(s.find_step(1), Some(lines[0]));
    assert_eq!(s.find_step(-1), Some(lines[n - 1]));
    assert_eq!(s.find_step(1), Some(lines[0]));
    assert_eq!(s.selection(), Some(lines[0]..=lines[0]));
}

#[test]
fn intervalo_da_busca_e_relativo_a_linha() {
    let mut s = sample();
    s.open_find();
    s.find.query.set_text("8080");
    let m = s.find_matches();
    assert_eq!(m.as_ref(), &[(2, 9..13)]);
    s.close_find();
    assert!(s.find_matches().is_empty());
}

#[test]
fn busca_nao_reusa_cache_apos_clear_com_mesmo_tamanho() {
    let mut s = LogState::new();
    s.push(LogLevel::Info, "abc");
    s.open_find();
    s.find.query.set_text("abc");
    assert_eq!(s.find_matches().len(), 1);
    s.clear();
    s.push(LogLevel::Info, "xyz");
    assert_eq!(s.text().len(), 3);
    assert!(s.find_matches().is_empty());
}
