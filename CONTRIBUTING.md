# Contributing Guide

Thank you for contributing to Agent Behavior Engineering (ABE). This guide defines the minimum engineering, architecture, testing, and review requirements for changes submitted to this repository.

## 1. Contribution principles

All contributions MUST preserve the project's governing boundaries:

1. **Canonical IR is authoritative.** MSC, SDL, BPMN, visualization bundles, Runtime Contracts, and other outputs are derived artifacts. A backend or view MUST NOT redefine IR semantics.
2. **Layering is enforced.** Domain and IR crates MUST NOT depend on API, Storage, concrete backends, or external command-line tools.
3. **Runtime independence is mandatory.** ABE models, validates, compiles contracts, and evaluates evidence. A connected Runtime owns execution and enforcement; adapters or collectors own event capture.
4. **No implicit semantic loss.** Transformations MUST declare mapping kinds, assumptions, unsupported constructs, and semantic losses.
5. **Fail closed.** Missing reports, invalid evidence, unsupported states, UNKNOWN, TIMEOUT, and tool errors MUST NOT be treated as success.
6. **Trust is independently evaluated.** Producer-asserted trust levels are not proof. Consumer-side verification and the applicable Trust Policy determine effective trust.
7. **Architecture changes are governed.** Changes to frozen boundaries or normative semantics require an ADR and review before implementation.

Normative specifications and accepted ADRs take precedence over explanatory examples in this guide. If documents conflict, stop and raise the discrepancy rather than silently choosing an interpretation.

## 2. Development environment

The normative local development and local deployment environment is **WSL2 running Ubuntu on a Windows host**. Source checkouts, Git operations, Rust toolchains, Cargo builds, tests, static analysis, external Linux tools, and local ABE services MUST run inside the WSL2 Linux distribution. Windows is the host environment for the terminal, editor, and WSL2 integration; Windows-native builds are compatibility checks, not the primary development path.

The repository pins its Rust toolchain in rust-toolchain.toml. Install the pinned toolchain and the components declared by the toolchain file (currently rustfmt and clippy) inside WSL2:

    rustup show
    rustc --version
    cargo --version

Keep the repository and Cargo build artifacts in the WSL2 Linux filesystem (for example, `~/src/agent-behavior-engineering`), not under `/mnt/c`, `/mnt/d`, or another Windows-mounted path. This avoids cross-filesystem performance and permission differences. Do not mix Windows and Linux Rust toolchains or Cargo target directories for one checkout.

For a local checkout inside WSL2:

    cargo build --workspace
    cargo test --workspace

The repository also contains a non-Cargo frontend under frontend/. When a change touches frontend assets, inspect the relevant package scripts and CI workflow and run the corresponding frontend checks inside WSL2; Rust tests alone do not validate frontend changes.

See [WSL2 development and deployment guide](docs/guides/wsl2-development-and-deployment.md) for setup, filesystem, networking, and local service rules.

## 3. Build isolation and quality gates

### 3.1 Worktree isolation is mandatory

When working in parallel Git worktrees, every checkout MUST use its own CARGO_TARGET_DIR. Do not share the repository's target/ directory or another worktree's build cache. Shared Cargo artifacts can cause a gate to execute binaries built from a different checkout.

Use the repository wrapper for local engineering gates:

    tools/scripts/abe-gate.sh

The wrapper performs formatting, Clippy, tests, and build-artifact ownership/isolation checks. Its supported options are documented in the script:

    tools/scripts/abe-gate.sh --help
    tools/scripts/abe-gate.sh --print-env

The governing procedure is Worktree Dispatch Discipline (docs/guides/worktree-dispatch-discipline.md). Do not use a bare Cargo command as acceptance evidence from a parallel worktree unless the checkout has first been assigned and verified an exclusive target directory.

### 3.2 Required checks

For Rust changes, the expected local checks are:

    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo build --workspace
    cargo test --workspace

Run them through the isolated wrapper where worktrees or concurrent builds are involved. If a check cannot be run, record the exact command, reason, and affected scope in the PR. Never report a skipped or unexecuted check as PASS.

For changes involving formal verification, fuzzing, mutation testing, SBOMs, generated artifacts, or frontend assets, run the corresponding project-specific checks and retain their outputs. A successful job that skipped its substantive validation step is not validation evidence.

### 3.3 Build artifact cleanup

Dedicated build directories are not necessarily removed by cargo clean. Reclaim them only through the repository cleanup procedure and only after confirming the associated task is terminal:

    tools/scripts/abe-cleanup-build.sh --dry-run
    tools/scripts/abe-cleanup-build.sh

The cleanup script uses task status and provenance; do not manually delete an in-flight task's build directory.

## 4. Architecture and behavior changes

Before changing architecture or normative behavior:

1. Identify the affected specification, ADR, crate boundary, schema, and compatibility surface.
2. Determine whether the change is additive, behavior-preserving, or semantically breaking.
3. Create or update an ADR for a material architecture decision.
4. Update Canonical IR schemas, validators, backends, mappings, fixtures, and documentation as one coherent change where applicable.
5. Add positive, negative, boundary, and regression tests.
6. Document unsupported behavior and semantic loss explicitly.

The following rules are particularly important:

- Do not add execution of scripts, macros, shell commands, or generated code from model inputs.
- External tools MUST be invoked through a versioned adapter with explicit capabilities, resource limits, timeouts, normalized diagnostics, and reproducibility metadata.
- Do not collapse distinct failure or uncertainty states into a successful verdict.
- Do not treat a Reference Runtime test as proof of integration with a third-party Runtime.
- Do not treat an Evidence digest as proof of Producer identity or signature authenticity.
- Do not update historical projects by silently reinterpreting them with the newest schema.

Relevant normative material is maintained under docs/specifications/, docs/architecture/, and docs/adr/.

## 5. Tests, fixtures, and generated artifacts

A contribution SHOULD include the tests needed to demonstrate its behavior:

- Unit tests for local semantics and error handling.
- Integration tests for crate and API boundaries.
- Positive and negative fixtures for model and schema validation.
- Golden tests for deterministic generation and serialization.
- Cross-model tests for mapping completeness and consistency.
- Security tests for untrusted input, path confinement, and fail-closed behavior.
- Reproducible tool outputs for formal verification and other external-tool checks.

Generated artifacts MUST be reproducible from their declared source inputs and tool versions. If a generated artifact changes, include the corresponding source change or explain why the artifact is intentionally regenerated.

## 6. Pull request requirements

A Pull Request SHOULD contain:

- A concise statement of the problem and intended result.
- Scope and affected crates, schemas, specifications, or interfaces.
- The design decision and relevant ADR references.
- Tests and exact validation commands with outcomes.
- Known limitations, skipped checks, migration notes, and semantic-loss disclosures.
- Changelog updates for material user-visible or developer-visible changes.

Keep PRs focused. Separate unrelated refactoring from behavior changes where practical. Do not include build output, local worktrees, secrets, credentials, or machine-specific paths.

CI status is evidence, not a substitute for review. A green workflow does not waive architecture review, required evidence, or maintainer approval.

## 7. Commit and versioning conventions

Use the following commit message format:

    <type>(<scope>): <summary>

Common types: feat, fix, docs, test, refactor, chore, and perf.

The project versions independently evolving contracts and artifacts, including IR Schema, Behavior, Profile, Backend, Rule Set, and Runtime Contract. A breaking semantic change requires an explicit compatibility and migration plan; do not assume that a crate version alone captures every contract version.

Follow CHANGELOG.md for user-visible change recording and the project's versioning policy.

## 8. Review, merge, and release governance

- Architecture and behavior changes require review by the responsible maintainer.
- ADR acceptance must follow the repository's ADR governance; an agent-generated review report is not a maintainer signature.
- CI passing, a task being marked complete, or a PR being ready does not by itself authorize merge.
- Push, merge, and release actions require explicit maintainer authorization.
- Do not add automation that bypasses review or performs an implicit merge or release.

## 9. Security

Do not publish secrets, private credentials, exploitable vulnerability details, or sensitive production data in Issues or Pull Requests. Follow SECURITY.md for vulnerability reporting.

## 10. Project documents

## 10.1 图表规则约定
- diagram 变更必须经过 §7 规则 1/6 复审，不得自行升级 VERIFIED
- diagram 变更必须经过 §7 规则 1/6 复审，不得自行升级 VERIFIED
- diagram 变更必须经过 §7 规则 1/6 复审，不得自行升级 VERIFIED


- README.md — project scope, architecture, capabilities, and current maturity.
- SECURITY.md — security boundaries and vulnerability reporting.
- CHANGELOG.md — notable changes.
- LICENSE and NOTICE — legal terms and notices.
- docs/audits/ — engineering audit findings and remediation baselines.
- docs/adr/ — architecture decisions.

### 10.1 Diagrams in Markdown

**Write diagrams as Mermaid source inside a ` ```mermaid ` code block. Do not commit rendered
image files for diagrams.**

Rationale and the conventions this replaces:

- Mermaid source lives next to the prose it explains, so a diagram is diffable and reviewable
  in the same pull request as the text it supports.
- GitHub renders Mermaid natively, so no extra renderer, artifact, or build step is needed.
- Committed images drift silently from the text they illustrate and cannot be regenerated
  deterministically from a reviewable source.

Conventions:

- Use `flowchart` / `graph` / `sequenceDiagram` / `stateDiagram` as the diagram type.
- Put Chinese or punctuation-bearing labels in double quotes: `A["节点标签"]`,
  `subgraph ID["分组标题"]`.
- Use `<br/>` for line breaks inside a label; avoid raw newlines in a label.
- Existing examples: `docs/specifications/ABE-VIS-001_Visualization_Subsystem_Architecture_R1.0.md`
  and `docs/specifications/ABE-VIS-005_Web_TUI_Visualization_Architecture_R1.0.md`.
- Before merging, validate the diagram parses — `mermaid-cli` (`mmdc`) exits non-zero on a
  syntax error. Rendering to a local file is a check, not a deliverable.

If a diagram genuinely cannot be expressed in Mermaid (a photographic asset, a rendered
chart with non-reproducible styling), state why in the pull request rather than silently
committing an image.
