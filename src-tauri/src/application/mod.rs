use crate::domain::{ApiConfig, AuthRequest, AuthResponse};
use crate::infrastructure::HttpTransport;
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod credentials;

pub use credentials::{CredentialManager, CredentialStatus, SaveCredentialsResult};

const ACCESS_KEY_TTL: Duration = Duration::from_secs(600);

// `#[async_trait]` добавляет `must_use` к уже `must_use`-типу Result.
#[allow(clippy::double_must_use)]
#[async_trait]
pub trait Authorizer: Send + Sync {
    async fn fetch_access_key(&self) -> Result<Option<String>, String>;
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
        if let Some(key) = self.authorizer.fetch_access_key().await? {
            api.headers.insert("accessKey".to_string(), key);
        }

        self.http
            .post_json_value(&api.url, &api.headers, &api.params, &api.body)
            .await
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    struct StaticAuth;

    #[async_trait]
    impl Authorizer for StaticAuth {
        async fn fetch_access_key(&self) -> Result<Option<String>, String> {
            Ok(Some("secret-key".to_string()))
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
        let api = ApiConfig {
            name: "Test".to_string(),
            url: server.uri(),
            headers: HashMap::new(),
            params: HashMap::new(),
            body: json!({}),
        };

        let result = service.execute(api).await;

        assert_eq!(result.expect("request succeeds"), "ok");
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
