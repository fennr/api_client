use reqwest::Client as HttpClient;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

mod keyring_store;

pub(crate) use keyring_store::KeyringStore;

/// Причина, по которой запрос не вернул тело ответа.
#[derive(Debug)]
pub(crate) enum TransportError {
    /// Сбой транспорта: соединение, DNS, таймаут.
    Request(reqwest::Error),
    /// Сервер ответил статусом вне диапазона 2xx; тело сохранено для отчёта.
    Status {
        status: reqwest::StatusCode,
        body: String,
    },
    /// Тело ответа не разобралось в ожидаемый тип.
    Decode {
        url: String,
        source: serde_json::Error,
    },
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Request(error) => write!(f, "request failed: {error}"),
            Self::Status { status, body } => {
                const EXCERPT_LIMIT: usize = 512;

                let body = body.trim();

                if body.is_empty() {
                    return write!(f, "HTTP {status}");
                }

                if body.chars().count() > EXCERPT_LIMIT {
                    let excerpt: String = body.chars().take(EXCERPT_LIMIT).collect();

                    return write!(f, "HTTP {status}: {excerpt}…");
                }

                write!(f, "HTTP {status}: {body}")
            }
            Self::Decode { url, source } => {
                write!(f, "invalid JSON response from {url}: {source}")
            }
        }
    }
}

impl TransportError {
    /// Сервер отклонил запрос из-за авторизации, а не из-за самого запроса.
    pub(crate) fn is_unauthorized(&self) -> bool {
        matches!(self, Self::Status { status, .. } if *status == reqwest::StatusCode::UNAUTHORIZED)
    }
}

impl std::error::Error for TransportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Request(error) => Some(error),
            Self::Decode { source, .. } => Some(source),
            Self::Status { .. } => None,
        }
    }
}

/// Сколько ждём установки TCP-соединения.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Сколько ждём ответ целиком, включая тело.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// HTTP-транспорт приложения с общими таймаутами.
#[derive(Clone, Debug)]
pub(crate) struct HttpTransport {
    client: HttpClient,
}

impl Default for HttpTransport {
    #[expect(
        clippy::expect_used,
        reason = "клиент с фиксированными таймаутами не может не собраться"
    )]
    fn default() -> Self {
        let client = HttpClient::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("static HTTP client configuration is valid");

        Self { client }
    }
}

impl HttpTransport {
    /// Клиент с таймаутом соединения и общим таймаутом запроса.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn request(
        &self,
        url: &str,
        headers: &HashMap<String, String>,
        params: &HashMap<String, String>,
    ) -> reqwest::RequestBuilder {
        let mut request = self.client.request(reqwest::Method::POST, url);

        for (key, value) in headers {
            request = request.header(key, value);
        }
        for (key, value) in params {
            request = request.query(&[(key, value)]);
        }

        request
    }

    /// Отправляет POST с JSON-телом и возвращает тело ответа как текст.
    ///
    /// `null` в теле означает запрос без тела.
    ///
    /// # Errors
    ///
    /// Возвращает ошибку транспорта, не-2xx статуса или чтения тела.
    pub(crate) async fn post_json_value(
        &self,
        url: &str,
        headers: &HashMap<String, String>,
        params: &HashMap<String, String>,
        body: &Value,
    ) -> Result<String, TransportError> {
        let mut request = self.request(url, headers, params);

        if !body.is_null() {
            request = request.json(body);
        }

        self.send(request).await
    }

    /// Отправляет POST с JSON-телом и разбирает ответ в `TRes`.
    ///
    /// # Errors
    ///
    /// Возвращает ошибку транспорта, не-2xx статуса или разбора тела; для ошибки
    /// разбора в сообщении указан адрес запроса.
    pub(crate) async fn post_json<TReq, TRes>(
        &self,
        url: &str,
        headers: &HashMap<String, String>,
        params: &HashMap<String, String>,
        body: &TReq,
    ) -> Result<TRes, TransportError>
    where
        TReq: Serialize + Sync + ?Sized,
        TRes: DeserializeOwned,
    {
        let request = self.request(url, headers, params).json(body);
        let response_text = self.send(request).await?;

        serde_json::from_str(&response_text).map_err(|source| TransportError::Decode {
            url: url.to_string(),
            source,
        })
    }

    /// Отправляет запрос и отделяет успешное тело от статусной ошибки.
    async fn send(&self, request: reqwest::RequestBuilder) -> Result<String, TransportError> {
        let response = request.send().await.map_err(TransportError::Request)?;
        let status = response.status();
        let response_text = response.text().await.map_err(TransportError::Request)?;

        if !status.is_success() {
            return Err(TransportError::Status {
                status,
                body: response_text,
            });
        }

        Ok(response_text)
    }
}

#[cfg(test)]
mod tests {
    #![expect(clippy::expect_used, reason = "проверки в тестах падают осознанно")]

    use super::*;
    use serde_json::json;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn no_map() -> HashMap<String, String> {
        HashMap::new()
    }

    #[tokio::test]
    async fn returns_body_for_successful_response() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/ok"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"ok":true}"#))
            .mount(&server)
            .await;

        let transport = HttpTransport::new();
        let body = json!({"query": "test"});
        let result = transport
            .post_json_value(&format!("{}/ok", server.uri()), &no_map(), &no_map(), &body)
            .await;

        assert_eq!(result.expect("successful response"), r#"{"ok":true}"#);
    }

    #[tokio::test]
    async fn returns_status_and_body_for_error_response() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/fail"))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .mount(&server)
            .await;

        let transport = HttpTransport::new();
        let error = transport
            .post_json_value(
                &format!("{}/fail", server.uri()),
                &no_map(),
                &no_map(),
                &json!({}),
            )
            .await
            .expect_err("server error must fail")
            .to_string();

        assert!(error.contains("500"), "unexpected error: {error}");
        assert!(error.contains("boom"), "unexpected error: {error}");
    }

    #[tokio::test]
    async fn error_response_is_reported_as_a_status_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .mount(&server)
            .await;

        let transport = HttpTransport::new();
        let error = transport
            .post_json_value(&server.uri(), &no_map(), &no_map(), &json!({}))
            .await
            .expect_err("server error must fail");

        match &error {
            TransportError::Status { status, body } => {
                assert_eq!(*status, reqwest::StatusCode::INTERNAL_SERVER_ERROR);
                assert_eq!(body, "boom");
            }
            other => panic!("unexpected error: {other:?}"),
        }
        assert!(std::error::Error::source(&error).is_none());
    }

    #[tokio::test]
    async fn invalid_json_body_is_a_decode_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;

        let transport = HttpTransport::new();
        let error = transport
            .post_json::<_, Value>(&server.uri(), &no_map(), &no_map(), &json!({}))
            .await
            .expect_err("non-JSON body must fail");

        match &error {
            TransportError::Decode { url, .. } => assert_eq!(url, &server.uri()),
            other => panic!("unexpected error: {other:?}"),
        }
        assert!(std::error::Error::source(&error).is_some());
    }

    #[tokio::test]
    async fn error_body_is_truncated_to_a_short_excerpt() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(500).set_body_string("x".repeat(5000)))
            .mount(&server)
            .await;

        let transport = HttpTransport::new();
        let error = transport
            .post_json_value(&server.uri(), &no_map(), &no_map(), &json!({}))
            .await
            .expect_err("server error must fail")
            .to_string();

        assert!(error.contains("500"), "unexpected error: {error}");
        assert!(
            error.chars().count() < 600,
            "excerpt must stay short, got {} chars",
            error.chars().count()
        );
        assert!(error.ends_with('…'), "truncated body must be marked");
    }

    #[tokio::test]
    async fn empty_error_body_reports_only_the_status() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        let transport = HttpTransport::new();
        let error = transport
            .post_json_value(&server.uri(), &no_map(), &no_map(), &json!({}))
            .await
            .expect_err("server error must fail")
            .to_string();

        assert_eq!(error, "HTTP 500 Internal Server Error");
    }

    #[tokio::test]
    async fn null_body_is_not_sent() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/empty"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        let transport = HttpTransport::new();
        transport
            .post_json_value(
                &format!("{}/empty", server.uri()),
                &no_map(),
                &no_map(),
                &Value::Null,
            )
            .await
            .expect("request succeeds");

        let requests = server.received_requests().await.expect("requests recorded");
        assert_eq!(requests.len(), 1);
        assert!(requests[0].body.is_empty(), "body must be empty");
    }

    #[tokio::test]
    async fn sends_headers_and_query_parameters() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        let transport = HttpTransport::new();
        let headers = HashMap::from([("X-Test".to_string(), "yes".to_string())]);
        let params = HashMap::from([("apiVersion".to_string(), "1.9".to_string())]);

        transport
            .post_json_value(&server.uri(), &headers, &params, &json!({}))
            .await
            .expect("request succeeds");

        let requests = server.received_requests().await.expect("requests recorded");
        let request = &requests[0];
        assert_eq!(
            request
                .headers
                .get("x-test")
                .and_then(|value| value.to_str().ok()),
            Some("yes")
        );
        assert_eq!(
            request
                .url
                .query_pairs()
                .find(|(key, _)| key == "apiVersion")
                .map(|(_, value)| value.into_owned()),
            Some("1.9".to_string())
        );
    }
}
