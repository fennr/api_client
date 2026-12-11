// Tauri генерирует служебные bindings с префиксом `__`; pedantic-предупреждение
// относится к сгенерированному коду, а не к логике команд.
#![allow(clippy::used_underscore_binding)]

use crate::application::{
    AccessKeyCache, ApiService, ConfigCache, CredentialManager, CredentialStatus, CredinformAuth,
    NoAuth, SaveCredentialsResult, Storage,
};
use crate::domain::{ApiConfig, Config, Credentials, Source};
use crate::infrastructure::{HttpTransport, KeyringStore};
use log::info;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::Manager;

/// Состояние приложения: менеджер учётных данных и кэш access-ключей.
pub(crate) struct AppState {
    http: HttpTransport,
    config: Arc<ConfigCache>,
    credentials: Arc<CredentialManager>,
    access_keys: Arc<AccessKeyCache>,
}

impl AppState {
    fn new() -> Self {
        Self {
            http: HttpTransport::new(),
            config: Arc::new(ConfigCache::new()),
            credentials: Arc::new(CredentialManager::new(Arc::new(KeyringStore::new()))),
            access_keys: Arc::new(AccessKeyCache::new()),
        }
    }
}

/// Собирает пути, где приложение ищет конфиг, в порядке приоритета.
fn config_candidates(app: &tauri::AppHandle) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(path_str) = std::env::var("API_CLIENT_CONFIG") {
        candidates.push(PathBuf::from(path_str));
    }

    if let Ok(current_dir) = std::env::current_dir() {
        info!("Current working directory: {}", current_dir.display());
        candidates.push(current_dir.join("config.yaml"));
        candidates.push(current_dir.join("config.yml"));
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            info!("Executable directory: {}", exe_dir.display());
            candidates.push(exe_dir.join("config.yaml"));
            candidates.push(exe_dir.join("config.yml"));
            candidates.push(exe_dir.join("resources").join("config.yaml"));
            candidates.push(exe_dir.join("resources").join("config.yml"));

            if let Some(parent_dir) = exe_dir.parent() {
                candidates.push(parent_dir.join("config.yaml"));
                candidates.push(parent_dir.join("config.yml"));
            }
        }
    }

    if let Ok(resource_dir) = app.path().resource_dir() {
        candidates.push(resource_dir.join("config.yaml"));
        candidates.push(resource_dir.join("config.yml"));
    }

    if let Some(proj_dirs) = directories::ProjectDirs::from("com", "api-client", "api_client") {
        candidates.push(proj_dirs.config_dir().join("config.yaml"));
        candidates.push(proj_dirs.config_dir().join("config.yml"));
        candidates.push(proj_dirs.preference_dir().join("config.yaml"));
        candidates.push(proj_dirs.preference_dir().join("config.yml"));
        candidates.push(proj_dirs.data_dir().join("config.yaml"));
        candidates.push(proj_dirs.data_dir().join("config.yml"));
    }

    candidates
}

/// Отдаёт конфиг из кэша или с диска, не занимая воркер асинхронного рантайма.
async fn load_config_in_background(
    app: tauri::AppHandle,
    state: &AppState,
) -> Result<Arc<Config>, String> {
    let candidates = config_candidates(&app);
    let cache = state.config.clone();

    tauri::async_runtime::spawn_blocking(move || cache.load(&candidates))
        .await
        .map_err(|error| format!("config task failed: {error}"))?
}

/// Читает конфиг из первого найденного кандидата.
///
/// # Errors
///
/// Возвращает ошибку, если файл не найден, не читается или не разбирается.
#[tauri::command]
async fn read_config(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Config, String> {
    let config = load_config_in_background(app, state.inner()).await?;

    Ok((*config).clone())
}

#[tauri::command]
async fn get_credential_status(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    source: String,
) -> Result<CredentialStatus, String> {
    let config = load_config_in_background(app, state.inner()).await?;
    let source_config = find_source(&config, &source)?.clone();
    let credentials = state.credentials.clone();

    // Keychain может показать системный диалог: команда не должна ждать его на воркере.
    tauri::async_runtime::spawn_blocking(move || credentials.status(&source_config))
        .await
        .map_err(|error| format!("credential task failed: {error}"))
}

#[tauri::command]
async fn save_credentials(
    state: tauri::State<'_, AppState>,
    source: String,
    username: String,
    password: String,
    remember: bool,
) -> Result<SaveCredentialsResult, String> {
    let username = username.trim();

    if username.is_empty() || password.is_empty() {
        return Err("Username and password are required".to_string());
    }

    let credentials = Credentials {
        username: username.to_string(),
        password,
    };
    let storage = if remember {
        Storage::Keychain
    } else {
        Storage::Session
    };
    let manager = state.credentials.clone();

    let result =
        tauri::async_runtime::spawn_blocking(move || manager.save(&source, &credentials, storage))
            .await
            .map_err(|error| format!("credential task failed: {error}"))??;

    state.access_keys.clear();
    Ok(result)
}

#[tauri::command]
async fn clear_credentials(
    state: tauri::State<'_, AppState>,
    source: String,
) -> Result<(), String> {
    let manager = state.credentials.clone();

    tauri::async_runtime::spawn_blocking(move || manager.clear(&source))
        .await
        .map_err(|error| format!("credential task failed: {error}"))??;

    state.access_keys.clear();
    Ok(())
}

#[tauri::command]
async fn make_credinform_request(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    source: String,
    api: ApiConfig,
) -> Result<String, String> {
    let config = load_config_in_background(app, state.inner()).await?;
    let source_config = find_source(&config, &source)?.clone();
    let manager = state.credentials.clone();
    let resolve_target = source_config.clone();

    let resolution = tauri::async_runtime::spawn_blocking(move || manager.resolve(&resolve_target))
        .await
        .map_err(|error| format!("credential task failed: {error}"))?;

    let Some(loaded) = resolution.credentials else {
        let detail = resolution
            .warning
            .map(|warning| format!(". {warning}"))
            .unwrap_or_default();

        return Err(format!(
            "Credinform credentials are not set{detail}. Open Credentials and enter them."
        ));
    };

    info!(
        "Using {:?} credentials for source {}",
        loaded.origin, source
    );

    let http = state.http.clone();
    let auth = CredinformAuth::new(
        http.clone(),
        source_config.base_url.clone(),
        loaded.credentials.username,
        loaded.credentials.password,
        state.access_keys.clone(),
    );
    let service = ApiService::new(http, auth);

    service.execute(absolute_api(&source_config, api)).await
}

#[tauri::command]
async fn make_request(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    source: String,
    api: ApiConfig,
) -> Result<String, String> {
    let config = load_config_in_background(app, state.inner()).await?;
    let source_config = find_source(&config, &source)?;
    let service = ApiService::new(state.http.clone(), NoAuth);

    service.execute(absolute_api(source_config, api)).await
}

/// Приводит путь эндпоинта к полному адресу источника.
fn absolute_api(source: &Source, api: ApiConfig) -> ApiConfig {
    let url = api.absolute_url(&source.base_url);

    ApiConfig { url, ..api }
}

fn find_source<'a>(config: &'a Config, name: &str) -> Result<&'a Source, String> {
    config
        .sources
        .iter()
        .find(|source| source.name == name)
        .ok_or_else(|| format!("Source '{name}' not found in config"))
}

/// Запускает Tauri-приложение.
///
/// # Panics
///
/// Паникует, если не удаётся инициализировать runtime Tauri.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
// `generate_context!` собирает вложенные замыкания, которые не помещаются
// в порог nursery-lint'а; это сгенерированный код, а не ручной кадр стека.
#[allow(clippy::large_stack_frames)]
// Отказ инициализации Tauri оставляет приложение без окна: падение здесь —
// единственный осмысленный исход, оно описано в `# Panics`.
#[allow(clippy::expect_used)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::new())
        .plugin(tauri_plugin_log::Builder::default().build())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            read_config,
            make_request,
            make_credinform_request,
            get_credential_status,
            save_credentials,
            clear_credentials,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
