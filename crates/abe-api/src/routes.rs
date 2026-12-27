//! REST routes.
//!
//! The initial resource set is described in ABE-ENG-001 §9.2.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::{header::AUTHORIZATION, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::json;

use abe_compiler::{CompilationGate, Compiler};
use abe_conformance::{ConformanceEngine, InlinePayloadRepository};
use abe_contract::{RuntimeCompatibility, RuntimeContract};
use abe_core::{StableId, Version};
use abe_evidence::verification::Verifier;
use abe_evidence::EvidenceEnvelope;
use abe_project::{
    ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest, ProjectPackage,
    ToolchainVersions,
};
use abe_storage::{FileStore, SqliteIndex};
use abe_validator::Validator;

use crate::dto::{
    diagnostic_to_dto, CreateProjectRequest, DiagnosticDto, JobResponse, ValidationJobResponse,
};
use crate::extract::OptionalJson;

/// Shared API state.
#[derive(Clone, Default)]
pub struct ApiState {
    /// Identifier of the created project.
    pub projects: Arc<std::sync::Mutex<Vec<String>>>,
    /// Job registry (audit ABE-013): `get_job` no longer returns a fixed `unknown`.
    pub jobs: Arc<std::sync::Mutex<HashMap<String, JobResponse>>>,
    /// Persistent project storage (audit ABE-012). `None` = in-memory only (tests, or no storage root configured).
    pub store: Option<FileStore>,
    /// Optional SQLite artifact index (ABE-ADR-003).
    pub index: Option<Arc<std::sync::Mutex<SqliteIndex>>>,
    /// Optional bearer token protecting `/v1/*` routes (`None` = unauthenticated local mode).
    pub bearer_token: Option<String>,
    /// Optional consumer-side cryptographic verifier (REV-016). `None` means
    /// `/v1/evidence/verify` is unavailable (503) and no producer-asserted
    /// trust is elevated.
    pub verifier: Option<Arc<Verifier>>,
}

impl ApiState {
    /// Construct API state backed by persistent file storage and SQLite index.
    pub fn with_store_and_index(store: FileStore, index: SqliteIndex) -> Self {
        Self {
            store: Some(store),
            index: Some(Arc::new(std::sync::Mutex::new(index))),
            ..Default::default()
        }
    }

    /// Require `Authorization: Bearer <token>` on `/v1/*` routes.
    pub fn with_bearer_token(mut self, token: impl Into<String>) -> Self {
        self.bearer_token = Some(token.into());
        self
    }

    /// Attach the consumer-side cryptographic verifier (REV-016).
    pub fn with_verifier(mut self, verifier: Arc<Verifier>) -> Self {
        self.verifier = Some(verifier);
        self
    }

    /// Register a job (initially `running`).
    fn register_job(&self, job_id: String) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        jobs.insert(
            job_id.clone(),
            JobResponse {
                job_id,
                status: "running".to_string(),
                result_ref: None,
                diagnostics: Vec::new(),
            },
        );
    }

    /// Complete a job (`succeeded` / `failed`), recording the result and diagnostics.
    fn complete_job(
        &self,
        job_id: String,
        status: &str,
        result_ref: Option<String>,
        diagnostics: Vec<DiagnosticDto>,
    ) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        jobs.insert(
            job_id.clone(),
            JobResponse {
                job_id,
                status: status.to_string(),
                result_ref,
                diagnostics,
            },
        );
    }

    /// Read the job status.
    fn job(&self, job_id: &str) -> Option<JobResponse> {
        self.jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(job_id)
            .cloned()
    }
}

/// Construct the API router.
pub fn router(state: ApiState) -> Router {
    let protected = Router::new()
        .route("/v1/projects", get(list_projects).post(create_project))
        .route("/v1/projects/{id}/artifacts", get(list_project_artifacts))
        .route("/v1/projects/{id}/validate", post(validate_project))
        .route("/v1/projects/{id}/contracts", post(create_contract))
        .route("/v1/conformance/checks", post(conformance_check))
        .route("/v1/evidence/verify", post(verify_evidence))
        .route("/v1/jobs/{job_id}", get(get_job))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_bearer_auth,
        ));

    Router::new()
        .merge(protected)
        .route("/health", get(health))
        .with_state(state)
}

#[derive(serde::Deserialize)]
struct VerifyEvidenceRequest {
    envelope: EvidenceEnvelope,
    /// Optional UTF-8 payload bytes; when supplied, the envelope's SHA-256
    /// integrity digest is rechecked before the signature is trusted.
    #[serde(default)]
    payload: Option<String>,
}

/// Error returned when the system clock is unavailable.
///
/// Used by [`now_unix`] so that callers cannot mistake the Unix epoch for
/// a valid timestamp and accidentally treat expired keys as still valid.
#[derive(Debug)]
pub(crate) struct ClockUnavailable;

impl std::fmt::Display for ClockUnavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("system clock is unavailable")
    }
}

impl std::error::Error for ClockUnavailable {}

/// Reads the current Unix timestamp, failing closed when the clock is
/// unavailable rather than falling back to the Unix epoch.
fn now_unix() -> Result<i64, ClockUnavailable> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .map_err(|_| ClockUnavailable)
}

/// Consumer-side verification boundary (REV-016).
///
/// The producer's `authenticated` / `signature_valid` / `effective_trust_level`
/// fields are never read: the verifier recomputes the Ed25519 signature over
/// the canonical claim, checks the trust anchor (version/revocation/expiry),
/// optional payload integrity, and replay, then returns a consumer receipt.
async fn verify_evidence(
    State(state): State<ApiState>,
    Json(request): Json<VerifyEvidenceRequest>,
) -> Response {
    let Some(verifier) = &state.verifier else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "verified": false,
                "code": "verification_unavailable",
                "error": "no cryptographic verifier configured; set ABE_TRUST_KEYS",
            })),
        )
            .into_response();
    };

    let payload = request.payload.map(|text| text.into_bytes());
    let now = match now_unix() {
        Ok(now) => now,
        Err(_) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({
                    "verified": false,
                    "code": "clock_unavailable",
                    "error": "system clock is unavailable; expiry checks cannot be performed fail-closed",
                })),
            )
                .into_response();
        }
    };
    match verifier.verify_at(&request.envelope, payload.as_deref(), now) {
        Ok(verified) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "verified": true,
                "consumer_verified": true,
                "trust_level": verified.trust_level(),
                "receipt": verified.receipt,
            })),
        )
            .into_response(),
        Err(error) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "verified": false,
                "code": error.code(),
                "error": error.to_string(),
            })),
        )
            .into_response(),
    }
}

/// Start serving the ABE REST API on the bound TCP listener.
///
/// Fail-closed binding guard (REV-019): a non-loopback listener must have a
/// bearer token configured. Without one the process refuses to serve rather
/// than exposing an unauthenticated API on a network interface. Loopback
/// remains unauthenticated local mode.
pub async fn serve(listener: tokio::net::TcpListener, state: ApiState) -> std::io::Result<()> {
    let addr = listener.local_addr().map_err(std::io::Error::other)?;
    ensure_strong_auth_for_bind(addr, state.bearer_token.as_deref())
        .map_err(|msg| std::io::Error::new(std::io::ErrorKind::PermissionDenied, msg))?;
    axum::serve(listener, router(state)).await
}

/// Reject non-loopback binds without a bearer token (REV-019).
///
/// This is a pure policy function so it can be unit-tested without opening a
/// socket. `127.0.0.1`/`::1` are local mode; any other bind address requires a
/// token. When a token is present, `/v1/*` is protected by
/// [`require_bearer_auth`]; `/health` remains public by design.
fn ensure_strong_auth_for_bind(
    addr: std::net::SocketAddr,
    bearer_token: Option<&str>,
) -> Result<(), String> {
    if !addr.ip().is_loopback() && bearer_token.is_none() {
        return Err(
            "refusing to serve ABE API on non-loopback address without a bearer token; \
             bind to 127.0.0.1 or pass --bearer-token"
                .to_string(),
        );
    }
    Ok(())
}

async fn require_bearer_auth(
    State(state): State<ApiState>,
    request: Request,
    next: Next,
) -> Response {
    let Some(expected) = &state.bearer_token else {
        return next.run(request).await;
    };
    let provided = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|raw| raw.strip_prefix("Bearer "));

    let authorized = match provided {
        Some(token) => constant_time_eq(token.as_bytes(), expected.as_bytes()),
        None => false,
    };
    if authorized {
        next.run(request).await
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "unauthorized: missing or invalid bearer token" })),
        )
            .into_response()
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

async fn create_project(
    State(state): State<ApiState>,
    Json(request): Json<CreateProjectRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    let project_id = match crate::dto::parse_project_id(&request.project_id) {
        Ok(id) => id,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("invalid project id: {e}") })),
            )
        }
    };
    let job_id = format!("job:create:{project_id}");
    state.register_job(job_id.clone());

    // ABE-012: when storage is configured, actually create the project package (manifest + optional canonical IR).
    let mut package = ProjectPackage {
        manifest: build_manifest(project_id.clone(), &request.name),
        artifact_graph: Default::default(),
    };
    if let Some(store) = &state.store {
        if let Some(ir) = &request.canonical_ir {
            let artifact_id = match StableId::new("artifact:canonical-ir") {
                Ok(id) => id,
                Err(e) => {
                    state.complete_job(job_id, "failed", None, Vec::new());
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "error": format!("invalid artifact id: {e}") })),
                    );
                }
            };
            let ir_path = package.manifest.artifacts.canonical_ir.clone();
            if let Err(e) = store.write_artifact(
                &mut package,
                artifact_id,
                "canonical_ir",
                ir_path,
                &ir.to_string(),
                Vec::new(),
            ) {
                state.complete_job(job_id, "failed", None, Vec::new());
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("cannot persist canonical ir: {e}") })),
                );
            }
        }
        let stored = match store.save_package(&package) {
            Ok(stored) => stored,
            Err(e) => {
                state.complete_job(job_id, "failed", None, Vec::new());
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("cannot persist project: {e}") })),
                );
            }
        };
        if let Some(index) = &state.index {
            let guard = index.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(e) = store.sync_index(&guard, &package) {
                state.complete_job(job_id, "failed", None, Vec::new());
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("cannot update artifact index: {e}") })),
                );
            }
        }
        let mut projects = state.projects.lock().unwrap_or_else(|e| e.into_inner());
        if !projects.iter().any(|p| p == project_id.as_str()) {
            projects.push(project_id.as_str().to_string());
        }
        state.complete_job(
            job_id,
            "succeeded",
            Some(stored.package_path.clone()),
            Vec::new(),
        );
        return (
            StatusCode::CREATED,
            Json(json!({ "project_id": project_id.as_str(), "package_path": stored.package_path })),
        );
    }

    // When storage is not configured (tests / in-memory mode): only register the identifier, matching the old behavior.
    let mut projects = state.projects.lock().unwrap_or_else(|e| e.into_inner());
    // Idempotent: repeated imports return the same project_id
    if !projects.iter().any(|p| p == project_id.as_str()) {
        projects.push(project_id.as_str().to_string());
    }
    state.complete_job(job_id, "succeeded", None, Vec::new());
    (
        StatusCode::CREATED,
        Json(json!({ "project_id": project_id.as_str() })),
    )
}

async fn list_projects(State(state): State<ApiState>) -> (StatusCode, Json<serde_json::Value>) {
    let mut ids: BTreeSet<String> = state
        .projects
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .cloned()
        .collect();
    if let Some(store) = &state.store {
        if let Ok(stored) = store.list_projects() {
            ids.extend(stored);
        }
    }
    let list: Vec<String> = ids.into_iter().collect();
    (StatusCode::OK, Json(json!({ "projects": list })))
}

async fn list_project_artifacts(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    let project_id = match normalize_project_id(&id) {
        Ok(pid) => pid,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("invalid project id: {e}") })),
            )
        }
    };

    if let Some(index) = &state.index {
        let guard = index.lock().unwrap_or_else(|e| e.into_inner());
        match guard.list(&project_id) {
            Ok(rows) => {
                if rows.is_empty() {
                    if let Some(store) = &state.store {
                        if store.load_manifest(project_id.as_str()).is_err() {
                            return (
                                StatusCode::NOT_FOUND,
                                Json(
                                    json!({ "error": format!("project `{}` not found", project_id) }),
                                ),
                            );
                        }
                    }
                }
                let digest = guard
                    .project_digest(&project_id)
                    .map(|d| d.as_str().to_string())
                    .ok();
                let artifacts: Vec<serde_json::Value> = rows
                    .into_iter()
                    .map(|r| {
                        json!({
                            "artifact_id": r.artifact_id,
                            "artifact_kind": r.artifact_kind,
                            "relative_path": r.relative_path,
                            "digest": r.digest,
                        })
                    })
                    .collect();
                return (
                    StatusCode::OK,
                    Json(json!({
                        "project_id": project_id.as_str(),
                        "project_digest": digest,
                        "artifacts": artifacts,
                    })),
                );
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("cannot query artifact index: {e}") })),
                )
            }
        }
    }

    if let Some(store) = &state.store {
        match store.load_manifest(project_id.as_str()) {
            Ok(manifest) => {
                return (
                    StatusCode::OK,
                    Json(json!({
                        "project_id": project_id.as_str(),
                        "artifacts": [{
                            "artifact_id": "artifact:canonical-ir",
                            "artifact_kind": "canonical_ir",
                            "relative_path": manifest.artifacts.canonical_ir,
                        }],
                    })),
                );
            }
            Err(_) => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "error": format!("project `{}` not found", project_id) })),
                );
            }
        }
    }

    (
        StatusCode::OK,
        Json(json!({
            "project_id": project_id.as_str(),
            "artifacts": [],
        })),
    )
}

fn normalize_project_id(raw: &str) -> Result<StableId, String> {
    if raw.starts_with("project:") {
        StableId::new(raw).map_err(|e| e.to_string())
    } else {
        crate::dto::parse_project_id(raw)
    }
}

fn resolve_canonical_ir(
    state: &ApiState,
    id: &str,
    body_value: Option<&serde_json::Value>,
) -> Result<serde_json::Value, (StatusCode, Json<serde_json::Value>)> {
    if let Some(ir_value) = body_value.and_then(|v| v.get("canonical_ir")).cloned() {
        return Ok(ir_value);
    }

    let Some(store) = &state.store else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "canonical_ir is required" })),
        ));
    };

    let project_id = normalize_project_id(id).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("invalid project id: {e}") })),
        )
    })?;
    let manifest = store.load_manifest(project_id.as_str()).map_err(|_| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": format!("project `{project_id}` not found in storage and canonical_ir was not supplied")
            })),
        )
    })?;
    let raw_ir = store
        .read_artifact(project_id.as_str(), &manifest.artifacts.canonical_ir)
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("cannot read stored canonical_ir: {e}") })),
            )
        })?;
    serde_json::from_str(&raw_ir).map_err(|e| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": format!("stored canonical_ir is invalid JSON: {e}") })),
        )
    })
}

async fn validate_project(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    body: OptionalJson<serde_json::Value>,
) -> (StatusCode, Json<serde_json::Value>) {
    let job_id = format!("job:validate:{id}");
    state.register_job(job_id.clone());
    let body_value = body.0;
    let ir_value = match resolve_canonical_ir(&state, &id, body_value.as_ref()) {
        Ok(v) => v,
        Err(err_resp) => {
            state.complete_job(job_id, "failed", None, Vec::new());
            return err_resp;
        }
    };
    let ir: abe_ir::CanonicalIrPackage = match serde_json::from_value(ir_value) {
        Ok(ir) => ir,
        Err(e) => {
            state.complete_job(job_id, "failed", None, Vec::new());
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("invalid canonical ir: {e}") })),
            );
        }
    };
    let report = Validator::builtin().validate(&ir);
    let diagnostics: Vec<DiagnosticDto> =
        report.diagnostics().iter().map(diagnostic_to_dto).collect();
    let passed = report.passed();
    state.complete_job(
        job_id.clone(),
        if passed { "succeeded" } else { "failed" },
        Some(format!("validation:{id}")),
        diagnostics.clone(),
    );
    let response = ValidationJobResponse {
        job_id,
        passed,
        diagnostics,
    };
    (
        if response.passed {
            StatusCode::OK
        } else {
            StatusCode::UNPROCESSABLE_ENTITY
        },
        Json(serde_json::to_value(response).unwrap_or_else(|_| json!({}))),
    )
}

async fn create_contract(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    body: OptionalJson<serde_json::Value>,
) -> (StatusCode, Json<serde_json::Value>) {
    let job_id = format!("job:contract:{id}");
    state.register_job(job_id.clone());
    let body_value = body.0;
    let ir_value = match resolve_canonical_ir(&state, &id, body_value.as_ref()) {
        Ok(v) => v,
        Err(err_resp) => {
            state.complete_job(job_id, "failed", None, Vec::new());
            return err_resp;
        }
    };
    let ir: abe_ir::CanonicalIrPackage = match serde_json::from_value(ir_value) {
        Ok(ir) => ir,
        Err(e) => {
            state.complete_job(job_id, "failed", None, Vec::new());
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("invalid canonical ir: {e}") })),
            );
        }
    };

    let compatibility = match body_value
        .as_ref()
        .and_then(|v| v.get("runtime_compatibility"))
    {
        Some(compat_value) => {
            match serde_json::from_value::<RuntimeCompatibility>(compat_value.clone()) {
                Ok(compat) => compat,
                Err(e) => {
                    state.complete_job(job_id, "failed", None, Vec::new());
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "error": format!("invalid runtime_compatibility: {e}") })),
                    );
                }
            }
        }
        None => RuntimeCompatibility {
            runtime_id: "reference".to_string(),
            min_contract_version: Version::new(0, 1, 0),
            max_contract_version: Version::new(0, 1, 0),
            enforced_features: vec![
                "state_machine".to_string(),
                "action_authorization".to_string(),
                "capability_check".to_string(),
            ],
            declared_unenforced_features: Vec::new(),
        },
    };

    let validation = Validator::builtin().validate(&ir);
    let passed = validation.passed();
    let compiler = Compiler::new(
        CompilationGate::default(),
        "0.1.0",
        Version::new(0, 1, 0),
        compatibility,
    );
    let result = compiler.compile(&ir, Some(passed), &validation.diagnostics());

    match result.contract {
        Some(contract) => {
            if let Some(store) = &state.store {
                if let Ok(project_id) = normalize_project_id(&id) {
                    if let Ok(manifest) = store.load_manifest(project_id.as_str()) {
                        let mut package = ProjectPackage {
                            manifest,
                            artifact_graph: Default::default(),
                        };
                        let local = ir.project_id.local_part();
                        if let (Ok(contract_id), Ok(contract_json)) = (
                            StableId::new(format!("artifact:contract:{local}")),
                            contract.to_canonical_json(),
                        ) {
                            let _ = store.write_artifact(
                                &mut package,
                                contract_id,
                                "runtime_contract",
                                format!("generated/{local}.contract.json"),
                                &contract_json,
                                Vec::new(),
                            );
                        }
                        if let (Ok(manifest_id), Ok(manifest_json)) = (
                            StableId::new(format!("artifact:manifest:{local}")),
                            serde_json::to_string_pretty(&result.manifest),
                        ) {
                            let _ = store.write_artifact(
                                &mut package,
                                manifest_id,
                                "mapping_manifest",
                                format!("generated/{local}.manifest.json"),
                                &manifest_json,
                                Vec::new(),
                            );
                        }
                        if let Some(index) = &state.index {
                            let guard = index.lock().unwrap_or_else(|e| e.into_inner());
                            let _ = store.sync_index(&guard, &package);
                        }
                    }
                }
            }

            state.complete_job(
                job_id,
                "succeeded",
                Some(format!("contract:{id}")),
                Vec::new(),
            );
            (
                StatusCode::CREATED,
                Json(json!({
                    "project_id": id,
                    "contract": serde_json::to_value(&contract).unwrap_or_else(|_| json!({})),
                    "manifest": serde_json::to_value(&result.manifest).unwrap_or_else(|_| json!({})),
                })),
            )
        }
        None => {
            state.complete_job(job_id, "failed", None, Vec::new());
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({
                    "error": "compilation gate denied the release",
                    "reasons": result.gate_reasons,
                })),
            )
        }
    }
}

async fn conformance_check(
    State(state): State<ApiState>,
    Json(payload): Json<serde_json::Value>,
) -> (StatusCode, Json<serde_json::Value>) {
    let job_id = format!("job:conformance:{}", next_job_sequence());
    state.register_job(job_id.clone());
    let (status, body) = conformance_report(&payload);
    // A job succeeds only when the report produces a definite conformance verdict (one of the four states); everything else (4xx / 5xx)
    // is recorded as a failure.
    let job_status = if status.is_success()
        && body
            .get("status")
            .and_then(|v| v.as_str())
            .map(|s| {
                matches!(
                    s,
                    "CONFORMANT" | "NON_CONFORMANT" | "PARTIAL" | "INCONCLUSIVE"
                )
            })
            .unwrap_or(false)
    {
        "succeeded"
    } else {
        "failed"
    };
    state.complete_job(job_id, job_status, None, Vec::new());
    (status, Json(body))
}

/// The REST entry point does not accept client-specified filesystem paths (`payload_root`).
///
/// Rationale: reading server files from a path supplied in the request body would expose arbitrary file reads to the API
/// caller; the payload root is a deployment-side configuration and must not be decided by the request. Callers that need an integrity closure
/// should instead pass payloads inline with the request (`payloads`), with the same semantics as the CLI's `--payload-root`:
/// payloads provided -> recompute `integrity_digest` (`ABE-CONF-016`); not provided -> explicitly disclose in
/// `assurance_note` that it was not recomputed.
const PAYLOAD_ROOT_REJECTED: &str = "payload_root is not accepted over REST: the API does not read \
     server-side paths chosen by the caller (that would expose arbitrary file reads). Send `payloads` \
     instead — an object mapping payload_ref to the payload text, so integrity_digest can be \
     re-verified without filesystem access";

/// Strictly deserialize a single request field (audit ABE-008).
///
/// - field missing or `null` -> `Ok(None)` (semantically, "that collection was not submitted");
/// - field present but with the wrong shape -> `Err(400)`, with an error message naming the field and the parse failure reason.
///
/// Do not use `unwrap_or_default()`: silently collapsing invalid input into an empty collection makes "parse failure"
/// indistinguishable downstream from "there really were no observations".
fn parse_request_field<T: serde::de::DeserializeOwned>(
    payload: &serde_json::Value,
    field: &str,
) -> Result<Option<T>, (StatusCode, serde_json::Value)> {
    match payload.get(field) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => serde_json::from_value(value.clone())
            .map(Some)
            .map_err(|error| {
                (
                    StatusCode::BAD_REQUEST,
                    json!({
                        "error": format!("invalid {field}: {error}"),
                        "field": field,
                    }),
                )
            }),
    }
}

fn conformance_report(payload: &serde_json::Value) -> (StatusCode, serde_json::Value) {
    if payload.get("payload_root").is_some() {
        return (
            StatusCode::BAD_REQUEST,
            json!({ "error": PAYLOAD_ROOT_REJECTED }),
        );
    }

    let contract_value = match payload.get("contract") {
        Some(v) => v.clone(),
        None => {
            return (
                StatusCode::BAD_REQUEST,
                json!({ "error": "contract is required" }),
            )
        }
    };
    let contract: RuntimeContract = match serde_json::from_value(contract_value) {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                json!({ "error": format!("invalid contract: {e}") }),
            )
        }
    };
    // Input must be strictly deserialized (audit ABE-008): `unwrap_or_default()` would turn
    // "badly shaped events/evidence" into an empty collection, which would then be treated as "no observations" --
    // the caller thinks a trace was submitted, but the report judges it as "nothing happened". Parse failures must
    // be rejected with a 400, naming the offending field.
    let events: Vec<abe_conformance::RuntimeEvent> = match parse_request_field(payload, "events") {
        Ok(Some(events)) => events,
        Ok(None) => Vec::new(),
        Err(response) => return response,
    };
    let evidence: Vec<abe_evidence::EvidenceEnvelope> =
        match parse_request_field(payload, "evidence") {
            Ok(Some(evidence)) => evidence,
            Ok(None) => Vec::new(),
            Err(response) => return response,
        };
    // This endpoint is a conformance consumer, not the producer or the verifier.
    // Client-supplied envelopes may carry consumer_verified/effective_trust_level claims;
    // they must not be honored here. A trusted upstream must verify evidence and re-emit it
    // with the consumer's effective trust level, or this endpoint will report a verification gap.
    let mut evidence = evidence;
    for envelope in &mut evidence {
        envelope.consumer_verified = false;
        envelope.effective_trust_level = None;
    }

    let payloads = match payload.get("payloads") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::Object(entries)) => {
            let mut repository = InlinePayloadRepository::new();
            for (payload_ref, value) in entries {
                match value.as_str() {
                    Some(text) => {
                        repository.insert(payload_ref.clone(), text.as_bytes().to_vec());
                    }
                    None => {
                        return (
                            StatusCode::BAD_REQUEST,
                            json!({
                                "error": format!(
                                    "payloads[`{payload_ref}`] must be a string carrying the payload bytes"
                                )
                            }),
                        )
                    }
                }
            }
            if repository.is_empty() {
                // An empty object is equivalent to "no payload supplied", but it makes the caller think the digest was already validated.
                return (
                    StatusCode::BAD_REQUEST,
                    json!({
                        "error": "payloads must not be empty — omit the field to skip integrity re-verification"
                    }),
                );
            }
            Some(repository)
        }
        Some(_) => {
            return (
                StatusCode::BAD_REQUEST,
                json!({ "error": "payloads must be an object mapping payload_ref to payload text" }),
            )
        }
    };

    let engine = ConformanceEngine::new().strict_no_verifier();
    let report = match &payloads {
        Some(repository) => engine.check_with_payloads(&contract, &events, &evidence, repository),
        None => engine.check(&contract, &events, &evidence),
    };
    (
        StatusCode::OK,
        serde_json::to_value(&report).unwrap_or_else(|_| json!({})),
    )
}

async fn get_job(
    State(state): State<ApiState>,
    Path(job_id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    match state.job(&job_id) {
        Some(job) => (
            StatusCode::OK,
            Json(serde_json::to_value(job).unwrap_or_else(|_| json!({}))),
        ),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("job `{job_id}` not found") })),
        ),
    }
}

/// Build the project manifest (audit ABE-012: create the project package when a project is created).
///
/// Default fields match the ABE project template; the `canonical_ir` path is relative to the package.
fn build_manifest(project_id: StableId, name: &str) -> ProjectManifest {
    ProjectManifest {
        id: project_id,
        name: name.to_string(),
        project_version: Version::new(0, 1, 0),
        ir_schema_version: Version::new(0, 1, 0),
        behavior_profile: BehaviorProfileRef {
            id: "BP-01".to_string(),
            version: "0.1.0".to_string(),
        },
        artifacts: ArtifactPaths {
            canonical_ir: "models/canonical-ir.json".to_string(),
            requirements: "requirements/requirements.yaml".to_string(),
            msc: None,
            sdl: None,
            bpmn: None,
        },
        toolchain: ToolchainVersions {
            abe_version: "0.1.0".to_string(),
            backends: std::collections::BTreeMap::new(),
        },
        assurance: AssurancePolicy {
            required_checks: Vec::new(),
        },
    }
}

/// Monotonic job sequence number: job identifiers never collide under concurrent requests.
fn next_job_sequence() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    SEQUENCE.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    const CONTRACT_JSON: &str =
        include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");

    fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn fixture(name: &str) -> serde_json::Value {
        let path = repo_root()
            .join("fixtures/conformance/forged-digest")
            .join(name);
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} is readable: {e}", path.display()));
        serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{} parses: {e}", path.display()))
    }

    /// A request body with no payload supplied (envelope-level check).
    fn request() -> serde_json::Value {
        json!({
            "contract": serde_json::from_str::<serde_json::Value>(CONTRACT_JSON)
                .expect("the shipped contract parses"),
            "events": fixture("events.json"),
            "evidence": fixture("evidence.json"),
        })
    }

    fn payload_text(name: &str) -> String {
        let path = repo_root()
            .join("fixtures/conformance/forged-digest/payload")
            .join(name);
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} is readable: {e}", path.display()))
    }

    /// Payload used as the positive control: taken from `digest-matching-payload/`, i.e. the bytes actually covered by the
    /// declared `integrity_digest` in `evidence.json`. The case follows fixture changes,
    /// so no literal is hard-coded, avoiding drift between tests and fixtures.
    fn digest_matching_payload_text(name: &str) -> String {
        let path = repo_root()
            .join("fixtures/conformance/forged-digest/digest-matching-payload/payload")
            .join(name);
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} is readable: {e}", path.display()))
    }

    #[test]
    fn non_loopback_requires_bearer_token() {
        use std::net::SocketAddr;

        let any = SocketAddr::from(([0, 0, 0, 0], 8080));
        assert!(ensure_strong_auth_for_bind(any, None).is_err());
        assert!(ensure_strong_auth_for_bind(any, Some("token")).is_ok());

        let loopback = SocketAddr::from(([127, 0, 0, 1], 8080));
        assert!(ensure_strong_auth_for_bind(loopback, None).is_ok());
    }

    fn codes(body: &serde_json::Value) -> Vec<String> {
        body.get("diagnostics")
            .and_then(|value| value.as_array())
            .map(|diagnostics| {
                diagnostics
                    .iter()
                    .filter_map(|diagnostic| diagnostic.get("code")?.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// AC2: `payload_root` is explicitly rejected, with the alternative explained.
    #[test]
    fn payload_root_is_rejected_with_a_reason() {
        let mut body = request();
        body["payload_root"] = json!("fixtures/conformance/forged-digest");
        let (status, response) = conformance_report(&body);
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let error = response
            .get("error")
            .and_then(|value| value.as_str())
            .expect("error message is present");
        assert!(
            error.contains("payload_root") && error.contains("payloads"),
            "The error message must state the rejection reason and the alternative; actual: {error}"
        );
    }

    /// ABE-008: badly shaped events -> 400, naming the field; must not collapse into an empty collection.
    #[test]
    fn malformed_events_are_rejected_with_400() {
        let mut body = request();
        // Only event_id remains: missing kind / execution_id / observed_at
        body["events"] = json!([{ "event_id": "ev-1" }]);
        let (status, response) = conformance_report(&body);
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            response.get("field").and_then(|value| value.as_str()),
            Some("events"),
            "The error must name the field: {response}"
        );
        let error = response
            .get("error")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        assert!(
            error.contains("invalid events"),
            "The error message should contain the field name: {error}"
        );
    }

    /// ABE-008: badly shaped evidence -> 400 (a string is not an envelope array).
    #[test]
    fn malformed_evidence_is_rejected_with_400() {
        let mut body = request();
        body["evidence"] = json!("not-an-array");
        let (status, response) = conformance_report(&body);
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            response.get("field").and_then(|value| value.as_str()),
            Some("evidence")
        );
    }

    /// ABE-008 + ABE-006: a valid empty collection is still accepted, but the verdict is INCONCLUSIVE.
    #[test]
    fn empty_collections_are_accepted_and_inconclusive() {
        let mut body = request();
        body["events"] = json!([]);
        body["evidence"] = json!([]);
        let (status, response) = conformance_report(&body);
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            response.get("status").and_then(|value| value.as_str()),
            Some("INCONCLUSIVE"),
            "An empty event stream must not be judged CONFORMANT: {response}"
        );
        assert!(
            codes(&response).iter().any(|code| code == "ABE-CONF-019"),
            "ABE-CONF-019 must be reported: {:?}",
            codes(&response)
        );
    }

    /// AC2 + AC3: inline payloads -> recompute the digest; altered payloads are judged non-conformant.
    #[test]
    fn inlined_forged_payload_is_non_conformant() {
        let mut body = request();
        body["payloads"] = json!({
            "payload/capability.json": payload_text("capability.json"),
            "payload/acceptance.json": payload_text("acceptance.json"),
            "payload/tool-result.json": payload_text("tool-result.json"),
        });
        let (status, response) = conformance_report(&body);
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            response.get("status").and_then(|value| value.as_str()),
            Some("NON_CONFORMANT")
        );
        assert!(
            codes(&response).iter().any(|code| code == "ABE-EVID-004"),
            "Altered payloads must report ABE-EVID-004; actual diagnostics: {:?}",
            codes(&response)
        );
    }

    /// AC2: no payload supplied -> disclose that the digest was not recomputed; do not fabricate a violation.
    #[test]
    fn absent_payloads_disclose_unverified_digest() {
        let (status, response) = conformance_report(&request());
        assert_eq!(status, StatusCode::OK);
        assert!(
            !codes(&response).iter().any(|code| code == "ABE-EVID-004"),
            "With no payload supplied, a digest mismatch must not be reported; actual diagnostics: {:?}",
            codes(&response)
        );
        let note = response
            .get("assurance_note")
            .and_then(|value| value.as_str())
            .expect("assurance_note is present");
        assert!(
            note.contains("NOT re-verified"),
            "When no payload is supplied, must disclose that the digest was not recomputed; actual: {note}"
        );
    }

    /// AC4 reverse guarantee: matching payloads do not forge a violation, but producer-supplied
    /// evidence still cannot satisfy requirements without consumer verification.
    #[test]
    fn digest_matching_payload_does_not_forge_but_evidence_needs_verification() {
        let mut body = request();
        body["payloads"] = json!({
            "payload/capability.json": digest_matching_payload_text("capability.json"),
            "payload/acceptance.json": digest_matching_payload_text("acceptance.json"),
            // The digest declared by `ev-tool-1` covers exactly this content
            "payload/tool-result.json": digest_matching_payload_text("tool-result.json"),
        });
        let (status, response) = conformance_report(&body);
        assert_eq!(status, StatusCode::OK);
        assert!(
            !codes(&response).iter().any(|code| code == "ABE-EVID-004"),
            "When payloads match the declared digest, forgery must not be reported; actual diagnostics: {:?}",
            codes(&response)
        );
        assert_eq!(
            response.get("status").and_then(|value| value.as_str()),
            Some("PARTIAL"),
            "producer-only evidence must leave the conformance result Partial until the consumer verifies it"
        );
        let messages: Vec<String> = response
            .get("diagnostics")
            .and_then(|value| value.as_array())
            .map(|diagnostics| {
                diagnostics
                    .iter()
                    .filter_map(|diagnostic| {
                        diagnostic
                            .get("message")
                            .and_then(|m| m.as_str())
                            .map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        assert!(
            messages
                .iter()
                .any(|message| message.contains("verification")),
            "the report must name the consumer-verification gap: {messages:?}"
        );
    }

    /// A client must not be able to self-verify evidence by setting verification fields in the request.
    #[test]
    fn client_supplied_verification_flags_are_not_trusted() {
        let mut body = request();
        if let Some(evidence) = body
            .get_mut("evidence")
            .and_then(|value| value.as_array_mut())
        {
            for envelope in evidence {
                envelope["consumer_verified"] = json!(true);
                envelope["effective_trust_level"] = json!("human_authorized");
            }
        }
        let (status, response) = conformance_report(&body);
        assert_eq!(status, StatusCode::OK);
        assert_ne!(
            response.get("status").and_then(|value| value.as_str()),
            Some("CONFORMANT"),
            "client-supplied verification flags must not produce a conformance verdict"
        );
        assert!(
            codes(&response).iter().any(|code| code == "ABE-CONF-010"),
            "unverified evidence must still trigger the mandatory evidence gap"
        );
    }

    /// A badly shaped `payloads` must be rejected explicitly; it must not silently degrade into "no payload supplied".
    #[test]
    fn malformed_payloads_are_rejected() {
        for invalid in [
            json!("payload/tool-result.json"),
            json!([]),
            json!({}),
            json!({ "payload/tool-result.json": 42 }),
        ] {
            let mut body = request();
            body["payloads"] = invalid.clone();
            let (status, response) = conformance_report(&body);
            assert_eq!(
                status,
                StatusCode::BAD_REQUEST,
                "`payloads = {invalid}` should be rejected"
            );
            assert!(
                response.get("error").is_some(),
                "The rejection must include an error explanation, `payloads = {invalid}`"
            );
        }
    }

    /// Route-level verification: the request really goes through the `/v1/conformance/checks` route.
    async fn post(body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        use tower::ServiceExt;

        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/v1/conformance/checks")
            .header("content-type", "application/json")
            .body(axum::body::Body::from(
                serde_json::to_vec(&body).expect("request body serialises"),
            ))
            .expect("request builds");
        let response = router(ApiState::default())
            .oneshot(request)
            .await
            .expect("router responds");
        let status = response.status();
        let bytes = http_body_util::BodyExt::collect(response.into_body())
            .await
            .expect("response body is readable")
            .to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
        (status, body)
    }

    /// Route-level: forged payload -> HTTP 200 + `NON_CONFORMANT` + `ABE-CONF-016`.
    #[tokio::test]
    async fn http_forged_payload_is_non_conformant() {
        let mut request = request();
        request["payloads"] = json!({
            "payload/capability.json": payload_text("capability.json"),
            "payload/acceptance.json": payload_text("acceptance.json"),
            "payload/tool-result.json": payload_text("tool-result.json"),
        });
        let (status, response) = post(request).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            response.get("status").and_then(|value| value.as_str()),
            Some("NON_CONFORMANT")
        );
        assert!(
            codes(&response).iter().any(|code| code == "ABE-EVID-004"),
            "The HTTP path must also report ABE-EVID-004; actual diagnostics: {:?}",
            codes(&response)
        );
    }

    /// Route-level: `payload_root` -> HTTP 400, with the error explanation pointing to `payloads`.
    #[tokio::test]
    async fn http_payload_root_is_rejected() {
        let mut request = request();
        request["payload_root"] = json!("/tmp");
        let (status, response) = post(request).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let error = response
            .get("error")
            .and_then(|value| value.as_str())
            .expect("error message is present");
        assert!(
            error.contains("payload_root") && error.contains("payloads"),
            "The error message must state the rejection reason and the alternative; actual: {error}"
        );
    }
}
