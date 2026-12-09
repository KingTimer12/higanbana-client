//! LogView: log grande e crescente em monoespaçada, que segue o fim, busca e copia linhas.
mod log_state;
mod log_view;
#[cfg(test)]
mod tests;

pub use log_state::{follows_end, LogLevel, LogFind, LogState};
pub use log_view::LogView;
