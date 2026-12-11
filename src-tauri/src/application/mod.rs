use crate::domain::{ApiConfig, AuthRequest, AuthResponse};
use crate::infrastructure::HttpTransport;
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod config;
mod credentials;

pub(crate) use config::ConfigCache;
pub(crate) use credentials::{CredentialStatus, CredentialStore, SaveCredentialsResult, Storage};

const ACCESS_KEY_TTL: Duration = Duration::from_secs(600);

/// Источник access-ключа для запросов, которым нужна авторизация.
///
/// # Errors
///
/// `fetch_access_key` возвращает ошибку, если ключ получить не удалось; причина
/// уже содержит текст, пригодный для показа пользователю.
// `allow`, а не `expect`: срабатывание линта на коде `#[async_trait]` зависит
// от версии clippy, и ожидание остаётся невыполненным на другой версии.
#[allow(
    clippy::double_must_use,
    reason = "#[async_trait] добавляет must_use поверх уже must_use-типа Result"
)]
#[async_trait]
pub(crate) trait Authorizer: Send + Sync {
    /// Возвращает ключ для заголовка `accessKey` или `None`, если источник без авторизации.
    async fn fetch_access_key(&self) -> Result<Option<String>, String>;

    /// Забывает текущий ключ, чтобы следующий запрос получил новый.
    fn invalidate(&self) {}
}

/// Источник без авторизации: ключ не нужен.
pub(crate) struct NoAuth;

#[async_trait]
impl Authorizer for NoAuth {
    async fn fetch_access_key(&self) -> Result<Option<String>, String> {
        Ok(None)
    }
}

/// Кэш access-ключей, чтобы не вызывать `GetAccessKey` на каждый запрос.
pub(crate) struct AccessKeyCache {
    entries: Mutex<HashMap<String, CachedAccessKey>>,
    fetch_lock: tokio::sync::Mutex<()>,
    ttl: Duration,
}

struct CachedAccessKey {
    value: String,
    expires_at: Instant,
}

impl Default for AccessKeyCache {
    fn default() -> Self {
        Self::with_ttl(ACCESS_KEY_TTL)
    }
}

impl AccessKeyCache {
    /// Пустой кэш со стандартным сроком жизни ключа.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Кэш с заданным сроком жизни ключа.
    pub(crate) fn with_ttl(ttl: Duration) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            fetch_lock: tokio::sync::Mutex::new(()),
            ttl,
        }
    }

    /// Захватывает право получить ключ у сервера, чтобы одновременные запросы
    /// не вызывали авторизацию дважды.
    async fn lock_fetch(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.fetch_lock.lock().await
    }

    /// Отравленный мьютекс не мешает работе: кэш не держит инвариантов между
    /// записями, поэтому данные после паники остаются пригодными.
    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<String, CachedAccessKey>> {
        self.entries.clear_poison();

        match self.entries.lock() {
            Ok(entries) => entries,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn remove(&self, key: &str) {
        self.entries().remove(key);
    }

    fn get(&self, key: &str) -> Option<String> {
        let mut entries = self.entries();
        let now = Instant::now();

        entries.retain(|_, cached| cached.expires_at > now);

        entries.get(key).map(|cached| cached.value.clone())
    }

    fn insert(&self, key: String, value: String) {
        let now = Instant::now();
        let mut entries = self.entries();

        // Просроченные записи не должны накапливаться.
        entries.retain(|_, cached| cached.expires_at > now);
        entries.insert(
            key,
            CachedAccessKey {
                value,
                expires_at: now + self.ttl,
            },
        );
    }

    /// Забывает все ключи: следующий запрос пройдёт авторизацию заново.
    pub(crate) fn clear(&self) {
        self.entries().clear();
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries().len()
    }
}

/// Авторизация Credinform: получает access-ключ по логину и паролю и кэширует его.
pub(crate) struct CredinformAuth {
    http: HttpTransport,
    base_url: String,
    username: String,
    password: String,
    cache: Arc<AccessKeyCache>,
}

impl CredinformAuth {
    /// Собирает авторизатор для источника с базовым адресом и учётными данными.
    pub(crate) const fn new(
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

        // Второй запрос ждёт первого и забирает уже полученный ключ.
        let _guard = self.cache.lock_fetch().await;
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

/// Один вызов API: транспорт плюс источник access-ключа.
pub(crate) struct ApiCall<A: Authorizer> {
    http: HttpTransport,
    authorizer: A,
}

impl<A: Authorizer> ApiCall<A> {
    pub(crate) const fn new(http: HttpTransport, authorizer: A) -> Self {
        Self { http, authorizer }
    }

    /// Отправляет запрос и возвращает тело ответа как текст.
    ///
    /// Ответ на 401 повторяется один раз с обновлённым ключом.
    ///
    /// # Errors
    ///
    /// Возвращает ошибку авторизации, сетевого сбоя, не-2xx статуса или разбора
    /// тела; текст ошибки пригоден для показа пользователю.
    pub(crate) async fn send(&self, mut api: ApiConfig) -> Result<String, String> {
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
    #![expect(clippy::expect_used, reason = "проверки в тестах падают осознанно")]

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

    #[test]
    fn cache_survives_a_panicked_holder() {
        let cache = Arc::new(AccessKeyCache::default());
        cache.insert("key".to_string(), "value".to_string());

        let panicker = Arc::clone(&cache);
        let _ = std::thread::spawn(move || {
            let _guard = panicker.entries.lock().expect("not poisoned");
            panic!("проверка отравления мьютекса");
        })
        .join();

        cache.insert("other".to_string(), "next".to_string());

        assert_eq!(cache.get("key"), Some("value".to_string()));
        assert_eq!(cache.get("other"), Some("next".to_string()));
    }

    #[test]
    fn expired_entries_are_dropped_when_new_keys_arrive() {
        let cache = AccessKeyCache::with_ttl(Duration::from_millis(1));
        cache.insert("old".to_string(), "value".to_string());
        std::thread::sleep(Duration::from_millis(5));

        cache.insert("new".to_string(), "value".to_string());

        assert_eq!(cache.len(), 1);
        assert_eq!(cache.get("old"), None);
    }

    #[tokio::test]
    async fn concurrent_requests_share_one_access_key() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/Authorization/GetAccessKey"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_millis(50))
                    .set_body_string(r#"{"accessKey":"shared-key"}"#),
            )
            .expect(1)
            .mount(&server)
            .await;

        let auth = Arc::new(CredinformAuth::new(
            HttpTransport::new(),
            server.uri(),
            "user".to_string(),
            "pass".to_string(),
            Arc::new(AccessKeyCache::default()),
        ));

        let (first, second) = tokio::join!(auth.fetch_access_key(), auth.fetch_access_key());

        assert_eq!(first.expect("first key"), Some("shared-key".to_string()));
        assert_eq!(second.expect("second key"), Some("shared-key".to_string()));
    }

    #[tokio::test]
    async fn send_adds_access_key_header() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(header("accessKey", "secret-key"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;

        let call = ApiCall::new(HttpTransport::new(), StaticAuth);

        let result = call.send(test_api(&server.uri())).await;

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
        let call = ApiCall::new(HttpTransport::new(), auth);

        let result = call.send(test_api(&server.uri())).await;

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
        let call = ApiCall::new(HttpTransport::new(), auth);

        let error = call
            .send(test_api(&server.uri()))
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
        let call = ApiCall::new(HttpTransport::new(), auth);

        call.send(test_api(&server.uri()))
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
