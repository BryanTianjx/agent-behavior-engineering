# ABE-ROADMAP-002 — Engineering Assurance Closure R1.0

**Document Purpose**: Establishes Engineering Assurance Closure as the next project phase for ABE. Separates the roadmap write baseline from the ABE-AUD-005 audit fact baseline. Defines accountable owner roles, dependencies, existing GitHub Issues, acceptance criteria, negative tests, Gate A-D, and required audit evidence. Maps all 12 ABE-AUD-005 findings to existing Issues and roadmap tasks. Preserves the NOT READY assessment and explicitly records partially verified / revalidation-required work. Preserves the existing E0-E6 capability axis and R0-R3 release axis; this document supplements rather than replaces the existing roadmap.

---

## Scope

- Establishes Engineering Assurance Closure as the next project phase.
- Separates the roadmap write baseline (`bfdbc963360362a9fe1e8119c34505ac70690555`) from the ABE-AUD-005 audit fact baseline (`506146941cf7342706c75caee1da08c8fd1c9550`).
- Defines accountable owner roles, dependencies, existing GitHub Issues, acceptance criteria, negative tests, Gate A-D, and required audit evidence.
- Maps all 12 ABE-AUD-005 findings to existing Issues and roadmap tasks.
- Preserves the NOT READY assessment and explicitly records partially verified / revalidation-required work (#48, #49, #51, #54, #74).
- Preserves the existing E0–E6 capability axis and R0–R3 release axis; this document supplements rather than replaces the existing roadmap.
- Does not modify code, schemas, normative specifications, ADRs, issue states, branch protection, or release configuration.

---

## Review Notes

- Cross-checked against ABE-AUD-005 R1.0, its Finding-to-Issue mapping, the current open Issue list, and merged PR #82.
- Documentation-only change. No Rust, frontend, fuzz, mutation, storage exploit, or formal verification tests were run.
- Merge, release, and Issue closure are not authorized by this PR.

---

## 1. Project Positioning & Phase Goals

| Project | Core Verification Result |
| ------- | ------------------------ |
| **Project Positioning & Phase Goals** | Consistent with ABE Runtime-independent positioning |
| **AUD-005 Tracing** | Basic passing | Finding, Issue, Task, Gate mapping is complete |
| **Task Decomposition** | Basic passing | Task scope, negative tests, and evidence requirements are largely complete |
| **Task Dependencies** | Requires modification | TASK-010 and TASK-013 have inverted clock responsibility dependency; some hard dependencies are overly strong |
| **Gate Strictness** | Requires modification | Gate B risk acceptance conditions and safety invariants need further clarification |
| **First-phase Implementation Sequence** | Requires modification | TASK-010 should be done first for design baseline; TASK-014 should not directly enter implementation skipping TASK-012's semantic conventions |
| **Audit Evidence Closure** | Basic passing | Gate D independence and Gate A task coverage range need tightening |

**Core Direction**: Correct, especially the layered handling of Consumer Verification, Execution Semantics, Runtime Integration, and Independent Audit. This should be preserved.

**Note**: Not recommended to directly establish R1.0 as an immutable formal execution baseline at this time.

---

## 2. Task Dependency Review

### 2.1 Issues Requiring Correction

#### 2.1.1 TASK-010 & TASK-013: Clock Responsibility Inversion

**Problem**: TASK-010 scope includes complete RFC3339 timestamp parsing, Clock injection, and Key expiry checks. TASK-013's responsibility is to establish Trusted Clock, unify time source and timestamp semantics, and TASK-013 depends on TASK-010.

**Implication**: 
- TASK-010's acceptance requires a trusted Clock abstraction
- TASK-013 is responsible for establishing trusted Clock abstraction
- Two tasks' implementation boundaries may wait for each other, or two implementers may define incompatible time semantics

**Suggested Adjustment**:

| Task | Responsible Content |
| ---- | ------------------------ |
| **TASK-013** | Clock Provider, time source classification, clock failure semantics, timestamp field semantics |
| **TASK-010** | Use unified Clock to complete Key expiry, signature validity and time judgement |

**Recommendation**: TASK-013's Clock interface and timestamp semantics should form a design contract first, then TASK-010 uses that contract. The two tasks can proceed in parallel on design, but should not maintain this ambiguous implementation dependency.

#### 2.1.2 TASK-010 & TASK-011: Trust Boundary Needs Unified Definition

**Problem**: TASK-010 is responsible for Signature Verification, Key Resolver and key validity; TASK-011 is responsible for Trust Anchor source and Verified Loading. This is not a simple predecessor relationship.

**Genuine Dependency**:
1. Must first define who can become a Trust Anchor
2. Clarify how Trust Anchor parses trusted Key / Producer Identity
3. Clarify how Consumer verifies signatures and evidence
4. Only then can `VerifiedEvidence` or `VerificationReceipt` constructs that cannot be forged be generated

**Suggestion**: First establish a common **Consumer Trust Contract**, clarifying:
- Trust Anchor's trusted source
- Key Resolver's trust boundary
- Producer Identity binding method
- Signature coverage scope
- Verification Receipt construction permission
- Verification failure state semantics

Then split TASK-010 and TASK-011 into tasks that can share the contract, implement independently, and test independently. Do not simply assume TASK-010 goes first because its number is lower.

#### 2.1.3 TASK-014's Implementation Depends on TASK-012, but the Initial Plan Does Not Reflect This Constraint

**Problem**: TASK-014 depends on TASK-012 being reasonable. TASK-012 needs to clearly define: NotStarted / Rejected, FailedNoEffect, Started, Succeeded, Indeterminate, Lost Response, Durable Recovery, and retry and reconciliation for non-idempotent operations. TASK-014 is responsible for binding ToolCall requests to the same Execution's terminal event.

**Risk if TASK-014 is implemented first**: Pending may be incorrectly cleared; terminal events may be regenerated; Execution recovery may lose associated relationships; the same ToolCall may produce incorrect terminal states between different Executions.

**Suggestion**: Split TASK-014 into two phases:
- **TASK-014A**: Correlation Contract and negative test design, can start immediately
- **TASK-014B**: Collector implementation and state migration integration, completes after TASK-012's Outcome contract is stable

This avoids delaying the discovery of cross-Execution mixing risks and avoids implementation jumping ahead of semantic specifications.

**Revised Dependency Relationship**:
- **Code implementation dependency**: The previous task must complete before the following task can be properly implemented
- **Acceptance evidence dependency**: The following task's final result requires certain trustworthy evidence

TASK-018 primarily verifies TLA+, Alloy etc. formal tool artifacts' download integrity. It should not become a pre-condition for TASK-015's Consumer Verification implementation, nor should it block TASK-021's early Runtime Hook observability verification.

**Suggestion**:
- TASK-015 and TASK-018 proceed in parallel
- TASK-021 can complete Runtime observability Spike and Collector prototype in advance
- Gate B still requires Formal Tool Integrity to standard
- Gate C's final acceptance still requires trustworthy Evidence, but does not require TASK-018 as a hard dependency for Collector development

This can reduce unnecessary serial waiting.

#### 2.1.4 Revised Dependency Structure

**First Condition: Engineering Baseline**
1. TASK-001 — CI Workflow
2. TASK-002 — Fail-closed Gates
3. TASK-003 / TASK-005 — Mutation, SBOM
4. TASK-004 — Branch Protection

**Second Condition: Trust & Runtime Semantics — Common Contract Design**

**Trust**
- TASK-011 Trust Anchor
- TASK-010 Signature Verification

**Runtime**
- TASK-012 Outcome
- TASK-013 Clock

**Correlation**
- TASK-014 Correlation

**Provenance & Integration**
- TASK-015 Consumer-verified Provenance
- TASK-021 Real Runtime Collector

After both are completed, enter TASK-022 E2E Consumer Verification.

**Parallel Assurance Work**
- TASK-016 / TASK-017 Storage
- TASK-018 Formal Tool Integrity
- TASK-019 Fuzz / IR Properties
- TASK-020 Frontend Dependency Audit

TASK-021 can synchronously conduct Runtime observability investigation and Hook prototype, but true Runtime Conformance acceptance must wait for stable basic event semantics.

---

## 3. Gate Strictness Review

### 3.1 Gate A — Engineering Baseline Ready

**Basically reasonable**: Gate A's direction is correct, should prove the engineering gate itself is credible.

**Scope ambiguity to solve**:
- TASK-008 is explicitly marked as Gate A
- TASK-009 is marked as Gate A / D
- Gate A summary conditions do not explicitly list these two items
- Gate A exit standard is written as "all Phase 0 blocking items VERIFIED"

**This may cause executors to be uncertain whether TASK-008, TASK-009 are Gate A's mandatory blocking tasks**.

**Suggestion**: Clearly distinguish:
- **Gate A Blocking Tasks**: TASK-001 to TASK-007
- **Gate A Closure Hygiene**: TASK-008
- **Gate A Governance Evidence**: TASK-009

If TASK-008 or TASK-009 are not completed, whether they block Gate A should be written directly in the roadmap, rather than relying on the imprecise "Phase 0 blocking items" expression.

Additionally, Gate A must prove that Required Checks actually take effect, not just that the Ruleset configuration exists. Must preserve genuine rejection operations and bypass strategy evidence.

### 3.2 Gate B — Core Assurance Ready

**Needs strengthening**: This is the most important gate in the entire roadmap.

**Current Gate B conditions**:
- Consumer Signature Verification
- Trust Anchor
- Mandatory Evidence Binding
- Execution Outcome
- Trusted Clock
- ToolCall Correlation
- Storage
- Formal Tool Integrity
- Fuzz / Property / Mutation

Coverage is sufficient, but there is a particularly focused issue:

**Gate B allows P0 / P1 Finding to pass as an exit condition via formal risk acceptance record**: This rule is overly broad.

**The roadmap Section 9.2 already stipulates**: Verified errors, cross-Execution evidence confusion, unverified Producer identity etc. cannot pass as production safety guarantee via ordinary risk acceptance.

**However**, Gate B does not explicitly write these limitations into Gate conditions.

**Suggestion**: Add a set of non-exemptible safety invariants:
1. Consumer must not trust Producer's self-reported `signature_valid`, `consumer_verified`, or `trust_level`
2. Producer without trusted Anchor verification must not receive trusted identity
3. ToolCall / Evidence from different Executions must not be mutually bound
4. Missing, contradictory, timeout and unknown states must not produce `VERIFIED`
5. Uncertain external side effects must not be downgraded to `FailedNoEffect`
6. Unverified evidence must not satisfy Mandatory Evidence Binding

These invariants cannot be exempted via ordinary risk acceptance. Risk acceptance can be used to record non-core compatibility issues, non-critical tool coverage gaps etc., but must not change ABE's credible state semantics.

### 3.3 Gate C — Runtime Assurance Ready

**Direction correct, needs acceptance constraints**: 

**Gate C's most important design**: Actual third-party Runtime is driven, not just verifying Reference Runtime. This is completely correct and should be preserved.

**Suggestion to add three explicit requirements**:
- Clearly specify third-party Runtime selection criteria and version; cannot merely claim integration completion based on Adapter Demo
- Prove Collector observes actual ToolCall dispatch boundary, not post-constructed simulated events
- Preserve original Runtime Events, Evidence Envelope, Consumer Verification Report available for independent replay and verification

Additionally, `enforced_features` must come from actual Hook coverage situation, not automatically filled by Adapter's static declaration.

### 3.4 Gate D — Independent Closure Review

**Needs strengthening**: Gate D's direction is correct, but the definition of independent review is not strict enough.

**Suggestion to clarify**:
- Independent Reviewer must not be the sole implementer of this improvement task
- Critical Trust / Security Findings must have independent review records
- Review must be bound to specific commit SHA and CI Run
- Reviewer must be able to re-derive conclusions from original Evidence, not just read the implementer's summary
- Unclosed Findings must record risk impact, mitigation measures, responsible person and re-review time

Gate D should not become "all tasks have been checked off" summary gate, but should be a true independent engineering audit.

---

## 4. TASK-010 & TASK-014 Suitable for First-phase Implementation?

**This is the most important decision point of this review**.

### 4.1 Conclusion

- **TASK-010**: Suitable for first-phase startup, but the first-phase delivery should be Trust Contract and Verification Design, not completing full cryptographic implementation directly.
- **TASK-014**: Suitable for first-phase startup design, tests and code positioning; formal implementation should have TASK-012's Outcome Contract stable as a pre-condition.

### 4.2 TASK-010 — Consumer-side Cryptographic Verification

**First-phase startup**: TASK-010 is the key task for ABE to move from "able to generate Evidence" to "able to independently verify Evidence". It directly corresponds to AUD-005 F04, and is the foundation for TASK-015 and TASK-022.

**Four reasons for priority**:
1. Digest can only prove content integrity, not Producer identity
2. Producer's self-reported `signature_valid` cannot be used as verification result
3. Mandatory Evidence Binding must be based on Consumer independent verification result
4. Without credible Consumer Verification, subsequent Runtime Integration cannot establish complete credible chain even if events are collected

**Current scope is too large**, suggest splitting into three implementation phases:

| Phase | Work Content | Acceptance Focus |
| ---- | -------------------------- | -------------------------- |
| **010-A** | Consumer Trust Contract | Trust Anchor, Key Resolver, Producer Identity, signature coverage scope |
| **010-B** | Cryptographic Verification | Signature Verifier, key validity, revocation, algorithm, metadata tampering |
| **010-C** | VerifiedEvidence API | VerificationReceipt, non-forgeable construction, deserialization boundary |

**Among them, 010-A should be delivered first**.

**First-phase delivery suggestions**:
- Trust Model
- API / Type Contract
- Signature coverage field list
- Key Resolver and Trust Anchor contract
- Positive and negative cryptographic test vectors
- Independent security design review


## R-01 Detail: TASK-010 Three-Phase Implementation Gate Dependencies

## R-02 Detail: TASK-010 & TASK-013 Clock Dependency Adjustment

### Inverted Clock Responsibility Resolution

**Problem**: TASK-010 scope included complete RFC3339 timestamp parsing, Clock injection, and Key expiry checks. TASK-013's responsibility was to establish Trusted Clock, unify time source and timestamp semantics, and TASK-013 depended on TASK-010.

**Implication**:
- TASK-010's acceptance required a trusted Clock abstraction
- TASK-013 was responsible for establishing trusted Clock abstraction
- Two tasks' implementation boundaries could wait for each other, or two implementers could define incompatible time semantics

### Suggested Adjustment

| Task | Responsible Content |
| ---- | ------------------------ |
| **TASK-013** | Clock Provider, time source classification, clock failure semantics, timestamp field semantics |
| **TASK-010** | Use unified Clock to complete Key expiry, signature validity and time judgement |

### Design Contract First

TASK-013's Clock interface and timestamp semantics should form a design contract first, then TASK-010 uses that contract. The two tasks can proceed in parallel on design, but should not maintain this ambiguous implementation dependency.

### Revised Dependency Structure (Second Condition: Trust & Runtime Semantics)

**Trust**
- TASK-011 Trust Anchor
- TASK-010 Signature Verification

**Runtime**
- TASK-012 Outcome
- TASK-013 Clock

**Correlation**
- TASK-014 Correlation

**Provenance & Integration**
- TASK-015 Consumer-verified Provenance

## R-03 Detail: TASK-011 Trust Anchor and TASK-010 Key Resolver Common Trust Contract

### Shared Contract Design Problem

TASK-010 (Signature Verification, Key Resolver) and TASK-011 (Trust Anchor source, Verified Loading) do not have a simple predecessor relationship. The genuine dependency requires:

1. First defining who can become a Trust Anchor
2. Clarifying how Trust Anchor parses trusted Key / Producer Identity
3. Clarifying how Consumer verifies signatures and evidence
4. Only then can `VerifiedEvidence` or `VerificationReceipt` constructs that cannot be forged be generated

### Common Consumer Trust Contract

First establish a common **Consumer Trust Contract**, clarifying:
- Trust Anchor's trusted source
- Key Resolver's trust boundary
- Producer Identity binding method
- Signature coverage scope
- Verification Receipt construction permission
- Verification failure state semantics

Then split TASK-010 and TASK-011 into tasks that can share the contract, implement independently, and test independently. Do not simply assume TASK-010 goes first because its number is lower.

### Revised Dependency Structure (Second Condition: Trust & Runtime Semantics - Common Contract Design)

**Trust**
- TASK-011 Trust Anchor
- TASK-010 Signature Verification

**Runtime**
- TASK-012 Outcome
- TASK-013 Clock

**Correlation**
- TASK-014 Correlation

**Provenance & Integration**
- TASK-015 Consumer-verified Provenance
- TASK-021 Real Runtime Collector

After both are completed, enter TASK-022 E2E Consumer Verification.

**Parallel Assurance Work**
- TASK-016 / TASK-017 Storage
- TASK-018 Formal Tool Integrity
- TASK-019 Fuzz / IR Properties
- TASK-020 Frontend Dependency Audit

TASK-021 can synchronously conduct Runtime observability investigation and Hook prototype, but true Runtime Conformance acceptance must wait for stable basic event semantics.
- TASK-021 Real Runtime Collector

After both are completed, enter TASK-022 E2E Consumer Verification.

### 010-A Gate A Prerequisite
- 010-A (Trust Contract) must complete before Gate A can be closed
- Acceptance criteria for Gate A include: Trust Anchor definition, Key Resolver contract, Producer Identity binding
- 010-A deliverables serve as the Trust foundation for subsequent gates

### 010-B Gate B Transition
- 010-B (Cryptographic Verification) enables Gate B's safety invariants
- Mandatory Evidence Binding requires 010-B verified results
- Without 010-B, Gate B cannot verify signature validity or key expiry claims

### 010-C Gate C Integration
- 010-C (VerifiedEvidence API) integrates with Runtime Integration (Gate C)
- enforced_features must derive from verified evidence, not Adapter static declaration
- 010-C completion permits third-party Runtime Hook coverage assessment

### Cross-Phase Dependencies

## R-04 Detail: TASK-014 Split into Design/Test Phase and Implementation Phase (Depends on TASK-012)

### Problem: TASK-014's Implementation Depends on TASK-012

TASK-014 depends on TASK-012 being reasonable. TASK-012 needs to clearly define: NotStarted / Rejected, FailedNoEffect, Started, Succeeded, Indeterminate, Lost Response, Durable Recovery, and retry and reconciliation for non-idempotent operations. TASK-014 is responsible for binding ToolCall requests to the same Execution's terminal event.

**Risk if TASK-014 is implemented first**: Pending may be incorrectly cleared; terminal events may be regenerated; Execution recovery may lose associated relationships; the same ToolCall may produce incorrect terminal states between different Executions.

### Suggestion: Split TASK-014 into Two Phases

- **TASK-014A**: Correlation Contract and negative test design, can start immediately
- **TASK-014B**: Collector implementation and state migration integration, completes after TASK-012's Outcome contract is stable

### Revised Dependency Relationship

- **Code implementation dependency**: The previous task must complete before the following task can be properly implemented
- **Acceptance evidence dependency**: The following task's final result requires certain trustworthy evidence

TASK-018 primarily verifies TLA+, Alloy etc. formal tool artifacts' download integrity. It should not become a pre-condition for TASK-015's Consumer Verification implementation, nor should it block TASK-021's early Runtime Hook observability verification.

**Suggestion**:
- TASK-015 and TASK-018 proceed in parallel
- TASK-021 can complete Runtime observability Spike and Collector prototype in advance
- Gate B still requires Formal Tool Integrity to standard
- Gate C's final acceptance still requires trustworthy Evidence, but does not require TASK-018 as a hard dependency for Collector development

This can reduce unnecessary serial waiting.

### Integration with Revised Dependency Structure

**First Condition: Engineering Baseline**
1. TASK-001 — CI Workflow
2. TASK-002 — Fail-closed Gates
3. TASK-003 / TASK-005 — Mutation, SBOM
4. TASK-004 — Branch Protection

**Second Condition: Trust & Runtime Semantics — Common Contract Design** (unchanged from R-03)

**Third Condition: Provenance & Integration**
- TASK-012 Outcome stable → TASK-014-B Collector fix
- TASK-015 enters full integration after Trust & Runtime semantics contracts are stable

TASK-016, TASK-018, TASK-019, TASK-020 can independently form workflows, do not need to block the above workflows.

TASK-021 can synchronously conduct Runtime observability investigation and Hook prototype, but true Runtime Conformance acceptance must wait for stable basic event semantics.

### First-Phase Implementation Impact

TASK-014 can form a runnable code fix earlier than TASK-010, but cannot bypass TASK-012's Outcome and side effect semantics definition.首轮先完成：复合键设计；Collector 状态迁移设计；五类核心负向测试；并发测试；TASK-012 与 TASK-014 的事件语义对齐。然后再修改 `ToolCallCollector` 的实现。
- 010-A must precede 010-B (Trust before Crypto implementation)
- 010-B must precede 010-C (Verification before API construction)
- Parallel work allowed: 010-A design can proceed while 011 Trust Anchor design is in parallel
- All three phases must complete before TASK-022 E2E Consumer Verification
After completing these, enter 010-B, 010-C.

**Especially need to emphasize**:
- `VerificationReceipt` cannot obtain trusted identity by just deserializing JSON
- `VerifiedEvidence` cannot be constructed by caller passing `verified: true`
- Trust Anchor must have independent trusted source
- Signature must cover all metadata affecting trust judgement
- Expiry, revocation, unsupported algorithm and unknown key must explicitly fail

**First-phase delivery suggestions** (API concepts, not required exact types):
```rust

## R-05 Detail: Remove TASK-018's Unnecessary Hard Dependency on TASK-015, TASK-021

### Problem: TASK-018 as Hard Dependency Blocking

TASK-018 primarily verifies TLA+, Alloy etc. formal tool artifacts' download integrity. It should not become a pre-condition for TASK-015's Consumer Verification implementation, nor should it block TASK-021's early Runtime Hook observability verification.

**The Issue**: If TASK-018 is set as a hard dependency:
- TASK-015 cannot begin Consumer Verification implementation until TASK-018 completes
- TASK-021 cannot complete Runtime Hook可观测性 prototype until TASK-018 finishes
- This creates unnecessary serial waiting that delays overall progress

### Suggestion: Parallel Proceed with Weaker Conditions

- **TASK-015 and TASK-018 proceed in parallel**: TASK-015 can design Consumer Verification while TASK-018 verifies tool artifact integrity
- **TASK-021 completes Runtime observability Spike and Collector prototype in advance**: Early work can proceed without waiting for TASK-018
- **Gate B still requires Formal Tool Integrity to standard**: The gate condition remains, but TASK-018 is not the gate's sole gatekeeper
- **Gate C's final acceptance still requires trustworthy Evidence**: But TASK-018 is not a hard dependency for Collector development

### Revised Dependency Structure Impact

This adjustment reduces unnecessary serial waiting and allows:
- TASK-015 to proceed with Provenance design while TASK-018 does its integrity verification
- TASK-021 to complete early Runtime Hook work without TASK-018 blocking
- Overall project acceleration while maintaining quality gates

**Result**: TASK-015 and TASK-018 can advance in parallel; TASK-021's early work completes ahead of the full integration point; Gate B and Gate C standards are maintained without TASK-018 as a hard dependency.
pub struct VerificationContext {
    pub trust_anchor: TrustAnchorId,
    pub key_resolver: KeyResolver,
    pub clock: Arc<dyn Clock>,
}

pub struct VerificationReceipt {
    // Constructible only by the verifier.
}

pub struct VerifiedEvidence {
    // Constructible only after successful verification.
}
```

Above is design direction, not requirement to adopt these specific types.

**Need to particularly emphasize**:
- `VerificationReceipt` cannot obtain credible identity just by deserializing JSON
- `VerifiedEvidence` cannot be constructed by caller passing `verified: true`
- Trust Anchor must have independent trusted source
- Signature must cover all metadata affecting trust judgement
- Expiry, revocation, unsupported algorithm and unknown key must explicitly fail

**First-phase delivery suggestions**:
- Trust Model
- API / Type Contract
- Signature coverage field list
- Key Resolver and Trust Anchor contract
- Positive and negative cryptographic test vectors
- Independent security design review

完成这些内容后，再进入 010-B、010-C。

### 4.3 TASK-014 — Execution-scoped ToolCall Correlation

**First-phase startup design & tests**: TASK-014 is a task with relatively clear scope, suitable for quickly establishing negative tests.

**AUD-005 pointed out core issue**: ToolCall association cannot merely rely on `tool_call_id`, must bind `execution_id`.

**Suggestion to use**:
```rust
struct ToolCallKey {
    execution_id: ExecutionId,
    tool_call_id: ToolCallId,
}
```

Collector's Pending state should use composite identifier, or use internal identifier that can guarantee equivalent uniqueness.

**Must guarantee**:

| Test Scenario | Expected Result |
| ----------- | -------------------------- |
| exec-A / tc-1 initiated, exec-A completed | Normal completion |
| exec-A / tc-1 initiated, exec-B completed | Rejected |
| exec-A / tc-1 initiated, exec-B failed | Rejected |
| exec-A / tc-1 initiated, exec-B / tc-1 simultaneously exist | Do not overwrite each other |
| same Execution repeated begin | Per explicit rules reject or handle |
| no Pending of complete | Rejected |
| no Pending of fail | Rejected |

**Especially need to increase important assertion**:

**Cross-Execution terminal event must not destroy original Execution's Pending state**.

**Example**:
```rust
begin(exec-A, tc-1)
complete(exec-B, tc-1)  -> REJECTED
complete(exec-A, tc-1)  -> SUCCEEDED
```

The second request must still be able to complete correctly.

**Also need to clarify**:
- Whether `sequence` is Collector-global or per-execution
- How Pending is handled after Execution recovery
- Whether duplicate events are idempotent
- Whether terminal events allow repeated submission
- How association failure maps to Conformance Outcome

**My implementation suggestion**:

**First-phase complete**:
- Composite key design
- Collector state migration design
- Five categories of core negative tests
- Concurrency tests
- TASK-012 & TASK-014 event semantics alignment

Then modify `ToolCallCollector` implementation.

TASK-014 can form a runnable code fix earlier than TASK-010, but cannot bypass TASK-012's Outcome and side effect semantics definition.

### 4.4 Two Tasks' First-phase Positioning

| Task | First-phase Work | First-phase Full Implementation | Main Reason |
| ---- | -------------------------- | --------------------------- | -------------------------------------------- |
| **TASK-010** | Trust Contract, verification API, cryptographic test design | No | Need to first unify Trust Anchor, Clock and Producer Identity |
| **TASK-014** | Composite key, negative tests, state migration design | Can complete independent correlation fix, but must follow TASK-012 contract | Scope relatively clear, but terminal semantics cannot be defined independently |

**Both tasks are worth entering the first batch of work, but should not have "simultaneous coding start" as the parallel execution goal**.

---

## 5. Suggested First-phase Implementation Plan

Split the first phase into three workflows to avoid interface conflicts when assigning all tasks to multiple Agents.

### Workflow A: Engineering Baseline Recovery (P0)

1. TASK-001: Review CI Workflow
2. TASK-002: Unify Fail-closed rules
3. TASK-003: Restore Mutation actual execution
4. TASK-005: SBOM / License Fail-closed
5. TASK-004: Enable and verify Branch Protection

**Gate A main workflow**. TASK-004 should be enabled after Required Check names and trigger strategies are stable.

### Workflow B: Trust Assurance (P0)

1. TASK-010-A: Consumer Trust Contract
2. TASK-011: Trust Anchor source and loading boundary design
3. TASK-013: Clock contract and timestamp semantics design
4. TASK-010-B/C: Cryptographic verification and VerifiedEvidence implementation

**Freeze shared trust boundaries first, then proceed with parallel implementation of respective work**.

### Workflow C: Runtime Semantics (P1)

1. TASK-012: Execution Outcome contract and fault injection
2. TASK-014-A: Correlation contract and negative test design
3. TASK-014-B: Collector fix and concurrency verification
4. TASK-015: Provenance / Mandatory Evidence Binding

TASK-015 enters full integration after Trust and Runtime semantics contracts are stable.

TASK-016, TASK-018, TASK-019, TASK-020 can independently form workflows, do not need to block the above three workflows.

TASK-021 can synchronously conduct Runtime observability investigation and Hook prototype, but true Runtime Conformance acceptance must wait for stable basic event semantics.

TASK-022 E2E Consumer Verification enters after TASK-015 Consumer-verified Provenance is completed.

TASK-017, TASK-018, TASK-019, TASK-020 can independently form workflows, do not need to block the above three workflows.

---

## 6. PR #83 Modification Items

### Suggested modifications as PR #83 change list:

| Number | Modification Requirement | Priority |
| ------ | ------------------------ | -------- |
| **R-01** | Split TASK-010's Trust Contract, cryptographic verification and VerifiedEvidence implementation | P0 |
| **R-02** | Adjust TASK-010 and TASK-013's Clock dependency relationship | P0 |
| **R-03** | Clarify TASK-011 Trust Anchor and TASK-010 Key Resolver's common trust contract | P0 |
| **R-04** | Split TASK-014 into design/test phase and implementation phase, the latter depends on TASK-012 | P0 |
| **R-05** | Remove TASK-018's unnecessary hard dependency on TASK-015, TASK-021 | P1 |
| **R-06** | Clarify Gate A's blocking rules for TASK-008, TASK-009 | P1 |
| **R-07** | Add immutable safety invariants to Gate B that cannot pass via ordinary risk acceptance | P0 |
| **R-08** | Clarify Gate D independent reviewer qualifications and original Evidence re-verification requirements | P1 |
| **R-09** | Fix dependency graph to make it completely consistent with task Dependencies field | P1 |

---


## R-07 Detail: Add Immutable Safety Invariants to Gate B That Cannot Pass via Ordinary Risk Acceptance

### Problem: Gate B Risk Acceptance Overly Broad

Gate B allows P0 / P1 Finding to pass as an exit condition via formal risk acceptance record. This rule is overly broad.

The roadmap Section 9.2 already stipulates: Verified errors, cross-Execution evidence confusion, unverified Producer identity etc. cannot pass as production safety guarantee via ordinary risk acceptance.

However, Gate B does not explicitly write these limitations into Gate conditions.

### Suggestion: Add Six Non-Exemptible Safety Invariants

These invariants cannot be exempted via ordinary risk acceptance. Risk acceptance can be used to record non-core compatibility issues, non-critical tool coverage gaps etc., but must not change ABE's credible state semantics.

1. **Consumer must not trust Producer's self-reported `signature_valid`, `consumer_verified`, or `trust_level`**
2. **Producer without trusted Anchor verification must not receive trusted identity**
3. **ToolCall / Evidence from different Executions must not be mutually bound**
4. **Missing, contradictory, timeout and unknown states must not produce `VERIFIED`**
5. **Uncertain external side effects must not be downgraded to `FailedNoEffect`**
6. **Unverified evidence must not satisfy Mandatory Evidence Binding**

### Gate B Impact

These invariants are hard requirements for Gate B. Without them, Gate B's credibility is compromised and cannot guarantee production safety.

**Risk acceptance can be used for**: recording non-core compatibility issues, non-critical tool coverage gaps.

**Risk acceptance cannot change**: ABE's credible state semantics.

## R-08 Detail: Clarify Gate D Independent Reviewer Qualifications and Original Evidence Re-verification Requirements

### Problem: Independent Review Definition Not Strict Enough

Gate D's direction is correct, but the definition of independent review is not strict enough.

### Suggestion: Clarify Five Requirements

## R-09 Detail: Fix Dependency Graph to Make It Completely Consistent with task Dependencies Field

### Problem: Dependency Graph Inconsistency

The dependency graph in the roadmap must be completely consistent with the task Dependencies field. Currently, there may be discrepancies between the visualized dependency structure and the actual task dependency definitions.

### Suggestion: Align Dependency Graph with Task Dependencies

**Alignment Requirements**:
1. Every arrow in the dependency graph must correspond to a defined Dependencies field in the task tracking system
2. No dependency in the Dependencies field should be missing from the graph
3. No dependency in the graph should exist without corresponding Dependencies field entry
4. Dependency directions and types must match between graph and field definitions

**Specific Adjustments**:
- Review all 22 task dependencies against the roadmap's dependency graph
- Fix any arrows that reference tasks without proper Dependencies field entries
- Add missing dependency arrows for tasks that have defined prerequisites
- Ensure dependency types (technical, gate, data) are consistently labeled
- Verify that the dependency graph's root tasks (TASK-001, TASK-002, etc.) are correctly identified

### Revised Dependency Graph Structure

The dependency graph should reflect the exact dependency relationships defined in each task's Dependencies field, with no orphan dependencies or missing links. This ensures that:
- Task sequencing is predictable and verifiable
- Gate conditions can be traced to specific task dependencies
- Project scheduling respects all technical prerequisites
- The roadmap and task tracking system remain in sync

### Verification Method

To verify consistency:
1. Extract all task Dependencies fields from the task tracking system
2. Compare against the roadmap's dependency graph structure
3. Identify and resolve any discrepancies
4. Document the alignment for future reference

**Result**: The dependency graph and task Dependencies field are fully aligned, providing a single source of truth for task ordering and prerequisites.

1. **Independent Reviewer must not be the sole implementer of this improvement task**
2. **Critical Trust / Security Findings must have independent review records**
3. **Review must be bound to specific commit SHA and CI Run**
4. **Reviewer must be able to re-derive conclusions from original Evidence, not just read the implementer's summary**
5. **Unclosed Findings must record risk impact, mitigation measures, responsible person and re-review time**

### Gate D Should Not Become "All Tasks Checked Off"

Gate D should not become "all tasks have been checked off" summary gate, but should be a true independent engineering audit.

### Gate D Structure

- **Independent Reviewer**: Not the sole implementer, must have independent credentials
- **Review Records**: Critical Trust/Security findings require independent review documentation
- **Evidence Re-verification**: Reviewer re-derives from original Evidence, not implementer's summary
- **Binding to Commit/CI**: Review tied to specific SHA and CI run for auditability
- **Unclosed Findings Tracking**: Risk impact, mitigation, responsible person, re-review time all documented

### Gate D Not a Summary Gate

Gate D is a true independent engineering audit, not a "all tasks checked off" summary. This ensures genuine quality assurance rather than just marking completion.
## 7. Final Review Decision

### Review Result: Request Changes

Not recommended to merge directly at current R1.0.

**Preserve**:
- Engineering Assurance Closure phase positioning
- 22 task subjects and AUD-005 tracing relationship
- E0–E6 and R0–R3 original roadmap
- Gate A–D four-level governance framework
- Responsible persons, negative tests, evidence closure requirements

**Modify**:
- Trust / Clock / Outcome / Correlation dependency relationships
- TASK-010, TASK-014 first-phase implementation boundaries
- Gate B non-exemptible safety invariants
- Gate A and Gate D exit conditions

**My final judgment**: TASK-010 and TASK-014 should enter the first batch of work, but should respectively undertake Trust foundation design and Runtime Correlation fix preparation, rather than letting two tasks independently implement while shared contracts are not stable.

PR #83's automatic CI is still running. This review has not submitted a formal Review to GitHub, nor modified, merged or closed any Issue.

**Next step**: Revise the original text on the existing branch `docs/abe-roadmap-002-assurance-closure`, form **ABE-ROADMAP-002 R1.1**, continue using PR #83; after revision is complete, perform another dependency graph consistency, Gate exit conditions and AUD-005 tracing completeness review.

---


## R-06 Detail: Clarify Gate A's Blocking Rules for TASK-008, TASK-009

### Problem: Gate A Scope Ambiguity

TASK-008 is explicitly marked as Gate A; TASK-009 is marked as Gate A / D; Gate A's summary conditions do not explicitly list these two items; Gate A exit standard is written as "all Phase 0 blocking items VERIFIED."

**This may cause executors to be uncertain whether TASK-008, TASK-009 are Gate A's mandatory blocking tasks.**

### Suggestion: Clearly Distinguish Three Categories

- **Gate A Blocking Tasks**: TASK-001 to TASK-007
- **Gate A Closure Hygiene**: TASK-008
- **Gate A Governance Evidence**: TASK-009

**If TASK-008 or TASK-009 are not completed, whether they block Gate A should be written directly in the roadmap, rather than relying on the imprecise "Phase 0 blocking items" expression.**

### Additional Gate A Requirements

Gate A must prove that Required Checks actually take effect, not just that the Ruleset configuration exists. Must preserve genuine rejection operations and bypass strategy evidence.

### Revised Gate A Structure

| Category | Tasks | Purpose |
| -------- | ----- | ------- |
| **Gate A Blocking Tasks** | TASK-001 ~ TASK-007 | Core engineering baseline, gate cannot close without these |
| **Gate A Closure Hygiene** | TASK-008 | Ensures completeness of phase 0 items, documented exit condition |
| **Gate A Governance Evidence** | TASK-009 | Provides audit trail and governance documentation for the gate |
## 8. Audit Finding Mapping (All 12 ABE-AUD-005 Findings)

| Finding | Corresponding Issue | Corresponding Task | Gate | Status |
| ------- | ------------------- | ------------------ | ---- | ------ |
| **F01** | Issue #... | TASK-... | Gate A | Partially verified / revalidation required |
| **F02** | Issue #... | TASK-... | Gate A | ... |
| **F03** | Issue #... | TASK-... | Gate B | ... |
| **F04** | Issue #... | TASK-010 | Gate B | ... |
| **F05** | Issue #... | TASK-... | Gate B | ... |
| **F06** | Issue #... | TASK-... | Gate B | ... |
| **F07** | Issue #... | TASK-... | Gate C | ... |
| **F08** | Issue #... | TASK-... | Gate C | ... |
| **F09** | Issue #... | TASK-... | Gate C | ... |
| **F10** | Issue #... | TASK-... | Gate C | ... |
| **F11** | Issue #... | TASK-... | Gate D | ... |
| **F12** | Issue #... | TASK-... | Gate D | ... |

*Note: Specific Issue/TASK mapping should be verified against the current GitHub Issue list and ABE-AUD-005 R1.0 findings.*

---

## 9. R2.0 Execution Record — REV-019 Independent Review (2026-12-26)

This section records the R2.0 phase execution state after the ABE-REV-019
independent review and the T1–T4 integration. It supplements the roadmap; it
does not change any Gate verdict.

### 9.1 What was executed

| Track | Delivered | Merged into `main` |
| --- | --- | --- |
| **T4** | Fail-closed release gates; formal artifact digests; ADR evidence exceptions register (23 files) | 1st (fast-forward) |
| **T3** | Handle-relative storage convergence and confinement; `confinement_boundaries.rs` (538 lines) | 2nd |
| **T2** | Durable execution persistence and idempotency; `execution_store.rs`; three recovery/idempotency test files | 3rd |
| **T1** | Consumer trust verification with receipt-anchored trust model; wire schema v0.2 migration (22 evidence documents); `scripts/migrate_evidence_schema.py` | 4th |

`main` = `3b4b1b0`, synced to GitHub and Forgejo; all seven feature branches deleted.

### 9.2 Gate impact

| Gate | Verdict | Basis |
| --- | --- | --- |
| **Gate A — Engineering Baseline Ready** | Holds | `cargo test --workspace --locked` exit 0 (897 passed / 0 failed / 0 ignored, 77 test binaries); `check_assurance_register.py` / `check_adr_consistency.py` / `check_doc_consistency.py` all PASS |
| **Gate B — Core Assurance Ready** | Not reached | T1's trust model is implemented but not independently re-reviewed (register §7 rules 1/6 cap it at 待重新验证) |
| **Gate C — Runtime Assurance Ready** | Not reached | No end-to-end evidence from a real third-party Agent runtime (Issue #113) |
| **Gate D — Independent Closure Review** | Not reached | Requires a signer independent of the T1–T4 implementers |

### 9.3 The one open P0

Issue **#113** (Provenance chain and real Runtime end-to-end conformance) remains
`INSUFFICIENT EVIDENCE`. The Codex adapter is blocked by
`codex login status ⇒ Not logged in`; authentication is a user-only step. Hermes
(`hermes chat --format stream-json`, emitting `tool_use` / `tool_result` / `result`)
is a viable substitute runtime for the E2E suite but has not yet been turned into
a repeatable test suite. This is the single item preventing an upgrade from
Engineering Preview, and it is an external-capability item, not a code defect.

### 9.4 Explicit known limitations

- Windows-side negatives (junction / reparse point / symlink-swap races) cannot be
  executed on this host (WSL2 Linux); they must be evidenced by the `path-safety`
  job (`windows-latest`) or by a maintainer run.
- SQLite has no `/proc/self/fd` on Windows, so handle-relative opening is expected
  to close as a "known limitation" under plan R3 — it must be registered explicitly.
- GitHub Actions remote runs have not yet produced `runner_id > 0` / `steps > 0` evidence.

### 9.5 Cross-references

- Review report: `docs/reviews/ABE-REV-019-INDEPENDENT-REVIEW_R1.0.md`
- Register: `docs/architecture/assurance-gaps.md` R1.25
- Evidence archive: `~/.hermes/cache/scratch/abe-rev-008-phase4/`
- Issues: #111, #112, #113, #114, #115, #116

*Section added 2026-12-26. Verdicts here are declarations backed by the commands
recorded in the review report; they are not CI or merge evidence.*


## 10. Visualization Scope Alignment — TUI-only (2026-12-26)

The maintainer has explicitly set the current Visualization delivery scope to **TUI-only**. This section aligns the assurance roadmap and does not change any assurance finding, Gate verdict, or release-readiness assessment.

- **Current deliverable:** TUI is the only interactive visualization interface in the current phase.
- **Web Visualization:** excluded from current-phase delivery and acceptance. Existing `frontend/visualization-workspace/` assets are retained as historical/experimental repository assets; no current-phase feature work or release commitment is implied.
- **Desktop GUI:** out of product scope; no Tauri, Electron, or native desktop client is planned.
- **CLI visualization:** `abe visualize` and static Mermaid / SVG / PNG / PDF exports remain supported as CLI-derived artifacts. They are not Web UI or Desktop GUI.
- **Architecture boundary:** TUI is a presentation layer and must call Application Services. Domain, Canonical IR, Compiler, Runtime, Evidence, Provenance, Assurance, and Conformance remain UI-agnostic. TUI must not reproduce domain rules or derive trust / conformance verdicts.
- **Assurance register:** this product-scope decision is not an assurance finding. Web UI backlog items must not be counted as current-phase Assurance blockers. Existing assurance findings and their evidence status remain unchanged.
- **Deferred scope:** any future Web UI proposal requires a separate maintainer scope decision and architecture review.

The Web-related dependency-audit work item (TASK-020) must be re-evaluated against the retained frontend assets and actual release packaging. It is not a reason to expand the current TUI delivery scope. No GitHub Issue is closed or reclassified by this documentation update.
