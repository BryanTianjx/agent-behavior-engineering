//! `abe-api` integration tests: end-to-end behavior of REST routes, DTOs, and the authentication boundary.
//!
//! The tests reach the axum service started by `router()` over a real TCP connection (no extra test dependencies),
//! thus covering the whole chain: HTTP request -> route -> handler -> serialized response.
//!
//! Three categories of cases are covered:
//! - Positive: health check, project creation idempotence, valid IR passing verification;
//! - Negative: invalid project identifier, missing / invalid IR, outgoing edges from a terminal state must return 4xx and must not silently succeed;
//! - Boundary: unknown route 404, unknown job query, missing request body.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use abe_api::dto::{diagnostic_to_dto, parse_project_id, CreateProjectRequest};
use abe_api::{router, ApiState};
use axum::http::StatusCode;
use serde_json::{json, Value};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

/// Read a valid sample (a valid IR package under fixtures/valid).
fn valid_ir() -> Value {
    let path = repo_root().join("fixtures/valid/bounded-tool-agent.json");
    let raw = std::fs::read_to_string(&path).expect("valid fixture readable");
    serde_json::from_str(&raw).expect("valid fixture parses")
}

async fn spawn_server() -> SocketAddr {
    let app = router(ApiState::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

async fn spawn_server_state(state: ApiState) -> SocketAddr {
    let app = router(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

/// Send an HTTP/1.1 request and return (status code, response body).
fn http_call(addr: SocketAddr, method: &str, path: &str, body: Option<&str>) -> (u16, String) {
    let payload = body.unwrap_or("");
    let mut stream = TcpStream::connect(addr).expect("connect to test server");
    stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .expect("set read timeout");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream.write_all(request.as_bytes()).expect("write request");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read response");
    let text = String::from_utf8_lossy(&raw).to_string();

    let status = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or_else(|| panic!("malformed status line: {text}"));
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, rest)| rest.to_string())
        .unwrap_or_default();
    (status, body)
}

async fn call(
    addr: SocketAddr,
    method: &'static str,
    path: &'static str,
    body: Option<String>,
) -> (u16, String) {
    tokio::task::spawn_blocking(move || http_call(addr, method, path, body.as_deref()))
        .await
        .expect("client task joins")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn positive_health_endpoint_reports_ok() {
    let addr = spawn_server().await;
    let (status, body) = call(addr, "GET", "/health", None).await;

    assert_eq!(status, 200);
    let value: Value = serde_json::from_str(&body).expect("health body is json");
    assert_eq!(value["status"], json!("ok"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn positive_create_project_is_idempotent() {
    let addr = spawn_server().await;
    let payload = json!({"project_id": "tool-agent", "name": "Tool Agent"}).to_string();

    let (first_status, first_body) =
        call(addr, "POST", "/v1/projects", Some(payload.clone())).await;
    let (second_status, second_body) = call(addr, "POST", "/v1/projects", Some(payload)).await;

    assert_eq!(first_status, 201);
    assert_eq!(second_status, 201);
    let first: Value = serde_json::from_str(&first_body).expect("json body");
    let second: Value = serde_json::from_str(&second_body).expect("json body");
    assert_eq!(first["project_id"], json!("project:tool-agent"));
    assert_eq!(
        first, second,
        "Repeated imports must return the same project_id"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn positive_get_job_returns_real_status_after_create() {
    let addr = spawn_server().await;
    let payload = json!({"project_id": "tool-agent", "name": "Tool Agent"}).to_string();
    let (status, _body) = call(addr, "POST", "/v1/projects", Some(payload)).await;
    assert_eq!(status, 201);

    // ABE-013: the job registry returns the real status instead of the placeholder `unknown`.
    let (job_status, job_body) =
        call(addr, "GET", "/v1/jobs/job:create:project:tool-agent", None).await;
    assert_eq!(job_status, 200);
    let job: Value = serde_json::from_str(&job_body).expect("job body is json");
    assert_eq!(job["job_id"], json!("job:create:project:tool-agent"));
    assert_eq!(
        job["status"],
        json!("succeeded"),
        "Job creation must actually be recorded as succeeded: {job_body}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn positive_create_project_persists_package_when_store_configured() {
    let root = std::env::temp_dir().join(format!("abe-api-persist-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = abe_storage::FileStore::new(&root);
    let state = ApiState {
        store: Some(store.clone()),
        ..Default::default()
    };
    let addr = spawn_server_state(state).await;

    // ABE-012: when storage is configured, creating a project must actually establish the project package (manifest + IR artifact).
    let payload = json!({
        "project_id": "tool-agent",
        "name": "Tool Agent",
        "canonical_ir": {"schema_version": "0.1.0", "metadata": {"id": "tool-agent"}},
    })
    .to_string();
    let (status, body) = call(addr, "POST", "/v1/projects", Some(payload)).await;
    assert_eq!(status, 201, "Creation must succeed: {body}");

    let response: Value = serde_json::from_str(&body).expect("json body");
    let package_path = response["package_path"]
        .as_str()
        .expect("The creation response must include package_path");
    let package_file = std::path::Path::new(package_path);
    assert!(
        package_file.exists(),
        "The project package must actually be persisted to disk: {package_path}"
    );
    assert!(
        package_path.contains("tool-agent"),
        "The package path should contain the project id: {package_path}"
    );
    // The IR artifact should also be written into the package. Resolve the
    // physical directory through the same public contract the server uses, so
    // the assertion does not hard-code an NTFS-illegal path: the stable id is
    // `project:<raw>`, and `physical_project_dir_name` encodes `:` to `_` on
    // Windows (`project_tool-agent`) while leaving it unchanged on Unix.
    let ir_file = store
        .project_dir("project:tool-agent")
        .join("models/canonical-ir.json");
    assert!(
        ir_file.exists(),
        "The canonical IR artifact must be written into the package: {}",
        ir_file.display()
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn negative_create_project_rejects_illegal_identifier() {
    let addr = spawn_server().await;
    let payload = json!({"project_id": "bad id", "name": "Bad"}).to_string();

    let (status, body) = call(addr, "POST", "/v1/projects", Some(payload)).await;

    assert_eq!(
        status, 400,
        "An invalid identifier must yield 400, not a default success"
    );
    let value: Value = serde_json::from_str(&body).expect("error body is json");
    assert!(value["error"]
        .as_str()
        .expect("error message")
        .contains("invalid project id"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn positive_validate_accepts_valid_ir() {
    let addr = spawn_server().await;
    let payload = json!({"canonical_ir": valid_ir()}).to_string();

    let (status, body) = call(
        addr,
        "POST",
        "/v1/projects/tool-agent/validate",
        Some(payload),
    )
    .await;

    assert_eq!(status, 200, "Valid IR must return 200: {body}");
    let value: Value = serde_json::from_str(&body).expect("validation body is json");
    assert_eq!(value["passed"], json!(true));
    assert_eq!(value["job_id"], json!("job:validate:tool-agent"));
    assert_eq!(
        value["diagnostics"],
        Value::Null,
        "The field should be omitted when there are no diagnostics"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn negative_validate_rejects_terminal_state_outgoing_transition() {
    let addr = spawn_server().await;
    let mut ir = valid_ir();
    ir["transitions"]
        .as_array_mut()
        .expect("transitions array")
        .push(json!({
            "transition_id": "TR-999",
            "source_state": "SUCCEEDED",
            "target_state": "FAILED",
            "trigger": {"event": "illegal_restart"}
        }));
    let payload = json!({"canonical_ir": ir}).to_string();

    let (status, body) = call(
        addr,
        "POST",
        "/v1/projects/tool-agent/validate",
        Some(payload),
    )
    .await;

    assert_eq!(status, 422, "Semantic errors must return 422: {body}");
    let value: Value = serde_json::from_str(&body).expect("validation body is json");
    assert_eq!(value["passed"], json!(false));
    let diagnostics = value["diagnostics"].as_array().expect("diagnostics array");
    assert!(
        diagnostics
            .iter()
            .any(|d| d["code"] == json!("ABE-SEM-002")),
        "An outgoing edge from a terminal state must be reported (ABE-SEM-002): {diagnostics:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn negative_validate_requires_canonical_ir_and_well_formed_body() {
    let addr = spawn_server().await;

    let (status, body) = call(
        addr,
        "POST",
        "/v1/projects/tool-agent/validate",
        Some("{}".to_string()),
    )
    .await;
    assert_eq!(status, 400, "Missing canonical_ir must yield 400");
    assert!(body.contains("canonical_ir is required"), "Actual: {body}");

    let payload = json!({"canonical_ir": {"package_id": "pkg:broken"}}).to_string();
    let (status, body) = call(
        addr,
        "POST",
        "/v1/projects/tool-agent/validate",
        Some(payload),
    )
    .await;
    assert_eq!(status, 400, "Structurally incomplete IR must yield 400");
    assert!(body.contains("invalid canonical ir"), "Actual: {body}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn empty_request_body_is_treated_as_not_supplied_not_as_malformed() {
    // An empty body must reach the "canonical_ir was not supplied" path, not be rejected as
    // malformed JSON. `Option<Json<T>>` would reject it with 400 ("EOF while parsing a value")
    // because axum 0.8 still parses the body whenever a Content-Type header is present.
    let addr = spawn_server().await;

    let (status, body) = call(addr, "POST", "/v1/projects/tool-agent/validate", None).await;
    assert_eq!(
        status, 400,
        "No stored project and no body -> canonical_ir is required, not a JSON parse error: {body}"
    );
    assert!(
        body.contains("canonical_ir is required"),
        "An empty body must be read as 'not supplied', not as malformed JSON: {body}"
    );
    assert!(
        !body.contains("failed to parse the request body as JSON"),
        "An empty body must never be reported as a JSON parse failure: {body}"
    );

    let (status, body) = call(addr, "POST", "/v1/projects/tool-agent/contracts", None).await;
    assert_eq!(
        status, 400,
        "No stored project and no body -> canonical_ir is required, not a JSON parse error: {body}"
    );
    assert!(
        body.contains("canonical_ir is required"),
        "An empty body must be read as 'not supplied', not as malformed JSON: {body}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn boundary_get_job_returns_unknown_instead_of_fabricating_success() {
    let addr = spawn_server().await;

    // The job registry is implemented (ABE-013): a job that was never created no longer returns the placeholder `unknown`,
    // but explicitly returns 404 -- it neither fabricates success nor describes "not found" as "unknown status".
    let (status, body) = call(addr, "GET", "/v1/jobs/job:1", None).await;

    assert_eq!(status, 404);
    let response: serde_json::Value = serde_json::from_str(&body).expect("job response is json");
    assert!(
        response.get("error").and_then(|v| v.as_str()).is_some(),
        "404 must carry an error explanation: {body}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn boundary_unknown_route_is_404() {
    let addr = spawn_server().await;

    let (status, _body) = call(addr, "GET", "/v1/not-a-route", None).await;

    assert_eq!(status, 404);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn negative_contract_and_conformance_require_payload() {
    let addr = spawn_server().await;

    let (status, body) = call(
        addr,
        "POST",
        "/v1/projects/tool-agent/contracts",
        Some("{}".to_string()),
    )
    .await;
    assert_eq!(
        status, 400,
        "No contract must be generated when canonical_ir is missing"
    );
    assert!(body.contains("canonical_ir is required"), "Actual: {body}");

    let (status, body) = call(
        addr,
        "POST",
        "/v1/conformance/checks",
        Some("{}".to_string()),
    )
    .await;
    assert_eq!(
        status, 400,
        "Conformance must not be judged when contract is missing"
    );
    assert!(body.contains("contract is required"), "Actual: {body}");
}

#[test]
fn positive_dto_round_trip_and_project_id_parsing() {
    let request = CreateProjectRequest {
        project_id: "tool-agent".to_string(),
        name: "Tool Agent".to_string(),
        canonical_ir: None,
    };
    let json = serde_json::to_string(&request).expect("serialize request");
    assert!(
        !json.contains("canonical_ir"),
        "`None` fields must be omitted"
    );
    let restored: CreateProjectRequest = serde_json::from_str(&json).expect("deserialize request");
    assert_eq!(restored, request);

    let id = parse_project_id("tool-agent").expect("valid project id");
    assert_eq!(id.as_str(), "project:tool-agent");
    assert_eq!(id.namespace(), Some("project"));
    assert!(parse_project_id("bad id").is_err());
}

#[test]
fn negative_diagnostic_dto_preserves_code_and_refs() {
    use abe_core::Severity;
    use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};

    let diagnostic = Diagnostic::error(
        DiagnosticCode::new(DiagnosticCategory::Semantic, 2),
        "terminal state must not have outgoing transitions",
    )
    .element_ref("state:SUCCEEDED")
    .build();
    let dto = diagnostic_to_dto(&diagnostic);

    assert_eq!(dto.code, "ABE-SEM-002");
    assert_eq!(dto.severity, Severity::Error.as_str());
    assert_eq!(dto.category, "semantic");
    assert_eq!(dto.element_refs, vec!["state:SUCCEEDED".to_string()]);
    let json = serde_json::to_value(&dto).expect("serialize dto");
    assert_eq!(json["code"], json!("ABE-SEM-002"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn persistent_store_and_index_support_validate_contract_and_artifacts() {
    let root = std::env::temp_dir().join(format!("abe-api-store-flow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = abe_storage::FileStore::new(&root);
    let index = abe_storage::SqliteIndex::in_memory().expect("in-memory sqlite");
    let state = ApiState::with_store_and_index(store, index);
    let addr = spawn_server_state(state).await;

    let create_payload = json!({
        "project_id": "tool-agent",
        "name": "Tool Agent",
        "canonical_ir": valid_ir(),
    })
    .to_string();
    let (create_status, create_body) =
        call(addr, "POST", "/v1/projects", Some(create_payload)).await;
    assert_eq!(create_status, 201, "create failed: {create_body}");

    // Validate without resending canonical_ir: resolved from stored project package
    let (val_status, val_body) = call(addr, "POST", "/v1/projects/tool-agent/validate", None).await;
    assert_eq!(val_status, 200, "validate failed: {val_body}");
    let val_json: Value = serde_json::from_str(&val_body).expect("json");
    assert_eq!(val_json["passed"], json!(true));

    // Compile contract without resending canonical_ir; default enforced_features matches abe compile
    let (contract_status, contract_body) =
        call(addr, "POST", "/v1/projects/tool-agent/contracts", None).await;
    assert_eq!(contract_status, 201, "contract failed: {contract_body}");
    let contract_json: Value = serde_json::from_str(&contract_body).expect("json");
    assert_eq!(
        contract_json["contract"]["runtime_compatibility"]["enforced_features"],
        json!(["state_machine", "action_authorization", "capability_check"])
    );

    // Query indexed artifacts (manifest + canonical_ir + contract + mapping_manifest)
    let (art_status, art_body) = call(addr, "GET", "/v1/projects/tool-agent/artifacts", None).await;
    assert_eq!(art_status, 200, "artifacts query failed: {art_body}");
    let art_json: Value = serde_json::from_str(&art_body).expect("json");
    let artifacts = art_json["artifacts"].as_array().expect("artifacts array");
    assert!(
        artifacts.len() >= 4,
        "expected manifest, canonical_ir, contract, manifest_mapping in index; got {artifacts:?}"
    );
    assert!(art_json["project_digest"].as_str().is_some());

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bearer_token_protects_v1_routes_while_health_stays_open() {
    use tower::ServiceExt;

    let app = router(ApiState::default().with_bearer_token("secret-token-123"));

    // /health remains accessible without auth
    let health_req = axum::http::Request::builder()
        .method("GET")
        .uri("/health")
        .body(axum::body::Body::empty())
        .unwrap();
    let health_resp = app.clone().oneshot(health_req).await.unwrap();
    assert_eq!(health_resp.status(), StatusCode::OK);

    // /v1/projects without token -> 401
    let unauth_req = axum::http::Request::builder()
        .method("GET")
        .uri("/v1/projects")
        .body(axum::body::Body::empty())
        .unwrap();
    let unauth_resp = app.clone().oneshot(unauth_req).await.unwrap();
    assert_eq!(unauth_resp.status(), StatusCode::UNAUTHORIZED);

    // /v1/projects with wrong token -> 401
    let bad_req = axum::http::Request::builder()
        .method("GET")
        .uri("/v1/projects")
        .header("authorization", "Bearer wrong-token")
        .body(axum::body::Body::empty())
        .unwrap();
    let bad_resp = app.clone().oneshot(bad_req).await.unwrap();
    assert_eq!(bad_resp.status(), StatusCode::UNAUTHORIZED);

    // /v1/projects with valid token -> 200
    let ok_req = axum::http::Request::builder()
        .method("GET")
        .uri("/v1/projects")
        .header("authorization", "Bearer secret-token-123")
        .body(axum::body::Body::empty())
        .unwrap();
    let ok_resp = app.oneshot(ok_req).await.unwrap();
    assert_eq!(ok_resp.status(), StatusCode::OK);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn evidence_verify_endpoint_verifies_signed_envelope_and_rejects_tampering() {
    use axum::body::Body;
    use axum::http::Request;
    use ed25519_dalek::{SigningKey, VerifyingKey};
    use std::sync::Arc;
    use tower::ServiceExt;

    use abe_core::{Digest, StableId};
    use abe_evidence::verification::{TrustRing, Verifier};
    use abe_evidence::{
        sign_envelope, EvidenceEnvelope, EvidenceType, ProducerKind, VerificationStatus,
    };

    let signing = SigningKey::from_bytes(&[7u8; 32]);
    let verifying = VerifyingKey::from(&signing);
    let ring = TrustRing::parse(
        &serde_json::json!({
            "keys": [{
                "key_id": "key:test",
                "key_version": 1,
                "algorithm": "Ed25519",
                "public_key_hex": hex::encode(verifying.to_bytes()),
                "expires_at": null,
                "revoked": false,
            }]
        })
        .to_string(),
    )
    .expect("test ring parses");

    let payload = br#"{"ok":true}"#;
    let mut envelope = EvidenceEnvelope::new(
        StableId::new("ev-api").expect("evidence id"),
        EvidenceType::ExternalConfirmation,
        "external-system",
        ProducerKind::ExternalSystem,
        StableId::new("exec-api").expect("execution id"),
        "2026-12-16T00:00:00Z",
        "corr-api",
        "src://test/api",
        Digest::of_bytes(payload),
    );
    envelope.payload_media_type = "application/json".to_string();
    envelope.payload_ref = "payload-api".to_string();
    envelope.verification_status = VerificationStatus::Verified;
    sign_envelope(&mut envelope, "key:test", 1, &signing).expect("sign");

    let db_path = std::env::temp_dir().join(format!(
        "abe-api-persistent-replay-{}.db",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&db_path);
    let verifier = Verifier::new_persistent(ring, &db_path).expect("persistent replay db opens");
    let app = router(ApiState::default().with_verifier(Arc::new(verifier)));

    let body = serde_json::json!({
        "envelope": envelope,
        "payload": String::from_utf8_lossy(payload),
    })
    .to_string();
    let request = Request::builder()
        .method("POST")
        .uri("/v1/evidence/verify")
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value: Value = serde_json::from_slice(&bytes).expect("json response");
    assert_eq!(value["verified"], true);
    assert_eq!(value["trust_level"], "externally_confirmed");
    assert_eq!(value["receipt"]["verifier"], "abe-evidence/ed25519");

    let mut tampered = envelope.clone();
    tampered.producer = "evil-producer".to_string();
    let body = serde_json::json!({ "envelope": tampered }).to_string();
    let request = Request::builder()
        .method("POST")
        .uri("/v1/evidence/verify")
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value: Value = serde_json::from_slice(&bytes).expect("json response");
    assert_eq!(value["verified"], false);
    assert_eq!(value["code"], "invalid_signature");
}

/// P1-7: persistent ReplayGuard survives Verifier drop / service restart.
/// The same envelope must not be accepted twice, even across a new Verifier
/// instance bound to the same SQLite database.
#[test]
fn persistent_replay_guard_rejects_replay_after_restart() {
    use abe_core::{Digest, StableId};
    use abe_evidence::verification::{TrustRing, VerificationError, Verifier};
    use abe_evidence::{
        sign_envelope, EvidenceEnvelope, EvidenceType, ProducerKind, VerificationStatus,
    };
    use ed25519_dalek::{SigningKey, VerifyingKey};

    let make_ring = || -> TrustRing {
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let verifying = VerifyingKey::from(&signing);
        TrustRing::parse(
            &serde_json::json!({
                "keys": [{
                    "key_id": "key:test",
                    "key_version": 1,
                    "algorithm": "Ed25519",
                    "public_key_hex": hex::encode(verifying.to_bytes()),
                    "expires_at": null,
                    "revoked": false,
                }]
            })
            .to_string(),
        )
        .expect("test ring parses")
    };

    let make_envelope = || -> EvidenceEnvelope {
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev-replay-restart").expect("evidence id"),
            EvidenceType::ExternalConfirmation,
            "external-system",
            ProducerKind::ExternalSystem,
            StableId::new("exec-replay-restart").expect("execution id"),
            "2026-12-16T00:00:00Z",
            "corr-replay-restart",
            "src://test/replay-restart",
            Digest::of_bytes(br#"{"ok":true}"#),
        );
        envelope.payload_media_type = "application/json".to_string();
        envelope.payload_ref = "payload-replay-restart".to_string();
        envelope.verification_status = VerificationStatus::Verified;
        sign_envelope(&mut envelope, "key:test", 1, &signing).expect("sign");
        envelope
    };

    let db_path = std::env::temp_dir().join(format!(
        "abe-api-persistent-restart-{}.db",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&db_path);

    // First Verifier instance: accepts the envelope.
    {
        let verifier =
            Verifier::new_persistent(make_ring(), &db_path).expect("persistent replay db opens");
        let envelope = make_envelope();
        let result = verifier.verify_at(&envelope, Some(br#"{"ok":true}"#), 1_798_273_084);
        assert!(result.is_ok(), "first verification must accept: {result:?}");
    } // Verifier dropped, rows persist on disk

    // Second Verifier instance (simulates service restart): must reject replay.
    {
        let verifier =
            Verifier::new_persistent(make_ring(), &db_path).expect("persistent replay db reopens");
        let envelope = make_envelope();
        let result = verifier.verify_at(&envelope, Some(br#"{"ok":true}"#), 1_798_273_084);
        assert!(
            matches!(result, Err(VerificationError::Replay { .. })),
            "replay after restart must be rejected: {result:?}"
        );
    }

    let _ = std::fs::remove_file(&db_path);
}
