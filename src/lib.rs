//! Логика без Windows API: её можно тестировать на любой ОС.
#[cfg(windows)]
pub mod autostart;
pub mod config;
pub mod engine;
pub mod ipc;
pub mod lang;
pub mod layout;
pub mod learn;
pub mod marks;
pub mod phrase;
pub mod punct;
pub mod trainer;
pub mod update;

/// Релизная сборка получает номер от GitHub Actions.
pub const VERSION: &str = match option_env!("KEYBOARDFIX_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
