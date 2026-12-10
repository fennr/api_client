use crate::domain::{ApiConfig, AuthRequest, AuthResponse};
use crate::infrastructure::HttpTransport;
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod config;
mod credentials;

pub use config::load_config;
pub use credentials::{CredentialManager, CredentialStatus, SaveCredentialsResult};

const ACCESS_KEY_TTL: Duration = Duration::from_secs(600);

// `#[async_trait]` добавляет `must_use` к уже `must_use`-типу Result.
#[allow(clippy::double_must_use)]
#[async_trait]
pub trait Authorizer: Send + Sync {
    async fn fetch_access_key(&self) -> Result<Option<String>, String>;

    /// Забывает текущий ключ, чтобы следующий запрос получил новый.
    fn invalidate(&self) {}
}

pub struct NoAuth;

#[async_trait]
impl Authorizer for NoAuth {
    async fn fetch_access_key(&self) -> Result<Option<String>, String> {
        Ok(None)
    }
}

/// Кэш access-ключей, чтобы не вызывать `GetAccessKey` на каждый запрос.
#[derive(Default)]
pub struct AccessKeyCache {
    entries: Mutex<HashMap<String, CachedAccessKey>>,
}

struct CachedAccessKey {
    value: String,
    expires_at: Instant,
}

impl AccessKeyCache {
    fn remove(&self, key: &str) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.remove(key);
        }
    }

    fn get(&self, key: &str) -> Option<String> {
        let Ok(mut entries) = self.entries.lock() else {
            return None;
        };

        if entries
            .get(key)
            .is_some_and(|cached| cached.expires_at <= Instant::now())
        {
            entries.remove(key);
        }

        entries.get(key).map(|cached| cached.value.clone())
    }

    fn insert(&self, key: String, value: String) {
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };

        entries.insert(
            key,
            CachedAccessKey {
                value,
                expires_at: Instant::now() + ACCESS_KEY_TTL,
            },
        );
    }

    pub fn clear(&self) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.clear();
        }
    }
}

pub struct CredinformAuth {
    http: HttpTransport,
    base_url: String,
    username: String,
    password: String,
    cache: Arc<AccessKeyCache>,
}

impl CredinformAuth {
    pub fn new(
        http: HttpTransport,
        base_url: String,
        username: String,
        password: String,
        cache: Arc<AccessKeyCache>,
    ) -> Self {
        Self {
            http,
            base_url,
            username,
            password,
            cache,
        }
    }

    fn cache_key(&self) -> String {
        format!("{}|{}", self.base_url, self.username)
    }
}

#[async_trait]
impl Authorizer for CredinformAuth {
    async fn fetch_access_key(&self) -> Result<Option<String>, String> {
        let cache_key = self.cache_key();
        if let Some(key) = self.cache.get(&cache_key) {
            return Ok(Some(key));
        }

        let auth_url = format!(
            "{}/Authorization/GetAccessKey",
            self.base_url.trim_end_matches('/')
        );
        let auth_request = AuthRequest {
            username: self.username.clone(),
            password: self.password.clone(),
        };
        let data: AuthResponse = self
            .http
            .post_json::<_, AuthResponse>(
                &auth_url,
                &HashMap::new(),
                &HashMap::new(),
                &auth_request,
            )
            .await
            .map_err(|error| error.to_string())?;

        self.cache.insert(cache_key, data.access_key.clone());
        Ok(Some(data.access_key))
    }

    fn invalidate(&self) {
        self.cache.remove(&self.cache_key());
    }
}

pub struct ApiService<A: Authorizer> {
    http: HttpTransport,
    authorizer: A,
}

impl<A: Authorizer> ApiService<A> {
    pub fn new(http: HttpTransport, authorizer: A) -> Self {
        Self { http, authorizer }
    }

    pub async fn execute(&self, mut api: ApiConfig) -> Result<String, String> {
        let mut retried = false;

        loop {
            // Ключ приходит от авторизатора, а не из конфига: старый не должен пережить повтор.
            api.headers.remove("accessKey");
            if let Some(key) = self.authorizer.fetch_access_key().await? {
                api.headers.insert("accessKey".to_string(), key);
            }

            let outcome = self
                .http
                .post_json_value(&api.url, &api.headers, &api.params, &api.body)
                .await;

            match outcome {
                // Сервер мог отозвать ключ раньше нашего TTL: обновляем и повторяем один раз.
                Err(error) if !retried && error.is_unauthorized() => {
                    retried = true;
                    self.authorizer.invalidate();
                }
                result => return result.map_err(|error| error.to_string()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    struct StaticAuth;

    #[async_trait]
    impl Authorizer for StaticAuth {
        async fn fetch_access_key(&self) -> Result<Option<String>, String> {
            Ok(Some("secret-key".to_string()))
        }
    }

    /// Авторизатор, который отдаёт протухший ключ до первого сброса.
    struct RotatingAuth {
        key: Mutex<String>,
        invalidations: Arc<AtomicUsize>,
    }

    impl RotatingAuth {
        fn new() -> Self {
            Self {
                key: Mutex::new("stale-key".to_string()),
                invalidations: Arc::new(AtomicUsize::new(0)),
            }
        }
    }

    #[async_trait]
    impl Authorizer for RotatingAuth {
        async fn fetch_access_key(&self) -> Result<Option<String>, String> {
            let key = self.key.lock().expect("not poisoned").clone();

            Ok(Some(key))
        }

        fn invalidate(&self) {
            self.invalidations.fetch_add(1, Ordering::SeqCst);
            *self.key.lock().expect("not poisoned") = "fresh-key".to_string();
        }
    }

    fn test_api(url: &str) -> ApiConfig {
        ApiConfig {
            name: "Test".to_string(),
            url: url.to_string(),
            headers: HashMap::new(),
            params: HashMap::new(),
            body: json!({}),
        }
    }

    #[test]
    fn access_key_cache_round_trip() {
        let cache = AccessKeyCache::default();

        assert_eq!(cache.get("key"), None);
        cache.insert("key".to_string(), "value".to_string());
        assert_eq!(cache.get("key"), Some("value".to_string()));
        cache.clear();
        assert_eq!(cache.get("key"), None);
    }

    #[tokio::test]
    async fn execute_adds_access_key_header() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(header("accessKey", "secret-key"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;

        let service = ApiService::new(HttpTransport::new(), StaticAuth);

        let result = service.execute(test_api(&server.uri())).await;

        assert_eq!(result.expect("request succeeds"), "ok");
    }

    #[tokio::test]
    async fn expired_access_key_is_refreshed_after_unauthorized() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(header("accessKey", "stale-key"))
            .respond_with(ResponseTemplate::new(401))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(header("accessKey", "fresh-key"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;

        let auth = RotatingAuth::new();
        let invalidations = auth.invalidations.clone();
        let service = ApiService::new(HttpTransport::new(), auth);

        let result = service.execute(test_api(&server.uri())).await;

        assert_eq!(result.expect("retry succeeds"), "ok");
        assert_eq!(invalidations.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn repeated_unauthorized_stops_after_one_retry() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(401))
            .expect(2)
            .mount(&server)
            .await;

        let auth = RotatingAuth::new();
        let invalidations = auth.invalidations.clone();
        let service = ApiService::new(HttpTransport::new(), auth);

        let error = service
            .execute(test_api(&server.uri()))
            .await
            .expect_err("перебор повторов должен вернуть ошибку");

        assert!(error.contains("401"), "unexpected error: {error}");
        assert_eq!(invalidations.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn server_error_is_not_retried() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .expect(1)
            .mount(&server)
            .await;

        let auth = RotatingAuth::new();
        let invalidations = auth.invalidations.clone();
        let service = ApiService::new(HttpTransport::new(), auth);

        service
            .execute(test_api(&server.uri()))
            .await
            .expect_err("500 must fail");
        assert_eq!(invalidations.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn access_key_is_fetched_once_within_ttl() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/Authorization/GetAccessKey"))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(r#"{"accessKey":"cached-key"}"#),
            )
            .expect(1)
            .mount(&server)
            .await;

        let auth = CredinformAuth::new(
            HttpTransport::new(),
            server.uri(),
            "user".to_string(),
            "pass".to_string(),
            Arc::new(AccessKeyCache::default()),
        );

        let first = auth.fetch_access_key().await.expect("first key");
        let second = auth.fetch_access_key().await.expect("second key");

        assert_eq!(first, Some("cached-key".to_string()));
        assert_eq!(second, Some("cached-key".to_string()));
    }
}
