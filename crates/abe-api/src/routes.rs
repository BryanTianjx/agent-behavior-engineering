//! REST 路由。
//!
//! 初始资源集合见 ABE-ENG-001 §9.2。

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::json;

use abe_compiler::{CompilationGate, Compiler};
use abe_conformance::ConformanceEngine;
use abe_contract::{RuntimeCompatibility, RuntimeContract};
use abe_core::Version;
use abe_validator::Validator;

use crate::dto::{diagnostic_to_dto, CreateProjectRequest, JobResponse, ValidationJobResponse};

/// API 共享状态。
#[derive(Clone, Default)]
pub struct ApiState {
    /// 已创建的项目标识。
    pub projects: Arc<std::sync::Mutex<Vec<String>>>,
}

/// 构造 API 路由。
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
    let mut projects = state.projects.lock().unwrap_or_else(|e| e.into_inner());
    // 幂等：重复导入返回同一个 project_id
    if !projects.iter().any(|p| p == project_id.as_str()) {
        projects.push(project_id.as_str().to_string());
    }
    (
        StatusCode::CREATED,
        Json(json!({ "project_id": project_id.as_str() })),
    )
}

async fn validate_project(
    State(_state): State<ApiState>,
    Path(id): Path<String>,
    body: Option<Json<serde_json::Value>>,
) -> (StatusCode, Json<serde_json::Value>) {
    let ir_value = match body.and_then(|Json(v)| v.get("canonical_ir").cloned()) {
        Some(v) => v,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "canonical_ir is required" })),
            )
        }
    };
    let ir: abe_ir::CanonicalIrPackage = match serde_json::from_value(ir_value) {
        Ok(ir) => ir,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("invalid canonical ir: {e}") })),
            )
        }
    };
    let report = Validator::builtin().validate(&ir);
    let response = ValidationJobResponse {
        job_id: format!("job:validate:{id}"),
        passed: report.passed(),
        diagnostics: report.diagnostics().iter().map(diagnostic_to_dto).collect(),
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
    State(_state): State<ApiState>,
    Path(id): Path<String>,
    body: Option<Json<serde_json::Value>>,
) -> (StatusCode, Json<serde_json::Value>) {
    let ir_value = match body.and_then(|Json(v)| v.get("canonical_ir").cloned()) {
        Some(v) => v,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "canonical_ir is required" })),
            )
        }
    };
    let ir: abe_ir::CanonicalIrPackage = match serde_json::from_value(ir_value) {
        Ok(ir) => ir,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("invalid canonical ir: {e}") })),
            )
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
        Some(contract) => (
            StatusCode::CREATED,
            Json(json!({
                "project_id": id,
                "contract": serde_json::to_value(&contract).unwrap_or_else(|_| json!({})),
                "manifest": serde_json::to_value(&result.manifest).unwrap_or_else(|_| json!({})),
            })),
        ),
        None => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "error": "compilation gate denied the release",
                "reasons": result.gate_reasons,
            })),
        ),
    }
}

async fn conformance_check(
    State(_state): State<ApiState>,
    Json(payload): Json<serde_json::Value>,
) -> (StatusCode, Json<serde_json::Value>) {
    let contract_value = match payload.get("contract") {
        Some(v) => v.clone(),
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "contract is required" })),
            )
        }
    };
    let contract: RuntimeContract = match serde_json::from_value(contract_value) {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("invalid contract: {e}") })),
            )
        }
    };
    let events: Vec<abe_conformance::RuntimeEvent> = payload
        .get("events")
        .cloned()
        .map(|v| serde_json::from_value(v).unwrap_or_default())
        .unwrap_or_default();
    let evidence: Vec<abe_evidence::EvidenceEnvelope> = payload
        .get("evidence")
        .cloned()
        .map(|v| serde_json::from_value(v).unwrap_or_default())
        .unwrap_or_default();

    let report = ConformanceEngine::new().check(&contract, &events, &evidence);
    (
        StatusCode::OK,
        Json(serde_json::to_value(&report).unwrap_or_else(|_| json!({}))),
    )
}

async fn get_job(Path(job_id): Path<String>) -> Json<serde_json::Value> {
    let response = JobResponse {
        job_id,
        status: "unknown".to_string(),
        result_ref: None,
        diagnostics: Vec::new(),
    };
    Json(serde_json::to_value(response).unwrap_or_else(|_| json!({})))
}
