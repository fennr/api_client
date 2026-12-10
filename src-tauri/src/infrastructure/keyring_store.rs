use crate::domain::{Credentials, SecretStore};
use keyring::Entry;

const SERVICE: &str = "com.api-client.app";

/// Системное хранилище секретов: Keychain, Credential Manager или Secret Service.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct KeyringStore;

impl KeyringStore {
    pub(crate) const fn new() -> Self {
        Self
    }

    fn entry(account: &str) -> Result<Entry, String> {
        Entry::new(SERVICE, account)
            .map_err(|error| format!("cannot open system keychain: {error}"))
    }
}

impl SecretStore for KeyringStore {
    fn load(&self, account: &str) -> Result<Option<Credentials>, String> {
        let entry = Self::entry(account)?;

        match entry.get_password() {
            Ok(secret) => serde_json::from_str(&secret)
                .map(Some)
                .map_err(|error| format!("stored credentials are corrupted: {error}")),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(format!("cannot read system keychain: {error}")),
        }
    }

    fn save(&self, account: &str, credentials: &Credentials) -> Result<(), String> {
        let entry = Self::entry(account)?;
        let secret = serde_json::to_string(credentials)
            .map_err(|error| format!("cannot serialize credentials: {error}"))?;

        entry
            .set_password(&secret)
            .map_err(|error| format!("cannot write system keychain: {error}"))
    }

    fn clear(&self, account: &str) -> Result<(), String> {
        let entry = Self::entry(account)?;

        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(format!("cannot delete system keychain entry: {error}")),
        }
    }

    fn available(&self) -> bool {
        Entry::store_status().is_ok()
    }
}
