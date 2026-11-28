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
use abe_conformance::{ConformanceEngine, InlinePayloadRepository};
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
    let (status, body) = conformance_report(&payload);
    (status, Json(body))
}

/// REST 入口不接受客户端指定的文件系统路径（`payload_root`）。
///
/// 理由：按请求体给出的路径读服务器文件，等于把「任意文件读取」暴露给 API
/// 调用方；载荷根目录属于部署侧配置，不能由请求决定。需要完整性闭环的调用方
/// 改为把载荷随请求内联传入（`payloads`），语义与 CLI 的 `--payload-root` 一致：
/// 提供载荷 → 重算 `integrity_digest`（`ABE-CONF-016`）；不提供 → 在
/// `assurance_note` 中显式披露未重算。
const PAYLOAD_ROOT_REJECTED: &str = "payload_root is not accepted over REST: the API does not read \
     server-side paths chosen by the caller (that would expose arbitrary file reads). Send `payloads` \
     instead — an object mapping payload_ref to the payload text, so integrity_digest can be \
     re-verified without filesystem access";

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
                // 空对象等价于「没给载荷」，但会让调用方误以为已经校验过摘要。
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

async fn get_job(Path(job_id): Path<String>) -> Json<serde_json::Value> {
    let response = JobResponse {
        job_id,
        status: "unknown".to_string(),
        result_ref: None,
        diagnostics: Vec::new(),
    };
    Json(serde_json::to_value(response).unwrap_or_else(|_| json!({})))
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

    /// 未提供载荷的请求体（信封层检查）。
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

    /// 正向对照用的载荷：取自 `digest-matching-payload/`，即 `evidence.json`
    /// 声明的 `integrity_digest` 真正覆盖的字节。fixture 变更时用例随之变化，
    /// 不写字面量，避免测试与 fixture 漂移。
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

    /// AC2：`payload_root` 被明确拒绝，并说明替代做法。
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
            "错误信息必须说明拒绝原因与替代做法，实际：{error}"
        );
    }

    /// AC2 + AC3：内联载荷 → 重算摘要，改写过的载荷判违规。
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
            "改写过的载荷必须报 ABE-CONF-016，实际诊断：{:?}",
            codes(&response)
        );
    }

    /// AC2：未提供载荷 → 披露摘要未重算，不得凭空判违规。
    #[test]
    fn absent_payloads_disclose_unverified_digest() {
        let (status, response) = conformance_report(&request());
        assert_eq!(status, StatusCode::OK);
        assert!(
            !codes(&response).iter().any(|code| code == "ABE-CONF-016"),
            "未提供载荷时不该报摘要不符，实际诊断：{:?}",
            codes(&response)
        );
        let note = response
            .get("assurance_note")
            .and_then(|value| value.as_str())
            .expect("assurance_note is present");
        assert!(
            note.contains("NOT re-verified"),
            "未提供载荷时必须披露摘要未重算，实际：{note}"
        );
    }

    /// AC4：反向保证 —— 声明摘要覆盖的字节不得被判伪造。
    #[test]
    fn digest_matching_payload_is_conformant() {
        let mut body = request();
        body["payloads"] = json!({
            "payload/capability.json": digest_matching_payload_text("capability.json"),
            "payload/acceptance.json": digest_matching_payload_text("acceptance.json"),
            // `ev-tool-1` 声明的摘要覆盖的正是这份内容
            "payload/tool-result.json": digest_matching_payload_text("tool-result.json"),
        });
        let (status, response) = conformance_report(&body);
        assert_eq!(status, StatusCode::OK);
        assert!(
            !codes(&response).iter().any(|code| code == "ABE-CONF-016"),
            "载荷与声明摘要一致时不得报伪造，实际诊断：{:?}",
            codes(&response)
        );
        assert_eq!(
            response.get("status").and_then(|value| value.as_str()),
            Some("CONFORMANT")
        );
    }

    /// `payloads` 的形状错误必须显式拒绝，不能静默退化成「未提供载荷」。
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
                "`payloads = {invalid}` 应被拒绝"
            );
            assert!(
                response.get("error").is_some(),
                "拒绝时必须给出错误说明，`payloads = {invalid}`"
            );
        }
    }

    /// 路由级验证：请求真的走 `/v1/conformance/checks` 这条路由。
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

    /// 路由级：伪造载荷 → HTTP 200 + `NON_CONFORMANT` + `ABE-CONF-016`。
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
            "HTTP 路径也必须报 ABE-CONF-016，实际诊断：{:?}",
            codes(&response)
        );
    }

    /// 路由级：`payload_root` → HTTP 400，且错误说明指向 `payloads`。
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
            "错误信息必须说明拒绝原因与替代做法，实际：{error}"
        );
    }
}
