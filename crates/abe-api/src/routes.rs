//! REST routes.
//!
//! The initial resource set is described in ABE-ENG-001 §9.2.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::json;

use abe_compiler::{CompilationGate, Compiler};
use abe_conformance::{ConformanceEngine, InlinePayloadRepository};
use abe_contract::{RuntimeCompatibility, RuntimeContract};
use abe_core::{StableId, Version};
use abe_project::{
    ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest, ProjectPackage,
    ToolchainVersions,
};
use abe_storage::FileStore;
use abe_validator::Validator;

use crate::dto::{
    diagnostic_to_dto, CreateProjectRequest, DiagnosticDto, JobResponse, ValidationJobResponse,
};

/// Shared API state.
#[derive(Clone, Default)]
pub struct ApiState {
    /// Identifier of the created project.
    pub projects: Arc<std::sync::Mutex<Vec<String>>>,
    /// Job registry (audit ABE-013): `get_job` no longer returns a fixed `unknown`.
    pub jobs: Arc<std::sync::Mutex<HashMap<String, JobResponse>>>,
    /// Persistent project storage (audit ABE-012). `None` = in-memory only (tests, or no storage root configured).
    pub store: Option<FileStore>,
}

impl ApiState {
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
    Router::new()
        .route("/v1/projects", post(create_project))
        .route("/v1/projects/{id}/validate", post(validate_project))
        .route("/v1/projects/{id}/contracts", post(create_contract))
        .route("/v1/conformance/checks", post(conformance_check))
        .route("/v1/jobs/{job_id}", get(get_job))
        .route("/health", get(health))
        .with_state(state)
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

async fn validate_project(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    body: Option<Json<serde_json::Value>>,
) -> (StatusCode, Json<serde_json::Value>) {
    let job_id = format!("job:validate:{id}");
    state.register_job(job_id.clone());
    let ir_value = match body.and_then(|Json(v)| v.get("canonical_ir").cloned()) {
        Some(v) => v,
        None => {
            state.complete_job(job_id, "failed", None, Vec::new());
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "canonical_ir is required" })),
            );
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
    body: Option<Json<serde_json::Value>>,
) -> (StatusCode, Json<serde_json::Value>) {
    let job_id = format!("job:contract:{id}");
    state.register_job(job_id.clone());
    let ir_value = match body.and_then(|Json(v)| v.get("canonical_ir").cloned()) {
        Some(v) => v,
        None => {
            state.complete_job(job_id, "failed", None, Vec::new());
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "canonical_ir is required" })),
            );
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

    let validation = Validator::builtin().validate(&ir);
    let passed = validation.passed();
    let compatibility = RuntimeCompatibility {
        runtime_id: "reference".to_string(),
        min_contract_version: Version::new(0, 1, 0),
        max_contract_version: Version::new(0, 1, 0),
        enforced_features: vec!["state_machine".to_string()],
        declared_unenforced_features: Vec::new(),
    };
    let compiler = Compiler::new(
        CompilationGate::default(),
        "0.1.0",
        Version::new(0, 1, 0),
        compatibility,
    );
    let result = compiler.compile(&ir, Some(passed), &validation.diagnostics());

    match result.contract {
        Some(contract) => {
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

    let engine = ConformanceEngine::new();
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
            codes(&response).iter().any(|code| code == "ABE-CONF-016"),
            "Altered payloads must report ABE-CONF-016; actual diagnostics: {:?}",
            codes(&response)
        );
    }

    /// AC2: no payload supplied -> disclose that the digest was not recomputed; do not fabricate a violation.
    #[test]
    fn absent_payloads_disclose_unverified_digest() {
        let (status, response) = conformance_report(&request());
        assert_eq!(status, StatusCode::OK);
        assert!(
            !codes(&response).iter().any(|code| code == "ABE-CONF-016"),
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

    /// AC4: reverse guarantee -- bytes covered by the declared digest must not be judged forged.
    #[test]
    fn digest_matching_payload_is_conformant() {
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
            !codes(&response).iter().any(|code| code == "ABE-CONF-016"),
            "When payloads match the declared digest, forgery must not be reported; actual diagnostics: {:?}",
            codes(&response)
        );
        assert_eq!(
            response.get("status").and_then(|value| value.as_str()),
            Some("CONFORMANT")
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
            codes(&response).iter().any(|code| code == "ABE-CONF-016"),
            "The HTTP path must also report ABE-CONF-016; actual diagnostics: {:?}",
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
