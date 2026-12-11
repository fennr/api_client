use crate::domain::{Credentials, SecretStore, Source};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// Откуда взяты учётные данные.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum CredentialOrigin {
    Keyring,
    Session,
    Config,
}

/// Состояние учётных данных, безопасное для передачи во фронтенд.
#[derive(Debug, Serialize)]
pub(crate) struct CredentialStatus {
    pub(crate) available: bool,
    pub(crate) origin: Option<CredentialOrigin>,
    pub(crate) keyring_available: bool,
    pub(crate) warning: Option<String>,
}

/// Куда сохранить учётные данные.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Storage {
    /// Только до перезапуска приложения.
    Session,
    /// В системное хранилище секретов.
    Keychain,
}

/// Результат сохранения: постоянно или только на текущую сессию.
#[derive(Debug, Serialize)]
pub(crate) struct SaveCredentialsResult {
    pub(crate) persistent: bool,
    pub(crate) warning: Option<String>,
}

/// Найденные учётные данные и их источник.
pub(crate) struct LoadedCredentials {
    pub(crate) credentials: Credentials,
    pub(crate) origin: CredentialOrigin,
}

/// Результат поиска учётных данных: сами данные для запроса и сведения
/// для статуса. Секреты наружу не сериализуются.
pub(crate) struct Resolution {
    pub(crate) credentials: Option<LoadedCredentials>,
    pub(crate) keyring_available: bool,
    pub(crate) warning: Option<String>,
}

/// Хранилище учётных данных приложения: сессия и системный keychain.
///
/// Разрешает данные в порядке сессия → keychain → YAML, поэтому введённый на
/// сессию пароль действует до перезапуска, не вытесняя сохранённый.
pub(crate) struct CredentialStore {
    keyring: Arc<dyn SecretStore>,
    session: SessionStore,
}

impl CredentialStore {
    pub(crate) fn new(keyring: Arc<dyn SecretStore>) -> Self {
        Self {
            keyring,
            session: SessionStore::default(),
        }
    }

    /// Сведения об учётных данных для интерфейса: есть ли они и откуда взяты.
    pub(crate) fn status(&self, source: &Source) -> CredentialStatus {
        let resolution = self.resolve(source);

        CredentialStatus {
            available: resolution.credentials.is_some(),
            origin: resolution.credentials.map(|loaded| loaded.origin),
            keyring_available: resolution.keyring_available,
            warning: resolution.warning,
        }
    }

    /// Ищет учётные данные в порядке: сессия, keychain, конфиг.
    pub(crate) fn resolve(&self, source: &Source) -> Resolution {
        let keyring_available = self.keyring.available();
        let mut warning = None;

        match self.session.load(&source.name) {
            Ok(Some(credentials)) => {
                return Resolution {
                    credentials: Some(LoadedCredentials {
                        credentials,
                        origin: CredentialOrigin::Session,
                    }),
                    keyring_available,
                    warning: None,
                };
            }
            Ok(None) => {}
            Err(error) => warning = Some(error),
        }

        if keyring_available {
            match self.keyring.load(&source.name) {
                Ok(Some(credentials)) => {
                    return Resolution {
                        credentials: Some(LoadedCredentials {
                            credentials,
                            origin: CredentialOrigin::Keyring,
                        }),
                        keyring_available,
                        warning: None,
                    };
                }
                Ok(None) => {}
                Err(error) => warning = Some(error),
            }
        } else {
            warning.get_or_insert_with(|| "system keychain is unavailable".to_string());
        }

        if !source.username.is_empty() && !source.password.is_empty() {
            return Resolution {
                credentials: Some(LoadedCredentials {
                    credentials: Credentials {
                        username: source.username.clone(),
                        password: source.password.clone(),
                    },
                    origin: CredentialOrigin::Config,
                }),
                keyring_available,
                warning,
            };
        }

        Resolution {
            credentials: None,
            keyring_available,
            warning,
        }
    }

    /// Сохраняет учётные данные. При недоступном keychain остаются в памяти
    /// сессии и возвращается предупреждение.
    ///
    /// Сохранение без запоминания не удаляет ранее сохранённый пароль: отказ от
    /// чекбокса означает «не запоминать этот», а не «забыть прежний».
    pub(crate) fn save(
        &self,
        source: &str,
        credentials: &Credentials,
        storage: Storage,
    ) -> Result<SaveCredentialsResult, String> {
        if storage == Storage::Session {
            self.session.save(source, credentials)?;

            return Ok(SaveCredentialsResult {
                persistent: false,
                warning: None,
            });
        }

        match self.keyring.save(source, credentials) {
            Ok(()) => {
                let _ = self.session.clear(source);
                Ok(SaveCredentialsResult {
                    persistent: true,
                    warning: None,
                })
            }
            Err(error) => {
                self.session.save(source, credentials)?;
                Ok(SaveCredentialsResult {
                    persistent: false,
                    warning: Some(format!(
                        "system keychain is unavailable ({error}); credentials are kept for this session only"
                    )),
                })
            }
        }
    }

    /// Удаляет учётные данные источника из сессии и keychain.
    ///
    /// # Errors
    ///
    /// Возвращает ошибку, если очистить хранилище не удалось.
    pub(crate) fn clear(&self, source: &str) -> Result<(), String> {
        self.session.clear(source)?;

        if self.keyring.available() {
            self.keyring.clear(source)?;
        }

        Ok(())
    }
}

/// Учётные данные, введённые в приложении на текущую сессию.
#[derive(Default)]
struct SessionStore {
    entries: Mutex<HashMap<String, Credentials>>,
}

impl SessionStore {
    /// Отравленный мьютекс означает потерянные данные сессии: такую ошибку
    /// пользователь увидит как предупреждение, а не как падение.
    fn guard(&self) -> Result<MutexGuard<'_, HashMap<String, Credentials>>, String> {
        self.entries
            .lock()
            .map_err(|_| "session credential store is poisoned".to_string())
    }
}

impl SecretStore for SessionStore {
    fn load(&self, account: &str) -> Result<Option<Credentials>, String> {
        Ok(self.guard()?.get(account).cloned())
    }

    fn save(&self, account: &str, credentials: &Credentials) -> Result<(), String> {
        self.guard()?
            .insert(account.to_string(), credentials.clone());

        Ok(())
    }

    fn clear(&self, account: &str) -> Result<(), String> {
        self.guard()?.remove(account);

        Ok(())
    }

    fn available(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    #![expect(clippy::expect_used, reason = "проверки в тестах падают осознанно")]

    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct FakeStore {
        available: bool,
        fail_save: AtomicBool,
        entries: Mutex<HashMap<String, Credentials>>,
    }

    impl FakeStore {
        fn new(available: bool) -> Self {
            Self {
                available,
                fail_save: AtomicBool::new(false),
                entries: Mutex::new(HashMap::new()),
            }
        }

        fn remember(&self, account: &str, credentials: Credentials) {
            self.entries
                .lock()
                .expect("not poisoned")
                .insert(account.to_string(), credentials);
        }
    }

    impl SecretStore for FakeStore {
        fn load(&self, account: &str) -> Result<Option<Credentials>, String> {
            Ok(self
                .entries
                .lock()
                .expect("not poisoned")
                .get(account)
                .cloned())
        }

        fn save(&self, account: &str, credentials: &Credentials) -> Result<(), String> {
            if self.fail_save.load(Ordering::SeqCst) {
                return Err("keychain is locked".to_string());
            }

            self.entries
                .lock()
                .expect("not poisoned")
                .insert(account.to_string(), credentials.clone());
            Ok(())
        }

        fn clear(&self, account: &str) -> Result<(), String> {
            self.entries.lock().expect("not poisoned").remove(account);
            Ok(())
        }

        fn available(&self) -> bool {
            self.available
        }
    }

    fn credentials(username: &str, password: &str) -> Credentials {
        Credentials {
            username: username.to_string(),
            password: password.to_string(),
        }
    }

    fn source(username: &str, password: &str) -> Source {
        Source {
            name: "Credinform".to_string(),
            base_url: "https://example.test".to_string(),
            username: username.to_string(),
            password: password.to_string(),
            endpoints: Vec::new(),
        }
    }

    fn store(available: bool) -> Arc<FakeStore> {
        Arc::new(FakeStore::new(available))
    }

    fn manager(keyring: Arc<FakeStore>) -> CredentialStore {
        CredentialStore::new(keyring)
    }

    #[test]
    fn uses_config_credentials_when_no_store_entry() {
        let manager = manager(store(true));
        let resolution = manager.resolve(&source("config-user", "config-pass"));

        let loaded = resolution.credentials.expect("config credentials");
        assert_eq!(loaded.origin, CredentialOrigin::Config);
        assert_eq!(loaded.credentials.username, "config-user");
    }

    #[test]
    fn keyring_credentials_win_over_config() {
        let keyring = store(true);
        keyring.remember("Credinform", credentials("keyring-user", "keyring-pass"));
        let manager = manager(keyring);
        let resolution = manager.resolve(&source("config-user", "config-pass"));

        let loaded = resolution.credentials.expect("keyring credentials");
        assert_eq!(loaded.origin, CredentialOrigin::Keyring);
        assert_eq!(loaded.credentials.username, "keyring-user");
    }

    #[test]
    fn session_credentials_win_over_keyring() {
        let keyring = store(true);
        keyring.remember("Credinform", credentials("keyring-user", "keyring-pass"));
        let manager = manager(keyring);

        manager
            .save(
                "Credinform",
                &credentials("session-user", "session-pass"),
                Storage::Session,
            )
            .expect("session save");

        let resolution = manager.resolve(&source("", ""));
        let loaded = resolution.credentials.expect("session credentials");
        assert_eq!(loaded.origin, CredentialOrigin::Session);
        assert_eq!(loaded.credentials.username, "session-user");
    }

    #[test]
    fn falls_back_to_session_when_keyring_save_fails() {
        let keyring = store(true);
        keyring.fail_save.store(true, Ordering::SeqCst);
        let manager = manager(keyring);

        let result = manager
            .save(
                "Credinform",
                &credentials("user", "pass"),
                Storage::Keychain,
            )
            .expect("save does not fail");

        assert!(!result.persistent);
        assert!(result.warning.is_some());

        let resolution = manager.resolve(&source("", ""));
        let loaded = resolution.credentials.expect("session fallback");
        assert_eq!(loaded.origin, CredentialOrigin::Session);
    }

    #[test]
    fn clear_removes_credentials_from_both_stores() {
        let keyring = store(true);
        keyring.remember("Credinform", credentials("keyring-user", "keyring-pass"));
        let store_manager = manager(keyring.clone());
        store_manager
            .save(
                "Credinform",
                &credentials("session-user", "session-pass"),
                Storage::Session,
            )
            .expect("session save");

        store_manager.clear("Credinform").expect("clear");

        // Следующий запуск: сессии нет, keychain пуст.
        let next_run = manager(keyring).resolve(&source("", ""));
        assert!(next_run.credentials.is_none());
    }

    #[test]
    fn status_reports_unavailable_keyring() {
        let manager = manager(store(false));
        let status = manager.status(&source("", ""));

        assert!(!status.keyring_available);
        assert!(!status.available);
        assert_eq!(
            status.warning.as_deref(),
            Some("system keychain is unavailable")
        );
    }

    #[test]
    fn status_reports_missing_credentials() {
        let manager = manager(store(true));
        let status = manager.status(&source("", ""));

        assert!(!status.available);
        assert_eq!(status.origin, None);
    }

    #[test]
    fn session_only_save_keeps_the_stored_keychain_password() {
        let keyring = store(true);
        keyring.remember("Credinform", credentials("keyring-user", "keyring-pass"));

        let result = manager(keyring.clone())
            .save(
                "Credinform",
                &credentials("session-user", "session-pass"),
                Storage::Session,
            )
            .expect("session save");

        assert!(!result.persistent);
        assert!(result.warning.is_none());

        // Следующий запуск: сессии уже нет, сохранённый пароль должен остаться.
        let next_run = manager(keyring).resolve(&source("", ""));
        let loaded = next_run
            .credentials
            .expect("saved credentials survive the run");
        assert_eq!(loaded.origin, CredentialOrigin::Keyring);
        assert_eq!(loaded.credentials.username, "keyring-user");
    }

    #[test]
    fn status_reports_keyring_credentials() {
        let keyring = store(true);
        keyring.remember("Credinform", credentials("keyring-user", "keyring-pass"));
        let manager = manager(keyring);
        let status = manager.status(&source("", ""));

        assert!(status.available);
        assert_eq!(status.origin, Some(CredentialOrigin::Keyring));
    }
}
