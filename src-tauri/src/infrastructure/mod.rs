use reqwest::Client as HttpClient;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

mod keyring_store;

pub use keyring_store::KeyringStore;

#[derive(Clone, Debug)]
pub struct HttpTransport {
    client: HttpClient,
}

impl Default for HttpTransport {
    fn default() -> Self {
        let client = HttpClient::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()
            .expect("static HTTP client configuration is valid");

        Self { client }
    }
}

impl HttpTransport {
    pub fn new() -> Self {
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

    pub async fn post_json_value(
        &self,
        url: &str,
        headers: &HashMap<String, String>,
        params: &HashMap<String, String>,
        body: &Value,
    ) -> Result<String, String> {
        let mut request = self.request(url, headers, params);

        if !body.is_null() {
            request = request.json(body);
        }

        let response = request.send().await.map_err(|e| e.to_string())?;
        let status = response.status();
        let response_text = response.text().await.map_err(|e| e.to_string())?;

        if !status.is_success() {
            return Err(http_error(status, &response_text));
        }

        Ok(response_text)
    }

    pub async fn post_json<TReq, TRes>(
        &self,
        url: &str,
        headers: &HashMap<String, String>,
        params: &HashMap<String, String>,
        body: &TReq,
    ) -> Result<TRes, String>
    where
        TReq: Serialize + ?Sized,
        TRes: DeserializeOwned,
    {
        let request = self.request(url, headers, params).json(body);
        let response = request.send().await.map_err(|e| e.to_string())?;
        let status = response.status();
        let response_text = response.text().await.map_err(|e| e.to_string())?;

        if !status.is_success() {
            return Err(http_error(status, &response_text));
        }

        serde_json::from_str(&response_text)
            .map_err(|e| format!("invalid JSON response from {url}: {e}"))
    }
}

/// Формирует ошибку с HTTP-статусом и фрагментом тела ответа.
fn http_error(status: reqwest::StatusCode, body: &str) -> String {
    const BODY_LIMIT: usize = 4000;

    let body = body.trim();
    if body.is_empty() {
        return format!("HTTP {status}");
    }

    if body.chars().count() > BODY_LIMIT {
        let excerpt: String = body.chars().take(BODY_LIMIT).collect();
        return format!("HTTP {status}: {excerpt}…");
    }

    format!("HTTP {status}: {body}")
}

#[cfg(test)]
mod tests {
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
            .expect_err("server error must fail");

        assert!(error.contains("500"), "unexpected error: {error}");
        assert!(error.contains("boom"), "unexpected error: {error}");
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
