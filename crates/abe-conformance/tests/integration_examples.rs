//! 集成样例验收测试（ABE-ENG-001 §7.2 Runtime Contract、§7.3 Evidence Envelope、§11 信任边界）。
//!
//! 目标：`integrations/` 下的接入样例必须**真的能被 ABE 自己的解析器接受**，
//! 而不是"看起来像 JSON"。
//!
//! 逐条对应 E6 验收标准：
//! 1. 五个接入目录各自有 `README.md` / `events.example.json` / `evidence.example.json`
//!    （另含 `capability-declaration.md` 与载荷目录，见 `integrations/README.md`）；
//! 2. 每份 README 含 `## capability-declaration` 段；
//! 3. 样例用 `abe_conformance::RuntimeEvent` 与 `abe_evidence::EvidenceEnvelope` 解析成功；
//! 4. 样例的 `integrity_digest` 与随仓载荷字节一致（摘要不是编造的），
//!    且参考 Runtime 的样例在给定契约下判为 `CONFORMANT`。
//!
//! 另外两条"不得伪装"的断言：
//! - 声明里 `enforced_features` 与 `declared_unenforced_features` 不重叠且恰好覆盖特性词表；
//! - 没有接入实现的目录（codex / hermes / claude / generic）**不得**声明任何 `enforced` 特性。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use abe_conformance::{
    timeline, ConformanceEngine, ConformanceStatus, DirectoryPayloadRepository, PayloadRepository,
    RuntimeEvent,
};
use abe_contract::{RuntimeCompatibility, RuntimeContract};
use abe_core::{Digest, StableId};
use abe_evidence::{EvidenceEnvelope, TrustPolicy};

/// 五个接入目录。
const INTEGRATION_DIRS: &[&str] = &["codex", "hermes", "claude", "generic", "runtime-contract"];

/// 目录 -> 声明里的 `runtime_id`。
const RUNTIME_IDS: &[(&str, &str)] = &[
    ("codex", "codex"),
    ("hermes", "hermes"),
    ("claude", "claude"),
    ("generic", "my-runtime"),
    ("runtime-contract", "reference"),
];

/// 尚无接入实现、因此不得声明任何 `enforced` 特性的目录。
const UNIMPLEMENTED_DIRS: &[&str] = &["codex", "hermes", "claude", "generic"];

/// Contract Feature 词表（与 `integrations/README.md` 一致）。
///
/// 扩展词表时必须同时改这里的常量与文档，否则声明无法通过覆盖性校验。
const FEATURE_UNIVERSE: &[&str] = &[
    "state_machine",
    "action_authorization",
    "capability_check",
    "retry_timeout_policies",
    "evidence_requirements",
    "prohibited_behaviors",
    "ir_traceability",
    "contract_integrity",
    "evidence_integrity",
    "trust_ceiling",
];

const CONTRACT_JSON: &str =
    include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn integration_dir(name: &str) -> PathBuf {
    repo_root().join("integrations").join(name)
}

fn read_integration_file(name: &str, file: &str) -> String {
    let path = integration_dir(name).join(file);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: 读取 {file} 失败: {e}", path.display()))
}

/// 从 markdown 中取出第一个 ```json 代码块。
fn first_json_block(markdown: &str) -> String {
    let mut in_block = false;
    let mut body: Vec<&str> = Vec::new();
    for line in markdown.lines() {
        if in_block {
            if line.trim_start().starts_with("```") {
                return body.join("\n");
            }
            body.push(line);
            continue;
        }
        if line.trim_start().starts_with("```json") {
            in_block = true;
        }
    }
    assert!(in_block, "markdown 中没有 ```json 代码块");
    panic!("```json 代码块没有闭合");
}

fn shipped_contract() -> RuntimeContract {
    serde_json::from_str(CONTRACT_JSON).expect("随仓契约可解析")
}

#[test]
fn every_integration_dir_ships_the_required_assets() {
    for name in INTEGRATION_DIRS {
        let dir = integration_dir(name);
        assert!(dir.is_dir(), "{}: 接入目录必须存在", dir.display());
        for required in [
            "README.md",
            "events.example.json",
            "evidence.example.json",
            "capability-declaration.md",
        ] {
            let path = dir.join(required);
            assert!(path.is_file(), "{}: 缺少必需文件 {required}", dir.display());
            let size = std::fs::metadata(&path)
                .unwrap_or_else(|e| panic!("{}: 读元数据失败: {e}", path.display()))
                .len();
            assert!(size > 0, "{}: {required} 不得为空", path.display());
        }
        // 载荷目录：证据摘要必须能对字节重算，因此载荷必须随仓。
        let payload_dir = dir.join("payload");
        assert!(
            payload_dir.is_dir(),
            "{}: 缺少 payload/ 目录（证据摘要无法重算）",
            dir.display()
        );
        let payload_count = std::fs::read_dir(&payload_dir)
            .unwrap_or_else(|e| panic!("{}: 读目录失败: {e}", payload_dir.display()))
            .count();
        assert!(
            payload_count > 0,
            "{}: payload/ 为空",
            payload_dir.display()
        );
    }
}

/// 验收标准 2：每份 README 都必须有 capability-declaration 段。
#[test]
fn readmes_declare_the_capability_section() {
    for name in INTEGRATION_DIRS {
        let readme = read_integration_file(name, "README.md");
        assert!(
            readme.contains("## capability-declaration"),
            "integrations/{name}/README.md 缺少 `## capability-declaration` 段"
        );
        // 段内必须真的提到强制/未强制的区分，而不是只有一个标题。
        assert!(
            readme.contains("enforced_features") || readme.contains("enforced"),
            "integrations/{name}/README.md 的 capability-declaration 段未声明强制特性"
        );
    }
}

/// 验收标准 3：五份样例（事件 + 证据）都能被 ABE 自己的解析器接受。
#[test]
fn samples_parse_with_abe_parsers() {
    for name in INTEGRATION_DIRS {
        let raw_events = read_integration_file(name, "events.example.json");
        let events: Vec<abe_conformance::RuntimeEvent> = serde_json::from_str(&raw_events)
            .unwrap_or_else(|e| panic!("integrations/{name}/events.example.json 解析失败: {e}"));
        assert!(
            !events.is_empty(),
            "integrations/{name}/events.example.json 不得为空数组"
        );

        let raw_evidence = read_integration_file(name, "evidence.example.json");
        let evidence: Vec<abe_evidence::EvidenceEnvelope> = serde_json::from_str(&raw_evidence)
            .unwrap_or_else(|e| panic!("integrations/{name}/evidence.example.json 解析失败: {e}"));
        assert!(
            !evidence.is_empty(),
            "integrations/{name}/evidence.example.json 不得为空数组"
        );
    }
}

/// 样例里的标识必须真的合法：反序列化不会校验 `StableId`，所以这里显式复查。
#[test]
fn sample_identifiers_are_valid_stable_ids() {
    for name in INTEGRATION_DIRS {
        let events = load_events(name);
        let evidence = load_evidence(name);

        for event in &events {
            check_stable_id(name, "event.event_id", event.event_id.as_str());
            check_stable_id(name, "event.execution_id", event.execution_id.as_str());
            for (field, value) in [
                ("event.attempt_id", event.attempt_id.as_ref()),
                ("event.tool_call_id", event.tool_call_id.as_ref()),
                ("event.action_id", event.action_id.as_ref()),
                ("event.source_state", event.source_state.as_ref()),
                ("event.target_state", event.target_state.as_ref()),
            ] {
                if let Some(value) = value {
                    check_stable_id(name, field, value.as_str());
                }
            }
        }

        for envelope in &evidence {
            check_stable_id(name, "evidence.evidence_id", envelope.evidence_id.as_str());
            check_stable_id(
                name,
                "evidence.execution_id",
                envelope.execution_id.as_str(),
            );
            assert!(
                !envelope.producer.trim().is_empty(),
                "integrations/{name}: evidence `{}` 的 producer 为空",
                envelope.evidence_id
            );
            assert!(
                !envelope.source_ref.trim().is_empty(),
                "integrations/{name}: evidence `{}` 的 source_ref 为空",
                envelope.evidence_id
            );
        }
    }
}

/// 时间戳必须是可解析的 RFC 3339 UTC —— 否则时间序无法建立（`ABE-CONF-013`）。
#[test]
fn sample_timestamps_are_rfc3339() {
    for name in INTEGRATION_DIRS {
        let events = load_events(name);
        let evidence = load_evidence(name);

        for event in &events {
            assert!(
                timeline::parse_rfc3339_utc(&event.observed_at).is_some(),
                "integrations/{name}: event `{}` 的时间戳 `{}` 不可解析",
                event.event_id,
                event.observed_at
            );
            assert!(
                !event.behavior_element_refs.is_empty(),
                "integrations/{name}: event `{}` 未关联任何 IR 元素（会导致 PARTIAL）",
                event.event_id
            );
        }
        for envelope in &evidence {
            assert!(
                timeline::parse_rfc3339_utc(&envelope.observed_at).is_some(),
                "integrations/{name}: evidence `{}` 的时间戳 `{}` 不可解析",
                envelope.evidence_id,
                envelope.observed_at
            );
        }

        // 事件声明顺序必须与时间序一致（乱序会被判 PARTIAL）。
        let mut previous: Option<i64> = None;
        for event in &events {
            let observed_at =
                timeline::parse_rfc3339_utc(&event.observed_at).expect("上面已断言可解析");
            if let Some(previous) = previous {
                assert!(
                    observed_at >= previous,
                    "integrations/{name}: 样例事件顺序与时间序不一致（`{}` 早于前一条）",
                    event.event_id
                );
            }
            previous = Some(observed_at);
        }
    }
}

/// 证据摘要必须与随仓载荷字节一致 —— 这一条把"编造摘要"挡在门外。
#[test]
fn evidence_digests_match_shipped_payloads() {
    for name in INTEGRATION_DIRS {
        let dir = integration_dir(name);
        let repository = DirectoryPayloadRepository::new(&dir);
        let evidence = load_evidence(name);

        for envelope in &evidence {
            let payload = repository
                .payload(&envelope.payload_ref)
                .unwrap_or_else(|| {
                    panic!(
                        "integrations/{name}: evidence `{}` 的载荷 `{}` 不可得",
                        envelope.evidence_id, envelope.payload_ref
                    )
                });
            assert_eq!(
                Digest::of_bytes(&payload),
                envelope.integrity_digest,
                "integrations/{name}: evidence `{}` 的 integrity_digest 与载荷 `{}` 不一致",
                envelope.evidence_id,
                envelope.payload_ref
            );
        }
    }
}

/// 样例不得自证更高信任等级（§11 / `ABE-CONF-017`）。
#[test]
fn samples_do_not_escalate_trust() {
    for name in INTEGRATION_DIRS {
        for envelope in load_evidence(name) {
            assert!(
                !TrustPolicy::is_trust_escalation(&envelope),
                "integrations/{name}: evidence `{}` 声明 trust_level `{}` 超过策略上界 —— 样例本身就在伪造",
                envelope.evidence_id,
                envelope.trust_level.as_str()
            );
        }
    }
}

/// 声明必须可解析、且恰好覆盖十项 Contract Feature（不重叠、不遗漏）。
#[test]
fn capability_declarations_cover_the_feature_universe() {
    let universe: BTreeSet<&str> = FEATURE_UNIVERSE.iter().copied().collect();
    assert_eq!(universe.len(), 10, "特性词表必须正好十项");

    for (name, expected_runtime_id) in RUNTIME_IDS {
        let markdown = read_integration_file(name, "capability-declaration.md");
        let json = first_json_block(&markdown);
        let declaration: RuntimeCompatibility = serde_json::from_str(&json).unwrap_or_else(|e| {
            panic!("integrations/{name}/capability-declaration.md 的声明解析失败: {e}")
        });

        assert_eq!(
            declaration.runtime_id, *expected_runtime_id,
            "integrations/{name}: runtime_id 与目录约定不一致"
        );
        assert!(
            declaration.min_contract_version <= declaration.max_contract_version,
            "integrations/{name}: 契约版本区间下界大于上界"
        );

        let enforced: BTreeSet<&str> = declaration
            .enforced_features
            .iter()
            .map(String::as_str)
            .collect();
        let unenforced: BTreeSet<&str> = declaration
            .declared_unenforced_features
            .iter()
            .map(String::as_str)
            .collect();

        let overlap: Vec<&&str> = enforced.intersection(&unenforced).collect();
        assert!(
            overlap.is_empty(),
            "integrations/{name}: 特性同时出现在 enforced 与 unenforced 中: {overlap:?}"
        );

        let union: BTreeSet<&str> = enforced.union(&unenforced).copied().collect();
        assert_eq!(
            union,
            universe,
            "integrations/{name}: 声明未恰好覆盖 Contract Feature 词表（缺: {:?}，多: {:?}）",
            universe.difference(&union).collect::<Vec<_>>(),
            union.difference(&universe).collect::<Vec<_>>()
        );
    }
}

/// 没有接入实现的目录不得声明任何 `enforced` 特性（§7.2「未实现不得伪装为已执行」）。
#[test]
fn unimplemented_integrations_claim_nothing_enforced() {
    for name in UNIMPLEMENTED_DIRS {
        let markdown = read_integration_file(name, "capability-declaration.md");
        let declaration: RuntimeCompatibility = serde_json::from_str(&first_json_block(&markdown))
            .unwrap_or_else(|e| panic!("integrations/{name}: 声明解析失败: {e}"));
        assert!(
            declaration.enforced_features.is_empty(),
            "integrations/{name}: 没有接入实现却声明了强制特性 {:?}",
            declaration.enforced_features
        );
    }
}

/// 参考 Runtime 的声明必须与随仓契约里的 `runtime_compatibility` 一致（同一份事实）。
#[test]
fn reference_declaration_matches_generated_contract() {
    let markdown = read_integration_file("runtime-contract", "capability-declaration.md");
    let declaration: RuntimeCompatibility =
        serde_json::from_str(&first_json_block(&markdown)).expect("参考声明可解析");
    let contract = shipped_contract();

    assert_eq!(
        declaration.runtime_id, contract.runtime_compatibility.runtime_id,
        "参考声明的 runtime_id 与生成契约不一致"
    );
    let declared: BTreeSet<&str> = declaration
        .enforced_features
        .iter()
        .map(String::as_str)
        .collect();
    let shipped: BTreeSet<&str> = contract
        .runtime_compatibility
        .enforced_features
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(
        declared, shipped,
        "参考声明与生成契约对「强制了哪些特性」说法不一致"
    );
    assert!(
        !shipped.is_empty(),
        "参考 Runtime 至少应声明 state_machine / action_authorization / capability_check"
    );
}

/// 参考 Runtime 的样例在随仓契约下必须判为 `CONFORMANT`（带载荷重算摘要）。
#[test]
fn reference_sample_is_conformant_with_payloads() {
    let contract = shipped_contract();
    let events = load_events("runtime-contract");
    let evidence = load_evidence("runtime-contract");
    let repository = DirectoryPayloadRepository::new(integration_dir("runtime-contract"));

    let report =
        ConformanceEngine::new().check_with_payloads(&contract, &events, &evidence, &repository);

    assert!(
        report.violations.is_empty(),
        "参考样例出现违规: {:?}",
        report.violations
    );
    assert_eq!(
        report.status,
        ConformanceStatus::Conforming,
        "参考样例应为 CONFORMANT，实际 {:?}，诊断: {:?}",
        report.status,
        report.diagnostics
    );
    assert!(
        report
            .assurance_note
            .as_deref()
            .is_some_and(|note| !note.contains("NOT re-verified")),
        "提供了载荷仓库时 assurance_note 不应声称未重算摘要: {:?}",
        report.assurance_note
    );
    assert_eq!(report.checked_events, events.len());
    assert_eq!(report.checked_evidence, evidence.len());
}

fn load_events(name: &str) -> Vec<RuntimeEvent> {
    let raw = read_integration_file(name, "events.example.json");
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("integrations/{name}: 事件解析失败: {e}"))
}

fn load_evidence(name: &str) -> Vec<EvidenceEnvelope> {
    let raw = read_integration_file(name, "evidence.example.json");
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("integrations/{name}: 证据解析失败: {e}"))
}

fn check_stable_id(dir: &str, field: &str, value: &str) {
    StableId::new(value).unwrap_or_else(|e| {
        panic!("integrations/{dir}: {field} = `{value}` 不是合法 StableId: {e}")
    });
}
