//! Ядро приложения: конфиг источников, HTTP-транспорт и системное хранилище
//! учётных данных.
//!
//! Наружу выставлен только [`run`]; остальные модули доступны внутри крейта.
#![expect(
    clippy::redundant_pub_crate,
    reason = "элементы модулей видны только внутри крейта, а `pub` на них ловит unreachable_pub"
)]

mod application;
mod domain;
mod infrastructure;
mod tauri_commands;

pub use tauri_commands::run;
