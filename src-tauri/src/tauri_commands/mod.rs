// Tauri генерирует служебные bindings с префиксом `__`; pedantic-предупреждение
// относится к сгенерированному коду, а не к логике команд.
#![allow(clippy::used_underscore_binding)]

use crate::application::{
    AccessKeyCache, ApiService, CredentialManager, CredentialStatus, CredinformAuth, NoAuth,
    SaveCredentialsResult,
};
use crate::domain::{ApiConfig, Config, Credentials, Source};
use crate::infrastructure::{HttpTransport, KeyringStore};
use log::info;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::Manager;

/// Состояние приложения: менеджер учётных данных и кэш access-ключей.
pub struct AppState {
    http: HttpTransport,
    credentials: Arc<CredentialManager>,
    access_keys: Arc<AccessKeyCache>,
}

impl AppState {
    fn new() -> Self {
        Self {
            http: HttpTransport::new(),
            credentials: Arc::new(CredentialManager::new(Arc::new(KeyringStore::new()))),
            access_keys: Arc::new(AccessKeyCache::default()),
        }
    }
}

#[tauri::command]
async fn read_config(app: tauri::AppHandle) -> Result<Config, String> {
    let mut candidate_paths: Vec<PathBuf> = Vec::new();

    if let Ok(path_str) = std::env::var("API_CLIENT_CONFIG") {
        candidate_paths.push(PathBuf::from(path_str));
    }

    if let Ok(current_dir) = std::env::current_dir() {
        info!("Current working directory: {}", current_dir.display());
        candidate_paths.push(current_dir.join("config.yaml"));
        candidate_paths.push(current_dir.join("config.yml"));
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            info!("Executable directory: {}", exe_dir.display());
            candidate_paths.push(exe_dir.join("config.yaml"));
            candidate_paths.push(exe_dir.join("config.yml"));
            candidate_paths.push(exe_dir.join("resources").join("config.yaml"));
            candidate_paths.push(exe_dir.join("resources").join("config.yml"));

            if let Some(parent_dir) = exe_dir.parent() {
                candidate_paths.push(parent_dir.join("config.yaml"));
                candidate_paths.push(parent_dir.join("config.yml"));
            }
        }
    }

    if let Ok(resource_dir) = app.path().resource_dir() {
        candidate_paths.push(resource_dir.join("config.yaml"));
        candidate_paths.push(resource_dir.join("config.yml"));
    }

    if let Some(proj_dirs) = directories::ProjectDirs::from("com", "api-client", "api_client") {
        candidate_paths.push(proj_dirs.config_dir().join("config.yaml"));
        candidate_paths.push(proj_dirs.config_dir().join("config.yml"));
        candidate_paths.push(proj_dirs.preference_dir().join("config.yaml"));
        candidate_paths.push(proj_dirs.preference_dir().join("config.yml"));
        candidate_paths.push(proj_dirs.data_dir().join("config.yaml"));
        candidate_paths.push(proj_dirs.data_dir().join("config.yml"));
    }

    let checked = candidate_paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");

    let config_path = candidate_paths
        .into_iter()
        .find(|path| path.exists())
        .ok_or_else(|| format!("config.yaml not found; checked: {checked}"))?;

    info!("Loading config from {}", config_path.display());

    let config_content = fs::read_to_string(&config_path)
        .map_err(|error| format!("{}: {error}", config_path.display()))?;
    let config: Config = serde_yaml::from_str(&config_content)
        .map_err(|error| format!("{}: {error}", config_path.display()))?;

    Ok(config)
}

#[tauri::command]
async fn get_credential_status(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    source: String,
) -> Result<CredentialStatus, String> {
    let config = read_config(app).await?;
    let source_config = find_source(&config, &source)?;

    Ok(state.credentials.status(source_config))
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

    let result = state.credentials.save(
        &source,
        &Credentials {
            username: username.to_string(),
            password,
        },
        remember,
    )?;

    state.access_keys.clear();
    Ok(result)
}

#[tauri::command]
async fn clear_credentials(
    state: tauri::State<'_, AppState>,
    source: String,
) -> Result<(), String> {
    state.credentials.clear(&source)?;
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
    let config = read_config(app).await?;
    let source_config = find_source(&config, &source)?;
    let resolution = state.credentials.resolve(source_config);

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
    let mut full_api = api;
    full_api.url = format!("{}{}", source_config.base_url, full_api.url);

    service.execute(full_api).await
}

#[tauri::command]
async fn make_request(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    source: String,
    api: ApiConfig,
) -> Result<String, String> {
    let config = read_config(app).await?;
    let source_config = find_source(&config, &source)?;

    let service = ApiService::new(state.http.clone(), NoAuth);
    let mut full_api = api;
    full_api.url = format!("{}{}", source_config.base_url, full_api.url);

    service.execute(full_api).await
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
