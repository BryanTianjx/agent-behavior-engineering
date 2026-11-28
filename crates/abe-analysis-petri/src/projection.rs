//! Petri 网投影：Canonical IR → P/T 网。
//!
//! 投影是 `Projection` 映射类型（ABE-ARCH-001 §8）：被省略的语义维度必须显式
//! 声明，不得隐式丢弃。本投影只承载**状态机骨架**：
//!
//! | IR 概念 | P/T 网元素 | 说明 |
//! | --- | --- | --- |
//! | `BehaviorState` | 位置（Place） | `initial` 状态放 1 个 token；终态位置标记为 `final_marking` |
//! | `BehaviorTransition` | 迁移（Transition） | 单输入 / 单输出，弧权重 1 |
//! | 并发、守卫、动作、消息 | **不建模** | 见 [`OMITTED_SEMANTICS`] |
//!
//! IR v0.1 的状态转换是单源单目标，因此投影结果是 1-safe 状态机语义；真正的
//! 并发 P/T 网用例由 `fixtures/petri/` 直接以网结构提供，用于验证分析器本身
//! （ABE-ENG-001 §12.4 POC-014）。

use abe_domain::StateKind;
use abe_ir::CanonicalIrPackage;

use crate::net::{PetriNet, PetriPlace, PetriTransition};

/// 投影显式省略的语义维度（必须随产物一起报告，不得隐式丢弃）。
pub const OMITTED_SEMANTICS: &[&str] = &[
    "concurrency within a state (IR has no parallel regions in v0.1)",
    "guard expressions (carried as opaque text, never evaluated)",
    "actions and their effects",
    "messages and their ordering",
    "time and timeout semantics",
    "capability and authorisation constraints",
];

/// 从 Canonical IR 投影 Petri 网。
///
/// 每个 `BehaviorState` 生成一个位置、每个 `BehaviorTransition` 生成一个迁移；
/// 初始态持有 1 个 token，终态位置标记为合法结束位置。
pub fn project_to_petri_net(ir: &CanonicalIrPackage) -> PetriNet {
    let mut net = PetriNet::default();

    for state in &ir.states {
        net.places.push(PetriPlace {
            place_id: format!("place_{}", state.state_id),
            name: state.name.clone(),
            initial_tokens: usize::from(matches!(state.kind, StateKind::Initial)),
            final_marking: state.kind.is_terminal(),
            ir_element_ref: Some(format!("state:{}", state.state_id)),
        });
    }

    for transition in &ir.transitions {
        net.transitions.push(PetriTransition {
            transition_id: format!("trans_{}", transition.transition_id),
            name: transition.trigger.name().to_string(),
            consumes: vec![format!("place_{}", transition.source_state)],
            produces: vec![format!("place_{}", transition.target_state)],
            ir_element_ref: Some(format!("transition:{}", transition.transition_id)),
        });
    }

    net
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_marks_initial_and_terminal_places() {
        let raw = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/tool-agent/canonical-ir.json"
        ))
        .expect("example IR readable");
        let ir = CanonicalIrPackage::from_json(&raw).expect("example IR parses");
        let net = project_to_petri_net(&ir);

        let created = net
            .places
            .iter()
            .find(|p| p.place_id == "place_CREATED")
            .expect("CREATED projected");
        assert_eq!(created.initial_tokens, 1);
        assert!(!created.final_marking);

        for terminal in ["place_SUCCEEDED", "place_FAILED", "place_CANCELLED"] {
            let place = net
                .places
                .iter()
                .find(|p| p.place_id == terminal)
                .unwrap_or_else(|| panic!("{terminal} projected"));
            assert!(place.final_marking, "{terminal} must be a final marking");
            assert_eq!(place.initial_tokens, 0);
        }

        let waiting = net
            .places
            .iter()
            .find(|p| p.place_id == "place_WAITING_TOOL")
            .expect("WAITING_TOOL projected");
        assert!(
            !waiting.final_marking,
            "waiting must not be treated as a normal end"
        );

        assert_eq!(net.transitions.len(), ir.transitions.len());
        assert_eq!(net.initial_marking().len(), 1);
        assert_eq!(OMITTED_SEMANTICS.len(), 6);
    }
}
