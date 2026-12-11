use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Описание одного эндпоинта API.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub(crate) struct ApiConfig {
    pub(crate) name: String,
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) headers: HashMap<String, String>,
    #[serde(default)]
    pub(crate) params: HashMap<String, String>,
    #[serde(default)]
    pub(crate) body: serde_json::Value,
}

/// Источник API вместе с эндпоинтами.
///
/// Учётные данные читаются из YAML как резервный вариант, но никогда не
/// сериализуются обратно во фронтенд: он получает источник без секретов.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Source {
    pub(crate) name: String,
    pub(crate) base_url: String,
    #[serde(default, skip_serializing)]
    pub(crate) username: String,
    #[serde(default, skip_serializing)]
    pub(crate) password: String,
    #[serde(default)]
    pub(crate) endpoints: Vec<ApiConfig>,
}

/// Корневой документ конфигурации: источники API и их эндпоинты.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub(crate) struct Config {
    pub(crate) sources: Vec<Source>,
}

impl ApiConfig {
    /// Полный адрес запроса для базового адреса источника.
    ///
    /// Слэши на стыке не удваиваются, пустой путь даёт сам базовый адрес.
    pub(crate) fn absolute_url(&self, base_url: &str) -> String {
        let base = base_url.trim_end_matches('/');
        let path = self.url.trim_start_matches('/');

        if path.is_empty() {
            return base.to_string();
        }

        format!("{base}/{path}")
    }
}

/// Пара логин/пароль для авторизации у источника.
///
/// Отладочный вывод скрывает оба значения: секреты не должны попадать в логи.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Credentials {
    pub(crate) username: String,
    pub(crate) password: String,
}

/// Порт хранилища секретов: системный keychain или память процесса.
pub(crate) trait SecretStore: Send + Sync {
    fn load(&self, account: &str) -> Result<Option<Credentials>, String>;
    fn save(&self, account: &str, credentials: &Credentials) -> Result<(), String>;
    fn clear(&self, account: &str) -> Result<(), String>;
    fn available(&self) -> bool;
}

/// Логин и пароль источника для получения access-ключа.
#[derive(Serialize, Deserialize)]
pub(crate) struct AuthRequest {
    pub(crate) username: String,
    pub(crate) password: String,
}

/// Заглушка вместо секрета в отладочном выводе.
const REDACTED: &str = "<redacted>";

impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Source")
            .field("name", &self.name)
            .field("base_url", &self.base_url)
            .field("username", &REDACTED)
            .field("password", &REDACTED)
            .field("endpoints", &self.endpoints)
            .finish()
    }
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &REDACTED)
            .field("password", &REDACTED)
            .finish()
    }
}

impl std::fmt::Debug for AuthRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthRequest")
            .field("username", &REDACTED)
            .field("password", &REDACTED)
            .finish()
    }
}

/// Ответ авторизации: access-ключ и сведения о подписке.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct AuthResponse {
    #[serde(rename = "accessKey")]
    pub(crate) access_key: String,
    #[serde(default, rename = "endDateSubscription")]
    pub(crate) end_date_subscription: String,
    #[serde(default, rename = "commentRu")]
    pub(crate) comment_ru: String,
    #[serde(default, rename = "commentEn")]
    pub(crate) comment_en: String,
}

#[cfg(test)]
mod tests {
    #![expect(clippy::expect_used, reason = "проверки в тестах падают осознанно")]

    use super::*;

    #[test]
    fn example_yaml_config_parses() {
        let config: Config = serde_yaml_ng::from_str(include_str!("../../../config.example.yaml"))
            .expect("valid yaml");
        let source = config.sources.first().expect("one source");

        assert_eq!(source.name, "Credinform");
        assert!(!source.endpoints.is_empty());

        let search = source
            .endpoints
            .iter()
            .find(|endpoint| endpoint.name == "Search Company")
            .expect("Search Company endpoint");
        assert_eq!(
            search.params.get("apiVersion").map(String::as_str),
            Some("1.9")
        );
    }

    #[test]
    fn source_serialization_hides_credentials() {
        let source = Source {
            name: "Credinform".to_string(),
            base_url: "https://example.test".to_string(),
            username: "secret-user".to_string(),
            password: "secret-password".to_string(),
            endpoints: Vec::new(),
        };

        let json = serde_json::to_string(&source).expect("source serializes");

        assert!(!json.contains("secret-user"));
        assert!(!json.contains("secret-password"));
        assert!(!json.contains("username"));
    }

    fn api_with_url(url: &str) -> ApiConfig {
        ApiConfig {
            name: "Test".to_string(),
            url: url.to_string(),
            headers: HashMap::new(),
            params: HashMap::new(),
            body: serde_json::Value::Null,
        }
    }

    #[test]
    fn absolute_url_joins_base_and_path_without_double_slash() {
        let api = api_with_url("/Search/SearchCompany");
        let expected = "https://restapi.credinform.ru/api/Search/SearchCompany";

        assert_eq!(
            api.absolute_url("https://restapi.credinform.ru/api"),
            expected
        );
        assert_eq!(
            api.absolute_url("https://restapi.credinform.ru/api/"),
            expected
        );
        assert_eq!(
            api.absolute_url("https://restapi.credinform.ru/api//"),
            expected
        );
    }

    #[test]
    fn absolute_url_accepts_a_path_without_the_leading_slash() {
        let api = api_with_url("Search/SearchCompany");

        assert_eq!(
            api.absolute_url("https://restapi.credinform.ru/api"),
            "https://restapi.credinform.ru/api/Search/SearchCompany"
        );
    }

    #[test]
    fn absolute_url_keeps_the_base_address_for_an_empty_path() {
        let api = api_with_url("");

        assert_eq!(
            api.absolute_url("https://restapi.credinform.ru/api/"),
            "https://restapi.credinform.ru/api"
        );
    }

    #[test]
    fn debug_output_hides_credentials() {
        let source = Source {
            name: "Credinform".to_string(),
            base_url: "https://example.test".to_string(),
            username: "secret-user".to_string(),
            password: "secret-password".to_string(),
            endpoints: Vec::new(),
        };

        let text = format!("{source:?}");
        assert!(
            !text.contains("secret-user"),
            "source leaks username: {text}"
        );
        assert!(
            !text.contains("secret-password"),
            "source leaks password: {text}"
        );

        let credentials = Credentials {
            username: "secret-user".to_string(),
            password: "secret-password".to_string(),
        };

        let text = format!("{credentials:?}");
        assert!(
            !text.contains("secret-user"),
            "credentials leak username: {text}"
        );
        assert!(
            !text.contains("secret-password"),
            "credentials leak password: {text}"
        );

        let request = AuthRequest {
            username: "secret-user".to_string(),
            password: "secret-password".to_string(),
        };

        let text = format!("{request:?}");
        assert!(
            !text.contains("secret-user"),
            "auth request leaks username: {text}"
        );
        assert!(
            !text.contains("secret-password"),
            "auth request leaks password: {text}"
        );
    }

    #[test]
    fn api_config_defaults_allow_minimal_yaml() {
        let yaml = r"
            name: Minimal
            url: /minimal
        ";

        let api: ApiConfig = serde_yaml_ng::from_str(yaml).expect("minimal endpoint parses");

        assert!(api.headers.is_empty());
        assert!(api.params.is_empty());
        assert_eq!(api.body, serde_json::Value::Null);
    }

    #[test]
    fn auth_response_deserializes_camel_case_fields() {
        let json = r#"{
            "accessKey": "abc123",
            "endDateSubscription": "2025-01-01",
            "commentRu": "ок",
            "commentEn": "ok"
        }"#;

        let resp: AuthResponse = serde_json::from_str(json).expect("valid json");
        assert_eq!(resp.access_key, "abc123");
        assert_eq!(resp.end_date_subscription, "2025-01-01");
        assert_eq!(resp.comment_ru, "ок");
        assert_eq!(resp.comment_en, "ok");
    }

    #[test]
    fn auth_response_accepts_missing_optional_fields() {
        let resp: AuthResponse =
            serde_json::from_str(r#"{"accessKey":"abc123"}"#).expect("valid json");

        assert_eq!(resp.access_key, "abc123");
        assert_eq!(resp.comment_ru, "");
    }
}
