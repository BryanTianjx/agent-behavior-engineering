//! Request extractors.
//!
//! `OptionalJson` differs from `axum::Json` in one way: **an empty request body is
//! accepted and yields `None`** instead of being rejected.
//!
//! Why this exists: `Option<Json<T>>` does **not** make the body optional in axum 0.8.
//! Its `OptionalFromRequest` implementation still parses the body whenever the request
//! carries a `Content-Type` header, so a `POST` with `Content-Type: application/json`
//! and a zero-length body is rejected with `400` ("EOF while parsing a value").
//!
//! The `/v1/projects/{id}/validate` and `/v1/projects/{id}/contracts` endpoints are
//! documented as accepting an **optional** request body: when `canonical_ir` is not
//! supplied, the service resolves it from the stored project package. The "not supplied"
//! form must therefore be expressible on the wire — a client that omits the body
//! entirely, or sends an empty body, must not be told the request is malformed.

use axum::extract::{FromRequest, Request};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::de::DeserializeOwned;

/// Rejection type for [`OptionalJson`].
#[derive(Debug)]
pub struct OptionalJsonRejection {
    /// Human-readable reason.
    message: String,
}

impl std::fmt::Display for OptionalJsonRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for OptionalJsonRejection {}

impl IntoResponse for OptionalJsonRejection {
    fn into_response(self) -> Response {
        (
            StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!({ "error": self.message })),
        )
            .into_response()
    }
}

/// A JSON body that may be absent.
///
/// - No body at all (zero-length) → `Ok(None)`.
/// - A body that is present but not valid JSON → `Err` with `400`.
/// - A body that is present and valid JSON → `Ok(Some(value))`.
pub struct OptionalJson<T>(pub Option<T>);

impl<T, S> FromRequest<S> for OptionalJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = OptionalJsonRejection;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes = axum::body::Bytes::from_request(req, state)
            .await
            .map_err(|e| OptionalJsonRejection {
                message: format!("failed to read the request body: {e}"),
            })?;

        if bytes.is_empty() {
            return Ok(OptionalJson(None));
        }

        let value = serde_json::from_slice(&bytes).map_err(|e| OptionalJsonRejection {
            message: format!("failed to parse the request body as JSON: {e}"),
        })?;

        Ok(OptionalJson(Some(value)))
    }
}

/// Extract an optional JSON object body.
///
/// Convenience wrapper over [`OptionalJson`] for the common `serde_json::Value` case.
pub async fn optional_json<S>(
    req: Request,
    state: &S,
) -> Result<Option<serde_json::Value>, OptionalJsonRejection>
where
    S: Send + Sync,
{
    let OptionalJson(value) = OptionalJson::<serde_json::Value>::from_request(req, state).await?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request as HttpRequest;

    fn json_request(body: &'static str) -> HttpRequest<Body> {
        HttpRequest::builder()
            .method("POST")
            .uri("/")
            .header("content-type", "application/json")
            .body(Body::from(body))
            .expect("request builds")
    }

    #[tokio::test]
    async fn empty_body_is_accepted_as_none() {
        let req = json_request("");
        let value = optional_json(req, &())
            .await
            .expect("empty body is accepted");
        assert!(value.is_none());
    }

    #[tokio::test]
    async fn valid_json_body_is_parsed() {
        let req = json_request(r#"{"canonical_ir":{"id":"x"}}"#);
        let value = optional_json(req, &()).await.expect("valid body parses");
        assert_eq!(
            value.and_then(|v| v.get("canonical_ir").cloned()),
            Some(serde_json::json!({ "id": "x" }))
        );
    }

    #[tokio::test]
    async fn malformed_json_body_is_rejected() {
        let req = json_request("{not json");
        let err = optional_json(req, &())
            .await
            .expect_err("malformed body is rejected");
        assert!(err
            .message
            .contains("failed to parse the request body as JSON"));
    }
}
