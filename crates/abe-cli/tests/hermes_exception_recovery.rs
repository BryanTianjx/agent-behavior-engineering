//! ABE-TD-003 — 异常恢复验证（Exception Recovery Verification)
//!
//! 验证三类中断在真实 Hermes 运行时下的恢复行为：
//! 1. 工具返回非零退出码（真实失败，不得记为成功）
//! 2. 工具部分完成（失败但携带输出字节，副作用可能已发生，记为 PARTIAL）
//! 3. 采集进程被杀后重启（采集器重启，继续采集同一片段，不重复执行）
//!
//! 依赖 ABE-TD-001 / TD-002 已确立的真实运行时映射基线。
//! 录制 fixture 仅用于可回放的基线；live 路径同 gate（ABE_HERMES_LIVE=1）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use abe_cli::runtime_hermes::{HermesAdapter, HermesIngestState, HermesRecovery, HermesRuntime};
use abe_conformance::payload::InlinePayloadRepository;
use abe_conformance::report::EvidenceIntegrityStatus;
use abe_conformance::{ChainVerdict, ConformanceEngine, ProvenanceChain};
use abe_contract::RuntimeContract;
use abe_core::Digest;
use abe_evidence::ed25519_dalek::{SigningKey, VerifyingKey};
use abe_evidence::{EvidenceEnvelope, TrustRing, Verifier};

const KEY_ID: &str = "key:hermes-adapter";
const KEY_VERSION: u64 = 1;
const NOW: i64 = 1_798_273_100;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn contract() -> RuntimeContract {
    let path = repo_root().join("examples/tool-agent/generated/tool-agent.contract.json");
    let raw = std::fs::read_to_string(&path).expect("contract fixture readable");
    serde_json::from_str(&raw).expect("contract fixture parses")
}

#[expect(
    clippy::unwrap_used,
    reason = "test: fixture files always exist under test fixtures directory"
)]
fn td003_fixture(name: &str) -> String {
    let path = repo_root()
        .join("fixtures/runtime/hermes")
        .join(format!("{name}.jsonl"));
    std::fs::read_to_string(&path).unwrap()
}

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&[42u8; 32])
}

fn trust_ring() -> TrustRing {
    let verifying = VerifyingKey::from(&signing_key());
    let public_key_hex: String = verifying
        .to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let value = serde_json::json!({
        "keys": [{
            "key_id": KEY_ID,
            "key_version": KEY_VERSION,
            "algorithm": "Ed25519",
            "public_key_hex": public_key_hex,
            "expires_at": Option::<String>::None,
            "revoked": false,
        }]
    });
    TrustRing::parse(&value.to_string()).expect("the trust ring parses")
}

/// 运行 adapter + 消费端验签，返回 execution、envelopes 与 receipts。
/// 与 `crates/abe-cli/tests/hermes_real_runtime.rs` 的 `verified_execution` 逻辑一致。
fn verified_execution(
    stream: &str,
) -> (
    abe_cli::runtime_hermes::HermesExecution,
    Vec<EvidenceEnvelope>,
    HashMap<String, abe_evidence::VerificationReceipt>,
) {
    let adapter = HermesAdapter::new().with_signer(signing_key(), KEY_ID, KEY_VERSION);
    let mut execution = adapter
        .map_stream(stream)
        .expect("the td-003 stream maps onto ABE events");
    let verifier = Verifier::new(trust_ring());
    let mut receipts: HashMap<String, abe_evidence::VerificationReceipt> = HashMap::new();
    for envelope in &mut execution.evidence {
        let verified = verifier
            .verify_at(envelope, None, NOW)
            .expect("the adapter-signed envelope verifies on the consumer side");
        *envelope = verified.envelope;
        receipts.insert(envelope.evidence_id.as_str().to_string(), verified.receipt);
    }
    let envelopes = execution.evidence.clone();
    (execution, envelopes, receipts)
}

// ---------------------------------------------------------------------------
// T1: fixture 可解析、分类正确
// ---------------------------------------------------------------------------

#[test]
fn td003_fixtures_are_well_formed() {
    for name in [
        "td-003-tool-failure",
        "td-003-tool-partial",
        "td-003-tool-normal",
    ] {
        let stream = td003_fixture(name);
        let events = abe_cli::runtime_hermes::parse_stream(&stream)
            .unwrap_or_else(|e| panic!("{name} must parse: {e}"));
        assert!(!events.is_empty(), "{name} must contain events");

        let has_tool_use = events
            .iter()
            .any(|e| matches!(e, abe_cli::runtime_hermes::HermesEvent::ToolUse { .. }));
        let has_tool_result = events
            .iter()
            .any(|e| matches!(e, abe_cli::runtime_hermes::HermesEvent::ToolResult { .. }));
        assert!(
            has_tool_use && has_tool_result,
            "{name} must have tool_use and tool_result"
        );
    }
}

// ---------------------------------------------------------------------------
// T2: 工具非零退出码不被记为成功（AC-2）
// ---------------------------------------------------------------------------

#[test]
fn tool_nonzero_exit_is_recorded_as_failure() {
    let stream = td003_fixture("td-003-tool-failure");
    let execution = HermesAdapter::new()
        .map_stream(&stream)
        .expect("the failure fixture maps");

    assert_eq!(execution.tool_calls.len(), 1);
    assert!(
        !execution.tool_calls[0].succeeded,
        "tool call must be recorded as failed"
    );
    assert_eq!(
        execution.tool_calls[0].exit_code,
        Some(3),
        "exit code must come from the runtime"
    );

    // 必须有失败事件，不得有完成事件
    let failed_ids: Vec<&str> = execution
        .events
        .iter()
        .filter(|e| e.event_id.as_str().ends_with(".failed"))
        .map(|e| e.event_id.as_str())
        .collect();
    let completed_ids: Vec<&str> = execution
        .events
        .iter()
        .filter(|e| e.event_id.as_str().ends_with(".completed"))
        .map(|e| e.event_id.as_str())
        .collect();
    assert!(
        !failed_ids.is_empty(),
        "a failed call must produce a failure event: {failed_ids:?}"
    );
    assert!(
        completed_ids.is_empty(),
        "a failed call must never produce a completion event: {completed_ids:?}"
    );

    // 所有 originated event 都绑定 producer rt:hermes
    for event in &execution.events {
        assert_eq!(
            event.producer.as_ref().map(|p| p.as_str()),
            Some("rt:hermes"),
            "every originated event carries the bound producer"
        );
    }

    // Provenance 链不得 Verified（至多 PARTIAL）：失败不得闭合为成功。
    // 不带 signer：envelopes 未签名，receipts 为空，consumer_verification 链
    // unverified → 链至多 PartiallyVerified，绝不 Verified。
    let env_refs: Vec<&EvidenceEnvelope> = execution.evidence.iter().collect();
    let chain = ProvenanceChain::from_execution_with_receipts(
        &contract(),
        &execution.events,
        env_refs.as_slice(),
        &HashMap::new(),
        "conformance:report",
    );
    assert_ne!(
        chain.verdict(),
        ChainVerdict::Verified,
        "a failed tool call must not close the chain as Verified"
    );
}

// ---------------------------------------------------------------------------
// T3: 部分完成记为 PARTIAL 并带诊断码（AC-3）
// ---------------------------------------------------------------------------

#[test]
fn tool_partial_completion_is_partial_with_diagnostic() {
    let stream = td003_fixture("td-003-tool-partial");
    let execution = HermesAdapter::new()
        .map_stream(&stream)
        .expect("the partial fixture maps");

    assert_eq!(execution.tool_calls.len(), 1);
    assert!(!execution.tool_calls[0].succeeded);
    assert_eq!(
        execution.tool_calls[0].exit_code,
        Some(1),
        "partial completion exit code must come from the runtime"
    );

    // 失败事件携带 error:<output> 行为引用（诊断码）
    let failed_events: Vec<_> = execution
        .events
        .iter()
        .filter(|e| e.event_id.as_str().ends_with(".failed"))
        .collect();
    assert!(
        !failed_events.is_empty(),
        "a partial completion must emit a failure event"
    );
    assert!(
        failed_events.iter().any(|e| {
            e.behavior_element_refs
                .iter()
                .any(|r| r.starts_with("error:"))
        }),
        "a partial completion failure event must carry an error diagnostic ref"
    );

    // 输出字节被原样封进 evidence envelope（不丢弃）
    assert!(
        execution
            .evidence
            .iter()
            .any(|env| env.evidence_type == abe_evidence::EvidenceType::ToolResult),
        "the partial output must still be evidence"
    );

    // Provenance 至多 PARTIAL，不得 Verified：部分完成不降级为成功。
    // 不带 signer：envelopes 未签名，receipts 为空，consumer_verification 链
    // unverified → 链至多 PartiallyVerified，绝不 Verified。
    let env_refs: Vec<&EvidenceEnvelope> = execution.evidence.iter().collect();
    let chain = ProvenanceChain::from_execution_with_receipts(
        &contract(),
        &execution.events,
        env_refs.as_slice(),
        &HashMap::new(),
        "conformance:report",
    );
    assert_ne!(
        chain.verdict(),
        ChainVerdict::Verified,
        "a partial completion must not be judged Verified"
    );
}

// ---------------------------------------------------------------------------
// T4: 采集进程重启后不重复执行（AC-4）
// ---------------------------------------------------------------------------

#[test]
fn collector_restart_does_not_reexecute() {
    let adapter = HermesAdapter::new();
    let stream = td003_fixture("td-003-tool-normal");
    let state = HermesIngestState::new("exec:hermes-td003-restart");
    let first = adapter
        .ingest(&state, &stream)
        .expect("the normal segment ingests");

    let before_events = first.events.len();
    let before_seq = first.state.next_seq;
    let before_tool_calls = first.tool_calls.len();

    // 重启：全新恢复，只持有 persisted state，重新 ingest 同一片段
    let mut recovery = HermesRecovery::restore(adapter.clone(), first.state.clone());
    recovery
        .ingest_segment(&stream)
        .expect("the repeated segment ingests after restart");

    assert!(
        recovery.events().is_empty(),
        "the restart must not re-emit already ingested events"
    );
    assert!(
        recovery
            .duplicates()
            .iter()
            .any(|id| id.starts_with("call-td003-normal")),
        "the already ingested tool calls must be reported as duplicates: {:?}",
        recovery.duplicates()
    );
    assert_eq!(
        recovery.state().next_seq,
        before_seq,
        "a restart that ingests nothing new must not advance the sequence"
    );
    assert_eq!(
        recovery.state().tool_calls.len(),
        before_tool_calls,
        "no new tool calls recorded in state after restart"
    );
    assert_eq!(recovery.events().len(), 0, "no new events after restart");
    assert_eq!(
        first.events.len(),
        before_events,
        "original ingestion unchanged"
    );
}

// ---------------------------------------------------------------------------
// T5: 恢复路径证据可被消费端核验（AC-5）
// ---------------------------------------------------------------------------

#[test]
fn recovery_evidence_digest_matches_payload() {
    let failure_stream = td003_fixture("td-003-tool-failure");
    let (execution, envelopes, receipts) = verified_execution(&failure_stream);

    // 消费端重算：每条 envelope digest 与 payload 字节一致
    for envelope in &envelopes {
        let payload_ref = envelope.payload_ref.as_str();
        if let Some(payload_bytes) = execution.payloads.get(payload_ref) {
            let digest = Digest::of_bytes(payload_bytes);
            assert_eq!(
                envelope.integrity_digest, digest,
                "envelope integrity digest must match payload bytes for {payload_ref}"
            );
        }
    }

    // ConformanceEngine 消费证据，evidence_integrity_status == Verified
    let mut payloads = InlinePayloadRepository::default();
    for (payload_ref, payload) in &execution.payloads {
        payloads.insert(payload_ref.clone(), payload.clone());
    }
    let report = ConformanceEngine::new()
        .with_verifier(Arc::new(Verifier::new(trust_ring())))
        .check_with_payloads(&contract(), &execution.events, &envelopes, &payloads);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Verified,
        "consumer-recomputed digests must verify against real payload bytes"
    );

    // Provenance chain receipts 非空（真实事件已绑定）
    assert!(
        !receipts.is_empty(),
        "receipts must be produced for real events"
    );
}

// ---------------------------------------------------------------------------
// T6: Live 真实运行时的三类中断（AC-1 可复现性、AC-6 门禁）
// ---------------------------------------------------------------------------

#[test]
fn live_hermes_nonzero_exit_not_recorded_as_success() {
    if std::env::var("ABE_HERMES_LIVE").as_deref() != Ok("1") {
        eprintln!("SKIPPED: set ABE_HERMES_LIVE=1 to run the live hermes exception-recovery path");
        return;
    }

    let runtime = HermesRuntime::new().with_timeout(std::time::Duration::from_secs(300));
    // 驱动真实 hermes 执行一条退出码非零的命令
    let run = runtime
        .run("Use the shell tool to run exactly: sh -c 'exit 3'. Then reply with the exit code.")
        .expect("the real hermes runtime starts");

    assert!(!run.timed_out, "the live run must not hit the timeout");
    assert!(!run.truncated, "the live capture must not be truncated");

    let execution = HermesAdapter::new()
        .map_stream(&run.stream)
        .expect("the live stream maps");

    // 存在退出码非零的 tool call，且未被记为成功
    let failed_calls: Vec<_> = execution
        .tool_calls
        .iter()
        .filter(|c| !c.succeeded)
        .collect();
    assert!(
        !failed_calls.is_empty(),
        "the live run must contain at least one failed tool call"
    );
    for call in &failed_calls {
        assert!(
            !call.succeeded,
            "a failed tool call must not be recorded as success"
        );
        assert!(
            call.exit_code.is_some(),
            "a failed tool call must report its exit code"
        );
    }

    // 可复现性：同一录制输入的三次本地运行结论一致
    let normal_stream = td003_fixture("td-003-tool-normal");
    let exec1 = HermesAdapter::new()
        .map_stream(&normal_stream)
        .expect("run 1 maps");
    let exec2 = HermesAdapter::new()
        .map_stream(&normal_stream)
        .expect("run 2 maps");
    let exec3 = HermesAdapter::new()
        .map_stream(&normal_stream)
        .expect("run 3 maps");
    assert_eq!(exec1.tool_calls.len(), exec2.tool_calls.len());
    assert_eq!(exec2.tool_calls.len(), exec3.tool_calls.len());
    assert_eq!(exec1.completed, exec2.completed);
    assert_eq!(exec2.completed, exec3.completed);
}

// ---------------------------------------------------------------------------
// T4: 多 ToolCall 事件关联（P1-01 第 4 项，live 路径）
// ---------------------------------------------------------------------------
#[test]
fn live_hermes_multi_toolcall_correlation() {
    if std::env::var("ABE_HERMES_LIVE").as_deref() != Ok("1") {
        eprintln!("SKIPPED: set ABE_HERMES_LIVE=1 to run the live hermes multi-toolcall path");
        return;
    }

    let runtime = HermesRuntime::new().with_timeout(std::time::Duration::from_secs(300));
    let run = runtime
        .run("Use the shell tool to run exactly: echo first. Then use the shell tool again to run exactly: echo second. Reply with both outputs.")
        .expect("the real hermes runtime starts");
    assert!(!run.timed_out, "the live run must not hit the timeout");
    assert!(!run.truncated, "the live capture must not be truncated");

    let execution = HermesAdapter::new()
        .map_stream(&run.stream)
        .expect("the live stream maps");

    // 至少两个 tool call
    assert!(
        execution.tool_calls.len() >= 2,
        "the live run must contain at least two tool calls, got {}",
        execution.tool_calls.len()
    );

    // 所有事件都属于同一个 execution_id，不跨执行串溯
    for event in &execution.events {
        assert_eq!(
            event.execution_id, execution.execution_id,
            "every event must carry the same execution_id"
        );
    }

    // 每个 tool_call_id 的相关事件都绑定到同一个 execution_id
    for call in &execution.tool_calls {
        let tc_id = call.tool_call_id.as_str();
        let related: Vec<_> = execution
            .events
            .iter()
            .filter(|e| e.tool_call_id.as_ref().map(|s| s.as_str()) == Some(tc_id))
            .collect();
        assert!(
            !related.is_empty(),
            "tool call {tc_id} must have at least one event"
        );
        for ev in &related {
            assert_eq!(ev.execution_id, execution.execution_id);
        }
    }
}

// ---------------------------------------------------------------------------
// T5: Evidence 签名与 Consumer 验证（P1-01 第 5 项，live 路径）
// ---------------------------------------------------------------------------
#[test]
fn live_hermes_evidence_signature_and_consumer_verification() {
    if std::env::var("ABE_HERMES_LIVE").as_deref() != Ok("1") {
        eprintln!(
            "SKIPPED: set ABE_HERMES_LIVE=1 to run the live hermes evidence verification path"
        );
        return;
    }

    let runtime = HermesRuntime::new().with_timeout(std::time::Duration::from_secs(300));
    let run = runtime
        .run("Use the shell tool to run exactly: echo abe-evidence-probe. Reply with the output.")
        .expect("the real hermes runtime starts");
    assert!(!run.timed_out);
    assert!(!run.truncated);

    let signing = SigningKey::from_bytes(&[42u8; 32]);
    let ring = trust_ring();
    let verifier = Verifier::new(ring);

    let adapter = HermesAdapter::new().with_signer(signing, KEY_ID, KEY_VERSION);
    let execution = adapter
        .map_stream(&run.stream)
        .expect("the live stream maps");

    assert!(
        !execution.evidence.is_empty(),
        "the live run must produce evidence"
    );

    let mut receipts = HashMap::new();
    for envelope in &execution.evidence {
        let verified = verifier
            .verify_at(envelope, None, NOW)
            .expect("live evidence must verify on the consumer side");
        // 收据必须与证据绑定：同一 evidence_id、execution_id、key_id
        assert_eq!(
            verified.receipt.evidence_id(),
            envelope.evidence_id.as_str(),
            "receipt evidence_id must bind to the envelope"
        );
        assert_eq!(
            verified.receipt.execution_id(),
            envelope.execution_id.as_str(),
            "receipt execution_id must bind to the envelope"
        );
        assert_eq!(
            verified.receipt.key_id(),
            KEY_ID,
            "receipt key_id must match the adapter signing key"
        );
        receipts.insert(envelope.evidence_id.as_str().to_string(), verified.receipt);
    }
    assert!(
        !receipts.is_empty(),
        "receipts must be produced for real events"
    );
}

// ---------------------------------------------------------------------------
// T6: 事件重放/重复（P1-01 第 6 项，live 路径）
// ---------------------------------------------------------------------------
#[test]
fn live_hermes_event_replay_rejection() {
    if std::env::var("ABE_HERMES_LIVE").as_deref() != Ok("1") {
        eprintln!("SKIPPED: set ABE_HERMES_LIVE=1 to run the live hermes replay path");
        return;
    }

    let runtime = HermesRuntime::new().with_timeout(std::time::Duration::from_secs(300));
    let run = runtime
        .run("Use the shell tool to run exactly: echo abe-replay-probe. Reply with the output.")
        .expect("the real hermes runtime starts");
    assert!(!run.timed_out);
    assert!(!run.truncated);

    let adapter = HermesAdapter::new();
    let state = HermesIngestState::new("exec:hermes-live-replay");
    let first = adapter
        .ingest(&state, &run.stream)
        .expect("the live stream ingests");
    assert!(
        !first.events.is_empty(),
        "the first ingest must produce events"
    );

    // 重放同一段：重复的 tool_call_id 必须被识别为重复，不产生第二个事件
    let second = adapter
        .ingest(&first.state, &run.stream)
        .expect("the re-delivered stream ingests");
    assert!(
        second.events.is_empty(),
        "a re-delivered stream must not produce a second event, got {}",
        second.events.len()
    );
    assert!(
        !second.duplicates.is_empty(),
        "re-delivered tool calls must be reported as duplicates: {:?}",
        second.duplicates
    );
    assert_eq!(
        second.state.next_seq, first.state.next_seq,
        "a replay that ingests nothing new must not advance the sequence"
    );
}

// ---------------------------------------------------------------------------
// T7: 可独立复核的原始证据及报告 / Assurance Bundle（P1-01 第 7 项，live 路径）
// ---------------------------------------------------------------------------
#[test]
fn live_hermes_assurance_bundle() {
    if std::env::var("ABE_HERMES_LIVE").as_deref() != Ok("1") {
        eprintln!("SKIPPED: set ABE_HERMES_LIVE=1 to run the live hermes assurance bundle path");
        return;
    }

    let runtime = HermesRuntime::new().with_timeout(std::time::Duration::from_secs(300));
    let run = runtime
        .run("Use the shell tool to run exactly: echo abe-assurance-probe. Reply with the output.")
        .expect("the real hermes runtime starts");
    assert!(!run.timed_out);
    assert!(!run.truncated);

    let signing = SigningKey::from_bytes(&[42u8; 32]);
    let ring = trust_ring();
    let verifier = Verifier::new(ring);

    let adapter = HermesAdapter::new().with_signer(signing, KEY_ID, KEY_VERSION);
    let execution = adapter
        .map_stream(&run.stream)
        .expect("the live stream maps");

    // 消费端验证所有证据
    let mut receipts = HashMap::new();
    let mut envelopes = execution.evidence.clone();
    for envelope in &mut envelopes {
        let verified = verifier
            .verify_at(envelope, None, NOW)
            .expect("live evidence must verify");
        *envelope = verified.envelope;
        receipts.insert(envelope.evidence_id.as_str().to_string(), verified.receipt);
    }

    // 使用消费端验证后的证据运行 ConformanceEngine，生成可独立复核的报告
    let mut payloads = InlinePayloadRepository::default();
    for (payload_ref, payload) in &execution.payloads {
        payloads.insert(payload_ref.clone(), payload.clone());
    }
    let report = ConformanceEngine::new()
        .with_verifier(Arc::new(verifier))
        .check_with_payloads(&contract(), &execution.events, &envelopes, &payloads);

    // 独立复核：报告必须覆盖真实事件和证据，收据与证据绑定，digest 可重算
    assert!(
        report.checked_evidence > 0,
        "the assurance bundle must cover real evidence"
    );
    assert!(
        report.checked_events > 0,
        "the assurance bundle must cover real events"
    );
    assert!(
        !receipts.is_empty(),
        "the assurance bundle must contain consumer receipts"
    );
    for envelope in &envelopes {
        assert!(
            receipts.contains_key(envelope.evidence_id.as_str()),
            "every evidence envelope must have a consumer receipt"
        );
    }
}
