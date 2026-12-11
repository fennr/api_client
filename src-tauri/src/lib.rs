//! Ядро приложения: конфиг источников, HTTP-транспорт и системное хранилище
//! учётных данных.
//!
//! Наружу выставлен только [`run`]; остальные модули доступны внутри крейта.
// Все модули доступны только внутри крейта: наружу выставлен один `run`.
// Явный `pub(crate)` на элементах модулей — осознанный выбор, поэтому lint,
// предлагающий вернуть `pub`, отключён: такой `pub` ловит `unreachable_pub`.
#![allow(clippy::redundant_pub_crate)]

mod application;
mod domain;
mod infrastructure;
mod tauri_commands;

pub use tauri_commands::run;
