//! `abe-api` 集成测试：REST 路由、DTO 与认证边界的端到端行为。
//!
//! 测试通过真实 TCP 连接访问 `router()` 启动的 axum 服务（不引入额外测试依赖），
//! 因此覆盖「HTTP 请求 → 路由 → handler → 序列化响应」全链路。
//!
//! 覆盖三类用例：
//! - 正向：健康检查、项目创建幂等、合法 IR 通过验证；
//! - 负向：非法项目标识、缺失 / 非法 IR、终态出边必须返回 4xx，不得静默成功；
//! - 边界：未知路由 404、未知任务查询、缺少请求体。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use abe_api::dto::{diagnostic_to_dto, parse_project_id, CreateProjectRequest, JobResponse};
use abe_api::{router, ApiState};
use serde_json::{json, Value};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

/// 读取合法样例（fixtures/valid 下的合法 IR 包）。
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

/// 发送一个 HTTP/1.1 请求并返回 (状态码, 响应体)。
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
    assert_eq!(first, second, "重复导入必须返回同一个 project_id");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn negative_create_project_rejects_illegal_identifier() {
    let addr = spawn_server().await;
    let payload = json!({"project_id": "bad id", "name": "Bad"}).to_string();

    let (status, body) = call(addr, "POST", "/v1/projects", Some(payload)).await;

    assert_eq!(status, 400, "非法标识必须是 400，而不是默认成功");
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

    assert_eq!(status, 200, "合法 IR 必须返回 200：{body}");
    let value: Value = serde_json::from_str(&body).expect("validation body is json");
    assert_eq!(value["passed"], json!(true));
    assert_eq!(value["job_id"], json!("job:validate:tool-agent"));
    assert_eq!(value["diagnostics"], Value::Null, "无诊断时字段应被省略");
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

    assert_eq!(status, 422, "语义错误必须返回 422：{body}");
    let value: Value = serde_json::from_str(&body).expect("validation body is json");
    assert_eq!(value["passed"], json!(false));
    let diagnostics = value["diagnostics"].as_array().expect("diagnostics array");
    assert!(
        diagnostics
            .iter()
            .any(|d| d["code"] == json!("ABE-SEM-002")),
        "必须报告终态出边（ABE-SEM-002）：{diagnostics:?}"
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
    assert_eq!(status, 400, "缺少 canonical_ir 必须是 400");
    assert!(body.contains("canonical_ir is required"), "实际：{body}");

    let payload = json!({"canonical_ir": {"package_id": "pkg:broken"}}).to_string();
    let (status, body) = call(
        addr,
        "POST",
        "/v1/projects/tool-agent/validate",
        Some(payload),
    )
    .await;
    assert_eq!(status, 400, "结构不完整的 IR 必须是 400");
    assert!(body.contains("invalid canonical ir"), "实际：{body}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn boundary_get_job_returns_unknown_instead_of_fabricating_success() {
    let addr = spawn_server().await;

    let (status, body) = call(addr, "GET", "/v1/jobs/job:1", None).await;

    assert_eq!(status, 200);
    let response: JobResponse = serde_json::from_str(&body).expect("job response is json");
    assert_eq!(response.job_id, "job:1");
    assert_eq!(response.status, "unknown");
    assert!(response.result_ref.is_none());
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
    assert_eq!(status, 400, "缺少 canonical_ir 时不得生成契约");
    assert!(body.contains("canonical_ir is required"), "实际：{body}");

    let (status, body) = call(
        addr,
        "POST",
        "/v1/conformance/checks",
        Some("{}".to_string()),
    )
    .await;
    assert_eq!(status, 400, "缺少 contract 时不得判定符合性");
    assert!(body.contains("contract is required"), "实际：{body}");
}

#[test]
fn positive_dto_round_trip_and_project_id_parsing() {
    let request = CreateProjectRequest {
        project_id: "tool-agent".to_string(),
        name: "Tool Agent".to_string(),
        canonical_ir: None,
    };
    let json = serde_json::to_string(&request).expect("serialize request");
    assert!(!json.contains("canonical_ir"), "None 字段必须被省略");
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
