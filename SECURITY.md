# Security Policy

This document describes the security boundaries of Agent Behavior Engineering (ABE), the handling of untrusted inputs, and how to report security vulnerabilities.

## 1. Security scope

ABE is a behavior-modeling, validation, contract-compilation, and assurance system. It is **not**, by itself, an identity provider, credential vault, policy authority, sandbox, or production authorization service.

The effective security of an integrated system depends on the connected Runtime, its adapters, the deployment environment, and the consumer-side verification of evidence. A generated Runtime Contract does not enforce itself: the connected Runtime must implement and demonstrate enforcement on its actual action-dispatch path.

## 2. Responsibility boundaries

| Responsibility | Owner | ABE boundary |
| --- | --- | --- |
| Behavior semantics and constraints | ABE | Defines and validates Canonical IR and derived contracts |
| Action execution and side effects | Connected Runtime | ABE does not execute external ToolCalls |
| Runtime enforcement | Connected Runtime / security layer | Contract enforcement must be implemented and verified by the integration |
| Capability issuance, authentication, and revocation | Integrating security authority | ABE declares required capabilities; it is not the credential authority |
| Runtime event production and collection | Runtime / Adapter / Collector | ABE consumes, validates, correlates, and evaluates submitted events |
| Evidence identity and trust evaluation | Evidence Consumer / Trust Policy | ABE must not treat Producer assertions or a digest alone as identity proof |
| Completion authority | Application / independent authority | ABE does not accept an Agent's self-reported completion as authoritative |

The in-repository Reference Runtime demonstrates selected contract semantics. It is not evidence that Hermes, Codex, Claude, or another third-party Runtime is integrated or enforced unless a real integration supplies reproducible end-to-end evidence.

## 3. Threat model and untrusted inputs

The following inputs MUST be treated as untrusted:

- Canonical IR, model files, profiles, schemas, and serialized contracts;
- project archives, filenames, relative paths, and filesystem metadata;
- Runtime events, traces, Evidence Envelopes, and referenced payloads;
- output and diagnostics returned by external tools;
- generated or imported visualization bundles and frontend data.

Security-sensitive processing SHOULD apply bounded parsing and resource controls, including input size, nesting depth, recursion, CPU time, memory, filesystem access, and subprocess execution time.

Filesystem operations MUST preserve project-root confinement and reject path traversal and prohibited link/path forms according to the storage security contract.

External tools MUST be invoked through controlled adapters with pinned or explicitly identified versions, bounded resources, normalized diagnostics, and reproducibility metadata. Model content MUST NOT cause arbitrary scripts, macros, shell commands, or generated code to execute.

## 4. Evidence and trust limitations

Evidence must be evaluated by the consumer against the applicable policy. In particular:

- A payload digest can establish byte-level consistency only when the payload is available and the digest is independently recomputed.
- A digest does not establish who produced the payload.
- A signature field or Producer-asserted trust level is not proof that a signature is valid or that an identity has been authenticated.
- Missing, unverified, malformed, or uncorrelated mandatory evidence MUST NOT be interpreted as successful completion.
- UNKNOWN, TIMEOUT, TOOL_ERROR, and missing verification results MUST remain non-success states.

The current engineering audit records outstanding work in Evidence Trust, Producer authentication/provenance, Runtime integration, and other assurance areas. Consult the latest audit index (docs/audits/README.md) before relying on any capability in a production security decision. Do not infer that an audit finding is closed merely because related code or a test has been added.

## 5. Reporting a vulnerability

Please do not publish exploitable details, proof-of-concept exploit code, credentials, or sensitive user data in a public Issue or Pull Request.

Preferred reporting route:

1. If GitHub Private Vulnerability Reporting is enabled for this repository, use that private reporting mechanism.
2. Otherwise, contact the repository maintainers through an established private channel associated with the project.
3. Include the affected component and revision, impact, prerequisites, reproduction steps, and any available mitigation. Redact secrets and personal data.

Do not assume that a public Issue is a confidential reporting channel. If you are unsure whether a report contains sensitive details, keep it private until the maintainers confirm an appropriate disclosure path.

## 6. Response and disclosure

The maintainers will assess reports, attempt to reproduce the issue, determine affected revisions and severity, and coordinate a fix or mitigation. A public advisory or CVE may be published when appropriate and after a coordinated disclosure decision.

No fixed response-time or remediation-time SLA is currently promised by this policy. Please avoid publishing details of an unpatched vulnerability before maintainers have had a reasonable opportunity to investigate and coordinate disclosure.

## 7. Dependency and supply-chain security

Dependencies and external tools are part of the attack surface. Changes that add or upgrade them SHOULD:

- explain why the dependency is needed;
- verify the license and transitive dependency impact;
- pin or constrain external tool versions where reproducibility requires it;
- retain relevant lockfiles, checksums, SBOMs, and validation outputs;
- fail closed when a required security or supply-chain check is missing or inconclusive.

A skipped check, absent SBOM, warning-only result, or unverified artifact MUST NOT be described as a successful security validation.

## 8. Supported versions

The repository does not currently publish a formal security-support matrix or a guaranteed backport policy. Unless a release-specific support policy is published, report vulnerabilities with the exact affected commit, branch, crate, or artifact version. Do not assume that an old revision receives security fixes.

## 9. Related documents

- README.md — project scope and current capability maturity.
- CONTRIBUTING.md — secure development and review requirements.
- CHANGELOG.md — notable fixes and changes.
- docs/audits/ — known findings and remediation evidence.
