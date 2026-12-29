//! The `abe` executable entry point.

use std::path::{Path, PathBuf};

use abe_cli::commands::{Cli, Command, WorkspaceCommand};
use abe_cli::output::{render_diagnostics, render_json};
use clap::Parser;

use abe_backend_bpmn::BpmnBackend;
use abe_backend_msc::MscBackend;
use abe_backend_sdl::SdlBackend;
use abe_compiler::{CompilationGate, Compiler};
use abe_conformance::{CapabilityScope, ConformanceEngine, DirectoryPayloadRepository};
use abe_contract::{RuntimeCompatibility, RuntimeContract};
use abe_core::{StableId, Version};
use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;
use abe_model::{FormalVerifier, ModelBackend};
use abe_project::{
    ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest, ProjectPackage,
    ToolchainVersions,
};
use abe_schema::{SchemaDiff, SchemaValidator};
use abe_storage::FileStore;
use abe_validator::Validator;

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<std::process::ExitCode, String> {
    match cli.command {
        Command::Init(args) => run_init(args),
        Command::Validate(args) => run_validate(args),
        Command::Model(command) => run_model(command),
        Command::Visualize(args) => run_visualize(args),
        Command::Run(args) => run_reference_runtime(args),
        Command::CrossCheck(args) => run_cross_check(args),
        Command::Verify(args) => run_verify(args),
        Command::Compile(args) => run_compile(args),
        Command::Conformance(args) => run_conformance(args),
        Command::Trace(args) => run_trace(args),
        Command::Assurance(args) => run_assurance(args),
        Command::Workspace(command) => run_workspace(command),
        Command::Report(args) => run_report(args),
        Command::Schema(command) => run_schema(command),
        Command::Serve(args) => run_serve(args),
    }
}

fn run_init(args: abe_cli::commands::InitArgs) -> Result<std::process::ExitCode, String> {
    let project_id = StableId::new(format!("project:{}", args.project_id))
        .map_err(|e| format!("invalid project id: {e}"))?;
    let manifest = ProjectManifest {
        id: project_id,
        name: args.name.clone(),
        project_version: Version::new(0, 1, 0),
        ir_schema_version: Version::new(0, 1, 0),
        behavior_profile: BehaviorProfileRef {
            id: "BP-01".to_string(),
            version: "0.1.0".to_string(),
        },
        artifacts: ArtifactPaths {
            canonical_ir: "models/canonical-ir.json".to_string(),
            requirements: "requirements/requirements.yaml".to_string(),
            msc: Some("generated/msc/".to_string()),
            sdl: Some("generated/sdl/".to_string()),
            bpmn: Some("generated/bpmn/".to_string()),
        },
        toolchain: ToolchainVersions {
            abe_version: env!("CARGO_PKG_VERSION").to_string(),
            backends: Default::default(),
        },
        assurance: AssurancePolicy {
            required_checks: vec![
                abe_project::RequiredCheck::Schema,
                abe_project::RequiredCheck::Semantic,
                abe_project::RequiredCheck::CrossModel,
                abe_project::RequiredCheck::RuntimeConformance,
            ],
        },
    };

    let root = PathBuf::from(&args.output);
    let store = FileStore::new(&root);
    let package = ProjectPackage {
        manifest,
        artifact_graph: Default::default(),
    };
    let stored = store
        .save_package(&package)
        .map_err(|e| format!("cannot save project: {e}"))?;

    println!("created project skeleton at {}", stored.package_path);
    println!("  template: {}", args.template);
    println!("  project:  {}", args.project_id);
    Ok(std::process::ExitCode::SUCCESS)
}

fn run_validate(args: abe_cli::commands::ValidateArgs) -> Result<std::process::ExitCode, String> {
    // Read the raw JSON first: structural errors must be reported as structured diagnostics,
    // not masked as a single stderr string (ABE-ENG-001 §10:
    // "all validation and transformation commands must support machine-readable JSON diagnostics").
    let raw =
        std::fs::read_to_string(&args.ir).map_err(|e| format!("cannot read {}: {e}", args.ir))?;

    let instance: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            let diagnostic = Diagnostic::error(
                abe_diagnostics::DiagnosticCode::new(abe_diagnostics::DiagnosticCategory::Parse, 1),
                format!("the input is not valid JSON: {e}"),
            )
            .source_artifact(args.ir.clone())
            .remediation("fix the JSON syntax so the input can be parsed")
            .build();
            if args.json {
                println!("{}", render_json(std::slice::from_ref(&diagnostic)));
            } else {
                print!("{}", render_diagnostics(std::slice::from_ref(&diagnostic)));
            }
            return Ok(std::process::ExitCode::FAILURE);
        }
    };

    let mut diagnostics: Vec<Diagnostic> = Vec::new();

    // Schema validation (structural validation over the raw JSON; missing fields / type errors surface here)
    let schema_path = Path::new("schemas/canonical-ir/v0.1/canonical-ir.schema.json");
    if schema_path.exists() {
        let schema_raw =
            std::fs::read_to_string(schema_path).map_err(|e| format!("cannot read schema: {e}"))?;
        let schema: serde_json::Value =
            serde_json::from_str(&schema_raw).map_err(|e| format!("invalid schema json: {e}"))?;
        let validator = SchemaValidator::new("canonical-ir/v0.1", schema);
        let report = validator.validate(&instance);
        diagnostics.extend(report.diagnostics);
    }

    // Semantic validation only runs when the structure deserializes
    let ir = match CanonicalIrPackage::from_json(&raw) {
        Ok(ir) => Some(ir),
        Err(e) => {
            let diagnostic = Diagnostic::error(
                abe_diagnostics::DiagnosticCode::new(abe_diagnostics::DiagnosticCategory::Parse, 2),
                format!("the input does not match the Canonical IR structure: {e}"),
            )
            .source_artifact(args.ir.clone())
            .remediation("fix the fields that do not match the Canonical IR schema")
            .build();
            diagnostics.push(diagnostic);
            None
        }
    };

    if let Some(ir) = ir.as_ref() {
        let validator = Validator::builtin();
        let report = validator.validate(ir);
        diagnostics.extend(report.diagnostics());
    }

    let has_error = diagnostics.iter().any(|d| d.is_blocking());
    let has_warning = diagnostics
        .iter()
        .any(|d| d.severity == abe_core::Severity::Warning);
    let failed = has_error || (args.strict && has_warning);

    if args.json {
        println!("{}", render_json(&diagnostics));
    } else {
        print!("{}", render_diagnostics(&diagnostics));
        println!(
            "\n{} diagnostic(s); schema + semantic {}",
            diagnostics.len(),
            if failed { "FAILED" } else { "PASSED" }
        );
    }

    Ok(if failed {
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    })
}

fn run_model(command: abe_cli::commands::ModelCommand) -> Result<std::process::ExitCode, String> {
    match command {
        abe_cli::commands::ModelCommand::Generate(args) => {
            let ir = load_ir(&args.ir)?;
            let options = abe_model::BackendOptions::default();
            let (artifact, backend_id) = match args.backend.as_str() {
                "msc" => {
                    let backend = MscBackend::new();
                    let generated = backend.generate(&ir, &options).map_err(|d| {
                        format!("msc generation failed: {}", render_diagnostics(&d))
                    })?;
                    (generated.artifact, "msc")
                }
                "sdl" => {
                    let backend = SdlBackend::new();
                    let generated = backend.generate(&ir, &options).map_err(|d| {
                        format!("sdl generation failed: {}", render_diagnostics(&d))
                    })?;
                    (generated.artifact, "sdl")
                }
                "bpmn" => {
                    let backend = BpmnBackend::new();
                    let generated = backend.generate(&ir, &options).map_err(|d| {
                        format!("bpmn generation failed: {}", render_diagnostics(&d))
                    })?;
                    (generated.artifact, "bpmn")
                }
                other => {
                    return Err(format!(
                        "unknown backend `{other}` (expected msc, sdl or bpmn)"
                    ))
                }
            };

            let dir = PathBuf::from(&args.output).join(backend_id);
            std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {dir:?}: {e}"))?;
            let path = dir.join(format!(
                "{}.{}",
                artifact.kind.extension(),
                ir.project_id.local_part()
            ));
            std::fs::write(&path, &artifact.content)
                .map_err(|e| format!("cannot write {path:?}: {e}"))?;

            println!(
                "generated {} artifact: {} (backend {}@{}, digest {})",
                backend_id,
                path.display(),
                artifact.backend_id,
                artifact.backend_version,
                artifact.digest
            );
            Ok(std::process::ExitCode::SUCCESS)
        }
        abe_cli::commands::ModelCommand::Check(args) => {
            let content = std::fs::read_to_string(&args.model)
                .map_err(|e| format!("cannot read {}: {e}", args.model))?;
            let artifact = abe_model::ModelArtifact::new(
                StableId::new("artifact:check").map_err(|e| e.to_string())?,
                match args.backend.as_str() {
                    "msc" => abe_model::ModelArtifactKind::Msc,
                    "sdl" => abe_model::ModelArtifactKind::Sdl,
                    "bpmn" => abe_model::ModelArtifactKind::Bpmn,
                    other => return Err(format!("unknown backend `{other}`")),
                },
                args.backend.clone(),
                "0.1.0",
                content,
                abe_core::Digest::of_str("check"),
                "0.1.0",
            );
            let options = abe_model::ParseOptions::default();
            let (document, backend_id) = match args.backend.as_str() {
                "msc" => {
                    let backend = MscBackend::new();
                    let doc = backend
                        .parse(&artifact, &options)
                        .map_err(|d| format!("msc parse failed: {}", render_diagnostics(&d)))?;
                    (doc, "msc")
                }
                "sdl" => {
                    let backend = SdlBackend::new();
                    let doc = backend
                        .parse(&artifact, &options)
                        .map_err(|d| format!("sdl parse failed: {}", render_diagnostics(&d)))?;
                    (doc, "sdl")
                }
                "bpmn" => {
                    let backend = BpmnBackend::new();
                    let doc = backend
                        .parse(&artifact, &options)
                        .map_err(|d| format!("bpmn parse failed: {}", render_diagnostics(&d)))?;
                    (doc, "bpmn")
                }
                other => return Err(format!("unknown backend `{other}`")),
            };

            println!(
                "parsed {} model: {} message(s), {} state(s), {} transition(s)",
                backend_id,
                document.ast.messages.len(),
                document.ast.states.len(),
                document.ast.transitions.len()
            );
            Ok(std::process::ExitCode::SUCCESS)
        }
    }
}

fn run_visualize(args: abe_cli::commands::VisualizeArgs) -> Result<std::process::ExitCode, String> {
    // View and format parsing (unknown values always error, no silent fallback)
    let views: Vec<abe_model::ViewKind> = if args.view.is_empty() {
        vec![
            abe_model::ViewKind::Sequence,
            abe_model::ViewKind::State,
            abe_model::ViewKind::Flowchart,
        ]
    } else {
        let mut parsed = Vec::new();
        for raw in &args.view {
            if raw == "all" {
                for view in abe_model::ViewKind::all() {
                    if !parsed.contains(&view) {
                        parsed.push(view);
                    }
                }
                continue;
            }
            let view = abe_model::ViewKind::parse(raw).ok_or_else(|| {
                format!("unknown view `{raw}` (expected sequence, state, flowchart, activity, workflow, architecture, dependency or all)")
            })?;
            if !parsed.contains(&view) {
                parsed.push(view);
            }
        }
        parsed
    };

    // `mermaid` is a text view (not an export format), parsed together with svg/png/pdf
    let mut want_mermaid = args.format.is_empty();
    let mut formats: Vec<abe_model::ExportFormat> = Vec::new();
    for raw in &args.format {
        if raw == "mermaid" {
            want_mermaid = true;
            continue;
        }
        let format = abe_model::ExportFormat::parse(raw)
            .ok_or_else(|| format!("unknown format `{raw}` (expected mermaid, svg, png or pdf)"))?;
        if !formats.contains(&format) {
            formats.push(format);
        }
    }

    if args.backend != "mermaid" {
        return Err(format!("unknown backend `{}`", args.backend));
    }

    let needs_ir = views.iter().any(|view| view.is_ir_derived());
    let needs_facts = views.iter().any(|view| !view.is_ir_derived());

    let ir = match &args.ir {
        Some(path) => Some(load_ir(path)?),
        None => None,
    };
    if needs_ir && ir.is_none() {
        return Err(format!(
            "views [{}] are derived from the canonical IR; pass --ir <path>",
            views
                .iter()
                .filter(|v| v.is_ir_derived())
                .map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    // Architecture / dependency views reuse abe-core's machine-readable dependency facts (same source as the architecture gate)
    let facts = if needs_facts {
        let root = args.architecture_root.clone().ok_or_else(|| {
            "architecture / dependency views need engineering facts; pass --architecture-root <repo root>"
                .to_string()
        })?;
        Some(
            abe_core::ArchitectureFacts::from_repo_root(std::path::Path::new(&root))
                .map_err(|e| format!("cannot read architecture facts from `{root}`: {e}"))?,
        )
    } else {
        None
    };

    let backend = abe_model::MermaidBackend::new();
    let descriptor = abe_model::VisualizationBackend::descriptor(&backend);

    let out = PathBuf::from(&args.output);
    std::fs::create_dir_all(&out).map_err(|e| format!("cannot create {out:?}: {e}"))?;

    println!(
        "visualization backend {}@{} (derived view, not authoritative)",
        descriptor.visualization_id, descriptor.visualization_version
    );
    for loss in &descriptor.known_semantic_losses {
        println!("  semantic loss: {loss}");
    }

    let stem = match &ir {
        Some(package) => package.project_id.local_part().to_string(),
        None => "abe-workspace".to_string(),
    };

    for view in views {
        let diagram = if view.is_ir_derived() {
            let package = ir.as_ref().ok_or("canonical IR is required")?;
            abe_model::MermaidBackend::render_diagram(&backend, package, view)
        } else {
            let facts = facts.as_ref().ok_or("architecture facts are required")?;
            abe_model::MermaidBackend::render_architecture_diagram(&backend, facts, view)
        }
        .map_err(|d| format!("visualization failed: {}", render_diagnostics(&d)))?;

        println!(
            "  {} view: {} node(s), {} edge(s), derived={}",
            view.as_str(),
            diagram.nodes.len(),
            diagram.edges.len(),
            diagram.is_derived_view
        );
        for loss in &diagram.known_semantic_losses {
            println!("    view semantic loss: {loss}");
        }

        // The file name must include the view kind: different views are different artifacts and must not overwrite each other
        let file_stem = format!("{stem}.{}", view.as_str());

        if want_mermaid {
            let path = out.join(format!("{file_stem}.mmd"));
            std::fs::write(&path, &diagram.content)
                .map_err(|e| format!("cannot write {path:?}: {e}"))?;
            println!("  wrote {} (mermaid)", path.display());
        }
        for format in &formats {
            let exported = abe_model::export_diagram(&diagram, *format)
                .map_err(|d| format!("export failed: {}", render_diagnostics(&d)))?;
            let path = out.join(format!("{file_stem}.{}", format.extension()));
            std::fs::write(&path, &exported.bytes)
                .map_err(|e| format!("cannot write {path:?}: {e}"))?;
            println!(
                "  wrote {} ({format}, {} bytes, digest {})",
                path.display(),
                exported.bytes.len(),
                exported.digest
            );
            for warning in &exported.warnings {
                println!("    export warning: {warning}");
            }
        }

        if args.json {
            let index = abe_model::DiagramArtifact::to_index_json(&diagram)
                .map_err(|e| format!("cannot serialize diagram index: {e}"))?;
            println!("{index}");
        }
    }

    if let (true, Some(facts)) = (needs_facts, facts.as_ref()) {
        // Architecture fact digest: makes "which fact a view came from" traceably checkable
        println!(
            "architecture facts digest: {} ({} crates)",
            facts.digest(),
            facts.crates().len()
        );
    }

    Ok(std::process::ExitCode::SUCCESS)
}

fn run_verify(args: abe_cli::commands::VerifyArgs) -> Result<std::process::ExitCode, String> {
    let ir = load_ir(&args.ir)?;
    let property = abe_model::Property {
        property_id: args
            .property
            .clone()
            .unwrap_or_else(|| "P-default".to_string()),
        name: args
            .property
            .clone()
            .unwrap_or_else(|| "P_default".to_string()),
        expression: "TRUE".to_string(),
        property_type: Some("invariant".to_string()),
    };
    let limits = abe_model::VerificationLimits {
        timeout_seconds: args.timeout,
        memory_limit_mb: Some(2048),
        max_states: None,
    };

    let reports = match args.verifier.as_str() {
        "tla" => {
            let mut verifier = abe_formal_tla::TlaVerifier::with_default_runner();
            if let Some(dir) = &args.archive_dir {
                verifier = verifier.with_archive_dir(dir);
            }
            let artifact = verifier
                .project(&ir, std::slice::from_ref(&property))
                .map_err(|d| format!("tla projection failed: {}", render_diagnostics(&d)))?;
            verifier
                .verify(&artifact, &limits)
                .map_err(|d| format!("tla verification failed: {}", render_diagnostics(&d)))?
        }
        "alloy" => {
            let mut verifier = abe_formal_alloy::AlloyVerifier::default();
            if let Some(dir) = &args.archive_dir {
                verifier = verifier.with_archive_dir(dir);
            }
            let artifact = verifier
                .project(&ir, std::slice::from_ref(&property))
                .map_err(|d| format!("alloy projection failed: {}", render_diagnostics(&d)))?;
            verifier
                .verify(&artifact, &limits)
                .map_err(|d| format!("alloy verification failed: {}", render_diagnostics(&d)))?
        }
        "petri" => {
            // In-process P/T net analysis: no external tool, so it is unaffected by "tool unavailable",
            // but when exploration is truncated the verdict is likewise UNKNOWN (must not be treated as a pass).
            // `--property` here denotes the property **class** (deadlock / reachability).
            let verifier = abe_analysis_petri::PetriVerifier::with_default_analyzer();
            let kind = args
                .property
                .clone()
                .unwrap_or_else(|| "deadlock".to_string());
            let petri_property = abe_model::Property {
                property_id: kind.clone(),
                name: kind.clone(),
                expression: property.expression.clone(),
                property_type: Some(kind),
            };
            let artifact = verifier
                .project(&ir, std::slice::from_ref(&petri_property))
                .map_err(|d| format!("petri projection failed: {}", render_diagnostics(&d)))?;
            verifier
                .verify(&artifact, &limits)
                .map_err(|d| format!("petri analysis failed: {}", render_diagnostics(&d)))?
        }
        other => {
            return Err(format!(
                "unknown verifier `{other}` (expected tla, alloy or petri)"
            ))
        }
    };

    let mut all_passed = true;
    for report in &reports {
        println!(
            "{} -> {:?} (tool {})",
            report.property_id, report.outcome, report.tool_version
        );
        // Reproducibility evidence: model input digest + source IR digest + resource limits (ABE-ENG-001 §8.3).
        if let Some(digest) = &report.input_digest {
            println!("  model input digest: {digest}");
        }
        if let Some(digest) = &report.source_ir_digest {
            println!("  source ir digest: {digest}");
        }
        // Semantic completeness: whether the property/invariant body is actually checked. When `false`, a tool's
        // "no errors" does not constitute evidence that any property holds (ABE-E3 hard constraint).
        if report.properties_encoded {
            println!("  properties encoded: true (the tool evaluates the encoded property bodies)");
        } else {
            println!(
                "  properties encoded: false ({})",
                abe_model::UNENCODED_MODEL_DISCLOSURE
            );
        }
        println!(
            "  resource limits: timeout={}s memory={:?}MB max_states={:?}",
            report.resource_limits.timeout_seconds,
            report.resource_limits.memory_limit_mb,
            report.resource_limits.max_states
        );
        for assumption in &report.assumptions {
            println!("  assumption: {assumption}");
        }
        if let Some(boundary) = &report.model_boundary {
            println!("  model boundary: {boundary}");
        }
        if !report.omitted_semantics.is_empty() {
            println!(
                "  omitted semantics: {}",
                report.omitted_semantics.join("; ")
            );
        }
        // UNKNOWN / TIMEOUT must not be treated as a pass; diagnostics must be emitted explicitly so "why UNKNOWN" can be reviewed.
        if let Some(counterexample) = &report.counterexample {
            println!("  counterexample: {counterexample}");
            if let Some(dir) = &args.archive_dir {
                println!("  counterexample archive dir: {dir}");
            }
        }
        for diagnostic in &report.diagnostics {
            eprintln!("  diagnostic: {}", diagnostic.message);
        }
        if !report.is_verified() {
            all_passed = false;
        }
    }
    // UNKNOWN / TIMEOUT must not be treated as a pass
    Ok(if all_passed {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    })
}

fn run_compile(args: abe_cli::commands::CompileArgs) -> Result<std::process::ExitCode, String> {
    let ir = load_ir(&args.ir)?;
    let validator = Validator::builtin();
    let validation = validator.validate(&ir);
    let passed = validation.passed();

    let compatibility = RuntimeCompatibility {
        runtime_id: args.target_runtime.clone(),
        min_contract_version: Version::new(0, 1, 0),
        max_contract_version: Version::new(0, 1, 0),
        enforced_features: vec![
            "state_machine".to_string(),
            "action_authorization".to_string(),
            "capability_check".to_string(),
        ],
        declared_unenforced_features: Vec::new(),
    };

    let compiler = Compiler::new(
        CompilationGate::default(),
        "0.1.0",
        Version::new(0, 1, 0),
        compatibility,
    );
    let result = compiler.compile(&ir, Some(passed), &validation.diagnostics());

    let out = PathBuf::from(&args.output);
    std::fs::create_dir_all(&out).map_err(|e| format!("cannot create {out:?}: {e}"))?;

    if let Some(contract) = &result.contract {
        let json = contract
            .to_canonical_json()
            .map_err(|e| format!("cannot serialize contract: {e}"))?;
        let path = out.join(format!("{}.contract.json", ir.project_id.local_part()));
        std::fs::write(&path, &json).map_err(|e| format!("cannot write {path:?}: {e}"))?;
        println!("generated runtime contract: {}", path.display());
    } else {
        println!("compilation DENIED by the gate:");
        for reason in &result.gate_reasons {
            println!("  - {reason}");
        }
    }

    let manifest_path = out.join(format!("{}.manifest.json", ir.project_id.local_part()));
    let manifest_json = serde_json::to_string_pretty(&result.manifest)
        .map_err(|e| format!("cannot serialize manifest: {e}"))?;
    std::fs::write(&manifest_path, &manifest_json)
        .map_err(|e| format!("cannot write {manifest_path:?}: {e}"))?;

    Ok(if result.released() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    })
}

fn run_conformance(
    args: abe_cli::commands::ConformanceArgs,
) -> Result<std::process::ExitCode, String> {
    let contract_raw = std::fs::read_to_string(&args.contract)
        .map_err(|e| format!("cannot read {}: {e}", args.contract))?;
    let contract: RuntimeContract = serde_json::from_str(&contract_raw)
        .map_err(|e| format!("invalid runtime contract json: {e}"))?;

    let events_raw = std::fs::read_to_string(&args.events)
        .map_err(|e| format!("cannot read {}: {e}", args.events))?;
    let events: Vec<abe_conformance::RuntimeEvent> = serde_json::from_str(&events_raw)
        .map_err(|e| format!("invalid runtime events json: {e}"))?;

    let evidence_raw = std::fs::read_to_string(&args.evidence)
        .map_err(|e| format!("cannot read {}: {e}", args.evidence))?;
    let mut evidence: Vec<abe_evidence::EvidenceEnvelope> =
        serde_json::from_str(&evidence_raw).map_err(|e| format!("invalid evidence json: {e}"))?;
    // The CLI is a conformance consumer, not the verifier. Evidence read from a file carries
    // producer claims; it must not be treated as consumer-verified unless a trusted verifier
    // re-emitted it with the effective trust level.
    for envelope in &mut evidence {
        envelope.consumer_verified = false;
        envelope.effective_trust_level = None;
    }

    // The CLI is a conformance consumer, not the verifier: with no verifier
    // attached, strict mode withholds even the unverified policy ceiling so
    // producer-only evidence cannot yield CONFORMANT.
    let engine = ConformanceEngine::new().strict_no_verifier();
    let report = match args.payload_root.as_deref() {
        Some(root) => {
            if !Path::new(root).is_dir() {
                // An empty directory would be treated as "all payloads unavailable", yielding a misleading reading;
                // A root directory that does not exist is a caller error and fails outright.
                return Err(format!("payload root `{root}` is not a directory"));
            }
            let payloads = DirectoryPayloadRepository::new(root);
            engine.check_with_payloads(&contract, &events, &evidence, &payloads)
        }
        None => engine.check(&contract, &events, &evidence),
    };

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!("conformance: {}", conformance_status_name(report.status));
        println!(
            "  checked {} event(s), {} evidence item(s)",
            report.checked_events, report.checked_evidence
        );
        for violation in &report.violations {
            println!("  violation: {}", violation.description);
        }
        let rendered = render_diagnostics(&report.diagnostics);
        print!("{rendered}");
        if !rendered.ends_with('\n') {
            println!();
        }
        if let Some(note) = &report.assurance_note {
            println!("  note: {note}");
        }
    }

    Ok(std::process::ExitCode::SUCCESS)
}

/// `abe trace`: rebuild the execution timeline and dynamic views from Runtime events.
///
/// An event's occurrence time is taken from its own `observed_at`; the collection time is stamped during this run.
/// The timeline is ordered by occurrence time, and the conformance verdict reuses `ConformanceEngine` verbatim.
fn run_trace(args: abe_cli::commands::TraceArgs) -> Result<std::process::ExitCode, String> {
    let contract_raw = std::fs::read_to_string(&args.contract)
        .map_err(|e| format!("cannot read {}: {e}", args.contract))?;
    let contract: RuntimeContract = serde_json::from_str(&contract_raw)
        .map_err(|e| format!("invalid runtime contract json: {e}"))?;

    let events_raw = std::fs::read_to_string(&args.events)
        .map_err(|e| format!("cannot read {}: {e}", args.events))?;
    let events: Vec<abe_conformance::RuntimeEvent> = serde_json::from_str(&events_raw)
        .map_err(|e| format!("invalid runtime events json: {e}"))?;

    let evidence: Vec<abe_evidence::EvidenceEnvelope> = match args.evidence.as_deref() {
        Some(path) => {
            let raw =
                std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
            serde_json::from_str(&raw).map_err(|e| format!("invalid evidence json: {e}"))?
        }
        None => Vec::new(),
    };

    // Collection: keep each event's own occurrence time, stamp a separate collection timestamp.
    let mut collector = abe_conformance::RuntimeEventCollector::new();
    let mut source = events;
    let batch = collector.collect(&mut source);

    // Trajectory persistence (optional): idempotent append, does not change event content.
    let stored = match args.store.as_deref() {
        Some(path) => {
            let store = abe_storage::TraceStore::open(Path::new(path))
                .map_err(|e| format!("cannot open trace store `{path}`: {e}"))?;
            let inserted = store
                .append(collector.collected())
                .map_err(|e| format!("cannot append to trace store `{path}`: {e}"))?;
            Some(inserted)
        }
        None => None,
    };

    // View parsing: unknown names fail outright (no silent fallback).
    let kinds: Vec<abe_conformance::RuntimeViewKind> = if args.view.is_empty() {
        abe_conformance::RuntimeViewKind::all().to_vec()
    } else {
        let mut parsed: Vec<abe_conformance::RuntimeViewKind> = Vec::new();
        for raw in &args.view {
            if raw == "all" {
                for kind in abe_conformance::RuntimeViewKind::all() {
                    if !parsed.contains(&kind) {
                        parsed.push(kind);
                    }
                }
                continue;
            }
            let kind = abe_conformance::RuntimeViewKind::parse(raw).ok_or_else(|| {
                format!(
                    "unknown view `{raw}` (expected timeline, sequence, agent_state, \
                     tool_trace, recovery or all)"
                )
            })?;
            if !parsed.contains(&kind) {
                parsed.push(kind);
            }
        }
        parsed
    };

    let timelines = match args.payload_root.as_deref() {
        Some(root) => {
            if !Path::new(root).is_dir() {
                return Err(format!("payload root `{root}` is not a directory"));
            }
            let payloads = DirectoryPayloadRepository::new(root);
            abe_conformance::reconstruct_with_engine_and_payloads(
                &ConformanceEngine::new().strict_no_verifier(),
                &contract,
                collector.collected(),
                &evidence,
                &payloads,
            )
        }
        None => abe_conformance::reconstruct_execution_timelines(
            &contract,
            collector.collected(),
            &evidence,
        ),
    };

    if timelines.is_empty() {
        return Err("no runtime events to reconstruct".to_string());
    }

    let mut summaries = Vec::new();
    let mut rendered = Vec::new();
    for timeline in &timelines {
        let diagnostics: Vec<Diagnostic> = timeline.diagnostics().cloned().collect();
        summaries.push(serde_json::json!({
            "execution_id": timeline.execution_id,
            "events": timeline.entries.len(),
            "duration_seconds": timeline.duration_seconds,
            "order_established": timeline.order_established,
            "out_of_order": timeline.out_of_order,
            "late_events": timeline.late_events,
            "max_collection_lag_seconds": timeline.max_collection_lag_seconds,
            "status": timeline.status(),
            "source_trace_digest": timeline.source_digest.as_str(),
            "diagnostics": diagnostics.iter().map(|diagnostic| diagnostic.code.to_string()).collect::<Vec<_>>(),
        }));
        for kind in &kinds {
            rendered.push(abe_conformance::render_runtime_view(*kind, timeline));
        }
    }

    if args.json {
        let value = serde_json::json!({
            "collection": {
                "accepted": batch.accepted,
                "duplicates": batch.duplicates,
            },
            "store_inserted": stored,
            "timelines": summaries,
            "views": rendered,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&value)
                .map_err(|e| format!("cannot serialise trace output: {e}"))?
        );
        return Ok(std::process::ExitCode::SUCCESS);
    }

    println!(
        "trace: {} execution(s), {} event(s) collected, {} duplicate(s) ignored",
        timelines.len(),
        collector.collected().len(),
        collector.duplicate_event_ids().len()
    );
    if let Some(inserted) = stored {
        println!("  trace store: {inserted} new event(s) persisted");
    }
    for timeline in &timelines {
        println!(
            "  execution {}: {} event(s), span {}, order established: {}, out of order: {}, late: {}",
            timeline.execution_id,
            timeline.entries.len(),
            timeline
                .duration_seconds
                .map_or_else(|| "unknown".to_string(), |span| format!("{span}s")),
            timeline.order_established,
            timeline.out_of_order,
            timeline.late_events,
        );
        println!("    status: {}", conformance_status_name(timeline.status()));
        let diagnostics: Vec<Diagnostic> = timeline.diagnostics().cloned().collect();
        let rendered_diagnostics = render_diagnostics(&diagnostics);
        for line in rendered_diagnostics.lines() {
            println!("    {line}");
        }
    }

    if let Some(dir) = &args.out_dir {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create `{dir}`: {e}"))?;
        for view in &rendered {
            let file_name = format!(
                "{}.{}.mmd",
                view.execution_id.replace(
                    |character: char| !character.is_ascii_alphanumeric()
                        && character != '-'
                        && character != '_'
                        && character != '.',
                    "_"
                ),
                view.kind.as_str()
            );
            let path = Path::new(dir).join(file_name);
            std::fs::write(&path, &view.content)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            println!("    wrote {}", path.display());
        }
    } else {
        for view in &rendered {
            println!(
                "--- {} / {} (derived view) ---",
                view.execution_id,
                view.kind.as_str()
            );
            println!("{}", view.content);
        }
    }

    Ok(std::process::ExitCode::SUCCESS)
}

/// The external spelling of the four-state verdict (ABE-ADR-011: `CONFORMANT` / `NON_CONFORMANT` / ...).
fn conformance_status_name(status: abe_conformance::ConformanceStatus) -> String {
    match serde_json::to_value(status) {
        Ok(serde_json::Value::String(name)) => name,
        _ => format!("{status:?}"),
    }
}

/// `abe assurance`: the behavior conformance and trust-assurance analysis view (ABE-VIS-001 Phase 4).
///
/// Build the five coverage dimensions required by Issue #69 from the assurance
/// analysis and its inputs. Each dimension is explicit: evaluated with data when
/// available, otherwise `evaluated: false` with a note — never folded into a pass.
/// Coverage is not a conformance state; `Uncovered` stays in the coverage view.
fn five_dimensional_coverage(
    executions: &[serde_json::Value],
    formal_reports: &[abe_model::VerificationReport],
) -> serde_json::Value {
    let mut model_covered = 0u64;
    let mut model_total = 0u64;
    let mut runtime_covered = 0u64;
    let mut runtime_total = 0u64;
    let mut test_covered = 0u64;
    let mut test_total = 0u64;

    for execution in executions {
        let analysis = &execution["analysis"];
        if let Some(metrics) = analysis["coverage"]["metrics"].as_array() {
            for metric in metrics {
                model_covered += metric["covered"].as_u64().unwrap_or(0);
                model_total += metric["model_element_total"].as_u64().unwrap_or(0);
            }
        }
        if let Some(comparison) = analysis["design_to_runtime"].as_object() {
            runtime_covered += comparison["mapped_events"].as_u64().unwrap_or(0);
            runtime_total += comparison["runtime_events"].as_u64().unwrap_or(0);
        }
        if let Some(counts) = analysis["outcome_counts"].as_object() {
            let conformant = counts["conformant"].as_u64().unwrap_or(0);
            let checked = conformant
                + counts["unexpected"].as_u64().unwrap_or(0)
                + counts["violated"].as_u64().unwrap_or(0)
                + counts["inconclusive"].as_u64().unwrap_or(0);
            test_covered += conformant;
            test_total += checked;
        }
    }

    let dimension = |evaluated: bool, covered: Option<u64>, total: Option<u64>, note: &str| {
        serde_json::json!({
            "evaluated": evaluated,
            "covered": covered,
            "total": total,
            "note": note,
        })
    };

    serde_json::json!({
        "projection": dimension(
            false,
            None,
            None,
            "not evaluated by `abe assurance`: no view projection inputs were supplied",
        ),
        "model": dimension(
            model_total > 0,
            Some(model_covered),
            Some(model_total),
            "state/transition/action coverage aggregated across executions",
        ),
        "requirement": if formal_reports.is_empty() {
            dimension(
                false,
                None,
                None,
                "no --verification-report supplied; requirement coverage not evaluated",
            )
        } else {
            let verified = formal_reports
                .iter()
                .filter(|report| report.outcome.is_verified())
                .count() as u64;
            dimension(
                true,
                Some(verified),
                Some(formal_reports.len() as u64),
                "formal verification reports supplied (Verified/total)",
            )
        },
        "runtime": dimension(
            runtime_total > 0,
            Some(runtime_covered),
            Some(runtime_total),
            "runtime events mapped to the IR, aggregated across executions",
        ),
        "test": dimension(
            test_total > 0,
            Some(test_covered),
            Some(test_total),
            "conformance findings (conformant/total checked), aggregated across executions",
        ),
    })
}

/// Provides in one shot the five analysis result classes, coverage, authorization decisions, assurance evidence and regression deviation.
/// The conformance verdict reuses the existing `ConformanceEngine`; `Uncovered` appears only in the coverage.
fn run_assurance(args: abe_cli::commands::AssuranceArgs) -> Result<std::process::ExitCode, String> {
    let ir = load_ir(&args.ir)?;
    let contract_raw = std::fs::read_to_string(&args.contract)
        .map_err(|e| format!("cannot read {}: {e}", args.contract))?;
    let contract: RuntimeContract = serde_json::from_str(&contract_raw)
        .map_err(|e| format!("invalid runtime contract json: {e}"))?;

    let evidence: Vec<abe_evidence::EvidenceEnvelope> = match args.evidence.as_deref() {
        Some(path) => {
            let raw =
                std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
            serde_json::from_str(&raw).map_err(|e| format!("invalid evidence json: {e}"))?
        }
        None => Vec::new(),
    };

    let formal_reports: Vec<abe_model::VerificationReport> =
        match args.verification_report.as_deref() {
            Some(path) => {
                let raw = std::fs::read_to_string(path)
                    .map_err(|e| format!("cannot read {path}: {e}"))?;
                serde_json::from_str(&raw)
                    .map_err(|e| format!("invalid verification report json: {e}"))?
            }
            None => Vec::new(),
        };

    let mut collector = abe_conformance::RuntimeEventCollector::new();
    let mut events = read_runtime_events(&args.events)?;
    collector.collect(&mut events);

    let payloads = match args.payload_root.as_deref() {
        Some(root) => {
            if !Path::new(root).is_dir() {
                return Err(format!("payload root `{root}` is not a directory"));
            }
            Some(DirectoryPayloadRepository::new(root))
        }
        None => None,
    };
    let timelines = match &payloads {
        Some(payloads) => abe_conformance::reconstruct_with_engine_and_payloads(
            &ConformanceEngine::new().strict_no_verifier(),
            &contract,
            collector.collected(),
            &evidence,
            payloads,
        ),
        None => abe_conformance::reconstruct_execution_timelines(
            &contract,
            collector.collected(),
            &evidence,
        ),
    };
    if timelines.is_empty() {
        return Err("no runtime events to analyse".to_string());
    }

    // Baseline execution (optional): used only for regression comparison, not part of its own verdict.
    let baseline = match args.baseline_events.as_deref() {
        Some(path) => {
            let mut baseline_collector = abe_conformance::RuntimeEventCollector::new();
            let mut baseline_events = read_runtime_events(path)?;
            baseline_collector.collect(&mut baseline_events);
            abe_conformance::reconstruct_execution_timelines(
                &contract,
                baseline_collector.collected(),
                &evidence,
            )
            .into_iter()
            .next()
        }
        None => None,
    };

    let mut executions = Vec::new();
    for timeline in &timelines {
        let analysis = abe_conformance::analyze(&ir, timeline);
        let security = abe_conformance::security_view(&contract, timeline);
        let assurance = abe_conformance::assurance_view(abe_conformance::AssuranceInputs {
            contract: &contract,
            timeline,
            evidence: &evidence,
            formal_reports: &formal_reports,
            receipts: &[],
            payloads_supplied: payloads.is_some(),
        });
        let regression = baseline
            .as_ref()
            .map(|baseline| abe_conformance::compare_executions(&ir, baseline, timeline));
        // `outcome_counts` is computed by the view method (not stored twice) and folded into the same JSON at serialization.
        let mut analysis_value = serde_json::to_value(&analysis)
            .map_err(|e| format!("cannot serialise behaviour analysis: {e}"))?;
        if let Some(object) = analysis_value.as_object_mut() {
            object.insert(
                "outcome_counts".to_string(),
                serde_json::to_value(analysis.outcome_counts())
                    .map_err(|e| format!("cannot serialise outcome counts: {e}"))?,
            );
        }
        executions.push(serde_json::json!({
            "execution_id": timeline.execution_id,
            "analysis": analysis_value,
            "security": security,
            "assurance": assurance,
            "regression": regression,
        }));
    }

    if args.json || args.out.is_some() {
        let value = serde_json::json!({
            "rule_set": {
                "analysis": abe_conformance::ANALYSIS_RULE_SET_VERSION,
                "security": abe_conformance::SECURITY_VIEW_RULE_SET_VERSION,
                "assurance": abe_conformance::ASSURANCE_VIEW_RULE_SET_VERSION,
            },
            "design_model": {
                "package_id": ir.package_id.as_str(),
                "digest": ir.digest().as_str(),
            },
            "executions": executions,
            "coverage": five_dimensional_coverage(&executions, &formal_reports),
        });
        let text = serde_json::to_string_pretty(&value)
            .map_err(|e| format!("cannot serialise assurance output: {e}"))?;
        emit(args.out.as_deref(), &text)?;
        return Ok(std::process::ExitCode::SUCCESS);
    }

    println!(
        "design model {} @ {} (canonical IR is the judge; views are derived)",
        ir.package_id.as_str(),
        ir.digest().as_str()
    );
    for execution in &executions {
        let analysis = &execution["analysis"];
        let outcome_counts = &analysis["outcome_counts"];
        println!(
            "execution {}: conformance {}",
            execution["execution_id"].as_str().unwrap_or("?"),
            execution["analysis"]["conformance_status"]
                .as_str()
                .unwrap_or("?")
        );
        println!(
            "  outcomes: conformant {}, uncovered {}, unexpected {}, violated {}, inconclusive {}",
            outcome_counts["conformant"],
            outcome_counts["uncovered"],
            outcome_counts["unexpected"],
            outcome_counts["violated"],
            outcome_counts["inconclusive"],
        );
        for metric in analysis["coverage"]["metrics"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            let percent = metric["percent_basis_points"]
                .as_u64()
                .map(|basis_points| format!("{:.2}%", basis_points as f64 / 100.0))
                .unwrap_or_else(|| "undefined".to_string());
            println!(
                "  coverage {}: {}/{} ({}), {} gap(s)",
                metric["metric"].as_str().unwrap_or("?"),
                metric["covered"],
                metric["model_element_total"],
                percent,
                metric["uncovered"].as_array().map_or(0, Vec::len),
            );
        }
        let security = &execution["security"];
        println!(
            "  security: {} decision(s) ({} allowed, {} denied), {} violation(s)",
            security["decisions"].as_array().map_or(0, Vec::len),
            security["decisions"]
                .as_array()
                .map(|decisions| decisions
                    .iter()
                    .filter(|decision| decision["verdict"] == "allowed")
                    .count())
                .unwrap_or(0),
            security["decisions"]
                .as_array()
                .map(|decisions| decisions
                    .iter()
                    .filter(|decision| decision["verdict"] == "denied")
                    .count())
                .unwrap_or(0),
            security["violations"].as_array().map_or(0, Vec::len),
        );
        let assurance = &execution["assurance"];
        println!(
            "  assurance: {} ({} formal check(s), {} evidence item(s), {} requirement(s) unmet)",
            assurance["conclusion"].as_str().unwrap_or("?"),
            assurance["formal_checks"].as_array().map_or(0, Vec::len),
            assurance["evidence"].as_array().map_or(0, Vec::len),
            assurance["requirements"]
                .as_array()
                .map(|requirements| {
                    requirements
                        .iter()
                        .filter(|requirement| !requirement["satisfied"].as_bool().unwrap_or(false))
                        .count()
                })
                .unwrap_or(0),
        );
        for gap in assurance["evidence_gaps"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            println!("    evidence gap: {}", gap.as_str().unwrap_or("?"));
        }
        if let Some(regression) = execution["regression"].as_object() {
            println!(
                "  regression vs {}: {} ({} lost, {} new violation(s), {} newly covered)",
                regression["baseline_execution_id"].as_str().unwrap_or("?"),
                regression["verdict"].as_str().unwrap_or("?"),
                regression["lost_coverage"].as_array().map_or(0, Vec::len),
                regression["new_violations"].as_array().map_or(0, Vec::len),
                regression["newly_covered"].as_array().map_or(0, Vec::len),
            );
        }
        for loss in analysis["design_to_runtime"]["known_semantic_losses"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            println!("    semantic loss: {}", loss.as_str().unwrap_or("?"));
        }
    }

    Ok(std::process::ExitCode::SUCCESS)
}

/// Reads the Runtime event JSON array.
fn read_runtime_events(path: &str) -> Result<Vec<abe_conformance::RuntimeEvent>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("invalid runtime events json: {e}"))
}

fn run_workspace(command: WorkspaceCommand) -> Result<std::process::ExitCode, String> {
    match command {
        WorkspaceCommand::Bundle(args) => run_workspace_bundle(args),
    }
}

fn run_workspace_bundle(
    args: abe_cli::commands::WorkspaceBundleArgs,
) -> Result<std::process::ExitCode, String> {
    let request = abe_cli::BundleRequest {
        models: args.model.iter().map(PathBuf::from).collect(),
        trace: args.trace.as_ref().map(PathBuf::from),
        assurance: args.assurance.as_ref().map(PathBuf::from),
    };
    let bundle = request.build()?;
    let json = abe_cli::workspace::render_bundle(&bundle)?;

    let out = PathBuf::from(&args.out);
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(&out, json.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", out.display()))?;

    let views: usize = bundle.models.iter().map(|model| model.views.len()).sum();
    println!(
        "workspace bundle {}: {} model(s), {} view(s), {} comparison(s), {} runtime artifact(s)",
        bundle.bundle_schema_version,
        bundle.models.len(),
        views,
        bundle.comparisons.len(),
        bundle.runtime_artifacts.len()
    );
    for model in &bundle.models {
        println!(
            "  {} ({}) ir_digest={} validation={} elements={}",
            model.label,
            model.model_id,
            model.source_ir_digest,
            model.validation.status,
            model.ir_element_census.total
        );
    }
    println!(
        "  wrote {} ({} bytes, read-only, derived from Canonical IR)",
        out.display(),
        json.len()
    );
    Ok(std::process::ExitCode::SUCCESS)
}

fn run_report(args: abe_cli::commands::ReportArgs) -> Result<std::process::ExitCode, String> {
    let input = PathBuf::from(&args.input);
    let mut files: Vec<PathBuf> = Vec::new();
    if input.is_dir() {
        let entries =
            std::fs::read_dir(&input).map_err(|e| format!("cannot read {input:?}: {e}"))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                files.push(path);
            }
        }
        files.sort();
    } else {
        files.push(input);
    }

    match args.format.as_str() {
        "json" => {
            let mut summary = serde_json::Map::new();
            summary.insert("artifacts".to_string(), serde_json::json!(files.len()));
            summary.insert(
                "files".to_string(),
                serde_json::json!(files
                    .iter()
                    .map(|f| f.to_string_lossy().to_string())
                    .collect::<Vec<_>>()),
            );
            let text = serde_json::to_string_pretty(&summary)
                .map_err(|e| format!("cannot serialize report: {e}"))?;
            emit(args.out.as_deref(), &text)?;
        }
        "md" => {
            let mut text = String::from("# ABE Assurance Report\n\n");
            text.push_str(&format!("- artifacts: {}\n", files.len()));
            for file in &files {
                text.push_str(&format!("- `{}`\n", file.display()));
            }
            emit(args.out.as_deref(), &text)?;
        }
        other => {
            return Err(format!(
                "unsupported report format `{other}` (expected json or md)"
            ))
        }
    }

    Ok(std::process::ExitCode::SUCCESS)
}

fn run_schema(command: abe_cli::commands::SchemaCommand) -> Result<std::process::ExitCode, String> {
    use abe_cli::commands::SchemaCommand;
    match command {
        SchemaCommand::CompatibilityReport(args) => run_schema_compatibility_report(args),
        SchemaCommand::CheckCompatibilityReport(args) => {
            run_schema_check_compatibility_report(args)
        }
    }
}

/// `abe schema compatibility-report`: compare the baseline / current Schema and produce a structured report.
///
/// A breaking change does not fail this command -- the report must be written out for review;
/// the failure verdict lives in `abe schema check-compatibility-report` (the release gate).
fn run_schema_compatibility_report(
    args: abe_cli::commands::CompatibilityReportArgs,
) -> Result<std::process::ExitCode, String> {
    let current_raw = std::fs::read_to_string(&args.current)
        .map_err(|e| format!("cannot read {}: {e}", args.current))?;

    let (baseline_label, baseline_raw) =
        match (args.baseline.as_deref(), args.baseline_ref.as_deref()) {
            (Some(path), None) => (
                path.to_string(),
                std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?,
            ),
            (None, Some(reference)) => (
                format!("git:{reference}"),
                read_schema_at_git_ref(reference, Path::new(&args.current))?,
            ),
            (None, None) => {
                return Err(
                    "missing baseline: pass --baseline <path> or --baseline-ref <git-ref>"
                        .to_string(),
                )
            }
            (Some(_), Some(_)) => {
                return Err("--baseline and --baseline-ref are mutually exclusive".to_string())
            }
        };

    let diff = SchemaDiff::compute(&baseline_label, &baseline_raw, &args.current, &current_raw)
        .map_err(|e| format!("cannot compute schema compatibility diff: {e}"))?;

    if let Some(path) = args.json_out.as_deref() {
        let text = diff.to_json().map_err(|e| e.to_string())?;
        write_text_file(path, &text)?;
    }
    if let Some(path) = args.markdown_out.as_deref() {
        write_text_file(path, &diff.markdown())?;
    }
    if args.json_out.is_none() && args.markdown_out.is_none() {
        print!("{}", diff.to_json().map_err(|e| e.to_string())?);
    }

    println!(
        "IR schema compatibility: added={} removed={} changed={} breaking={}",
        diff.added.len(),
        diff.removed.len(),
        diff.changed.len(),
        diff.breaking
    );
    if diff.breaking {
        for reason in &diff.breaking_reasons {
            eprintln!("breaking: {reason}");
        }
        eprintln!(
            "note: a breaking change makes `abe schema check-compatibility-report` fail;\
             the report is still written, for review when bumping the major version and committing the migration report per policy §3.2."
        );
    }
    Ok(std::process::ExitCode::SUCCESS)
}

/// `abe schema check-compatibility-report`: the release gate.
///
/// Three verdicts (all required):
/// 1. If the actual differences contain a breaking item ⇒ fail (ignores PR titles, no manual exemption);
/// 2. The committed report must cover every actual difference (a missing or stale item is a failure);
/// 3. The human-readable report must list every affected field path.
fn run_schema_check_compatibility_report(
    args: abe_cli::commands::CheckCompatibilityReportArgs,
) -> Result<std::process::ExitCode, String> {
    let actual_raw = std::fs::read_to_string(&args.actual)
        .map_err(|e| format!("cannot read {}: {e}", args.actual))?;
    let actual = SchemaDiff::from_json(&actual_raw)
        .map_err(|e| format!("invalid actual diff `{}`: {e}", args.actual))?;

    println!(
        "actual IR schema diff: added={} removed={} changed={} breaking={}",
        actual.added.len(),
        actual.removed.len(),
        actual.changed.len(),
        actual.breaking
    );

    if !Path::new(&args.report).exists() {
        if actual.is_empty() {
            println!("no schema changes and no committed report: nothing to verify");
            return Ok(std::process::ExitCode::SUCCESS);
        }
        eprintln!(
            "::error::IR Schema has actual structural differences but lacks a machine-readable report {}",
            args.report
        );
        eprintln!(
            "regenerate: abe schema compatibility-report --baseline-ref <ref> \
             --current <schema> --json-out {} --markdown-out {}",
            args.report, args.markdown
        );
        return Ok(std::process::ExitCode::FAILURE);
    }

    let report_raw = std::fs::read_to_string(&args.report)
        .map_err(|e| format!("cannot read {}: {e}", args.report))?;
    let report = SchemaDiff::from_json(&report_raw)
        .map_err(|e| format!("invalid compatibility report `{}`: {e}", args.report))?;
    let markdown = std::fs::read_to_string(&args.markdown).ok();
    let verification = report.verify(&actual, markdown.as_deref());

    if verification.passed() {
        println!(
            "compatibility report verified: covers added={} removed={} changed={} (breaking={})",
            verification.added, verification.removed, verification.changed, verification.breaking
        );
        return Ok(std::process::ExitCode::SUCCESS);
    }

    for problem in &verification.problems {
        eprintln!("::error::{problem}");
    }
    Ok(std::process::ExitCode::FAILURE)
}

fn write_text_file(path: &str, content: &str) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create directory {parent:?}: {e}"))?;
        }
    }
    std::fs::write(path, content).map_err(|e| format!("cannot write {path}: {e}"))?;
    println!("wrote {path}");
    Ok(())
}

/// Reads the same-path content under `reference` for the current Schema (the baseline must be reproducible).
fn read_schema_at_git_ref(reference: &str, current: &Path) -> Result<String, String> {
    let root = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !root.status.success() {
        return Err(format!(
            "not a git checkout: {}",
            String::from_utf8_lossy(&root.stderr).trim()
        ));
    }
    let root_dir = PathBuf::from(String::from_utf8_lossy(&root.stdout).trim().to_string());
    let root_dir = root_dir.canonicalize().unwrap_or(root_dir);

    let relative = current
        .canonicalize()
        .ok()
        .and_then(|absolute| absolute.strip_prefix(&root_dir).ok().map(Path::to_path_buf))
        .or_else(|| current.strip_prefix(&root_dir).ok().map(Path::to_path_buf))
        .unwrap_or_else(|| current.to_path_buf());

    let spec = if reference.contains(':') {
        reference.to_string()
    } else {
        format!(
            "{reference}:{}",
            relative.to_string_lossy().replace('\\', "/")
        )
    };

    let output = std::process::Command::new("git")
        .args(["show", &spec])
        .current_dir(&root_dir)
        .output()
        .map_err(|e| format!("cannot run `git show {spec}`: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cannot resolve baseline `{spec}`: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout)
        .map_err(|e| format!("baseline `{spec}` is not valid UTF-8: {e}"))
}

fn emit(out: Option<&str>, content: &str) -> Result<(), String> {
    match out {
        Some(path) => {
            std::fs::write(path, content).map_err(|e| format!("cannot write {path}: {e}"))?;
            println!("wrote {path}");
        }
        None => println!("{content}"),
    }
    Ok(())
}

fn run_reference_runtime(
    args: abe_cli::commands::RuntimeArgs,
) -> Result<std::process::ExitCode, String> {
    let contract_raw = std::fs::read_to_string(&args.contract)
        .map_err(|e| format!("cannot read {}: {e}", args.contract))?;
    let contract: abe_contract::RuntimeContract = serde_json::from_str(&contract_raw)
        .map_err(|e| format!("invalid runtime contract json: {e}"))?;

    let execution_id =
        StableId::new(&args.execution_id).map_err(|e| format!("invalid execution id: {e}"))?;

    // Take out the dispatch target first (the contract is then moved into the runtime)
    let dispatch_target = contract
        .allowed_actions
        .iter()
        .find(|a| a.action_id.as_str() == "dispatch_read_tool")
        .or_else(|| contract.allowed_actions.first())
        .map(|a| a.action_id.clone());

    let mut runtime = abe_conformance::ReferenceRuntime::new(contract, execution_id)
        .map_err(|e| format!("cannot start the reference runtime: {e}"))?;

    if let Some(capability) = &args.grant_capability {
        runtime.grant_capability(
            capability.clone(),
            CapabilityScope::new("t1", "p1", "r1", None, "read"),
        );
        println!("granted capability `{capability}`");
    }

    // First attempt dispatch in the **current state**, demonstrating enforcement of "rejected in an illegal state".
    // At this point the runtime is in the contract's initial state (CREATED).
    let mut dispatch_result = String::new();
    if let Some(action_id) = dispatch_target.clone() {
        let decision =
            runtime.dispatch(&action_id, Some("tc-0"), &abe_conformance::NoopToolExecutor);
        match &decision {
            abe_conformance::DispatchDecision::Allow => {
                dispatch_result = format!("{action_id}: allowed");
            }
            abe_conformance::DispatchDecision::Reject { reason, message } => {
                dispatch_result =
                    format!("{action_id}: REJECTED ({}) — {message}", reason.as_str());
            }
        }
    }

    // Advance along the transition order allowed by the contract; attempt dispatch in a state where the action is **legal**,
    // so that capability enforcement is demonstrated for real.
    let states = ["READY", "RUNNING", "WAITING_TOOL"];
    let mut transitions = Vec::new();
    for target in states {
        let decision = runtime.transition(&StableId::new(target).map_err(|e| e.to_string())?);
        match &decision {
            abe_conformance::DispatchDecision::Allow => {
                transitions.push(format!("{target}: allowed"));
            }
            abe_conformance::DispatchDecision::Reject { message, .. } => {
                transitions.push(format!("{target}: REJECTED — {message}"));
            }
        }
    }

    // We are now in WAITING_TOOL -- dispatch_read_tool is legal in this state,
    // so the rejection reason can only be the missing capability.
    if let Some(action_id) = dispatch_target.clone() {
        let decision =
            runtime.dispatch(&action_id, Some("tc-1"), &abe_conformance::NoopToolExecutor);
        match &decision {
            abe_conformance::DispatchDecision::Allow => {
                dispatch_result.push_str(&format!(" | {action_id} at WAITING_TOOL: allowed"));
            }
            abe_conformance::DispatchDecision::Reject { reason, message } => {
                dispatch_result.push_str(&format!(
                    " | {action_id} at WAITING_TOOL: REJECTED ({}) — {message}",
                    reason.as_str()
                ));
            }
        }
    }

    // Continue through the rest of the flow
    for target in ["RUNNING", "COMPLETING", "SUCCEEDED"] {
        let decision = runtime.transition(&StableId::new(target).map_err(|e| e.to_string())?);
        match &decision {
            abe_conformance::DispatchDecision::Allow => {
                transitions.push(format!("{target}: allowed"));
            }
            abe_conformance::DispatchDecision::Reject { message, .. } => {
                transitions.push(format!("{target}: REJECTED — {message}"));
            }
        }
    }

    let out = PathBuf::from(&args.output);
    std::fs::create_dir_all(&out).map_err(|e| format!("cannot create {out:?}: {e}"))?;

    let events_path = out.join("events.json");
    let events_json = serde_json::to_string_pretty(runtime.events())
        .map_err(|e| format!("cannot serialize events: {e}"))?;
    std::fs::write(&events_path, &events_json)
        .map_err(|e| format!("cannot write {events_path:?}: {e}"))?;

    let evidence_path = out.join("evidence.json");
    let evidence_json = serde_json::to_string_pretty(runtime.evidence())
        .map_err(|e| format!("cannot serialize evidence: {e}"))?;
    std::fs::write(&evidence_path, &evidence_json)
        .map_err(|e| format!("cannot write {evidence_path:?}: {e}"))?;

    println!("reference runtime executed against {}", args.contract);
    for line in &transitions {
        println!("  transition {line}");
    }
    if !dispatch_result.is_empty() {
        println!("  dispatch {dispatch_result}");
    }
    println!(
        "  wrote {} ({} event(s))",
        events_path.display(),
        runtime.events().len()
    );
    println!(
        "  wrote {} ({} evidence item(s))",
        evidence_path.display(),
        runtime.evidence().len()
    );

    Ok(std::process::ExitCode::SUCCESS)
}

fn run_cross_check(
    args: abe_cli::commands::CrossCheckArgs,
) -> Result<std::process::ExitCode, String> {
    let ir = load_ir(&args.ir)?;

    let msc = match &args.msc {
        Some(path) => Some(parse_model(path, "msc")?),
        None => None,
    };
    let sdl = match &args.sdl {
        Some(path) => Some(parse_model(path, "sdl")?),
        None => None,
    };
    let bpmn = match &args.bpmn {
        Some(path) => Some(parse_model(path, "bpmn")?),
        None => None,
    };
    let contract = match &args.contract {
        Some(path) => {
            let raw =
                std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
            Some(
                serde_json::from_str::<abe_contract::RuntimeContract>(&raw)
                    .map_err(|e| format!("invalid runtime contract json: {e}"))?,
            )
        }
        None => None,
    };

    let evidence: Vec<abe_evidence::EvidenceEnvelope> = Vec::new();
    let events: Vec<abe_validator::EventRef<'_>> = Vec::new();

    let input = abe_validator::CrossModelInput {
        ir: &ir,
        msc: msc.as_ref(),
        sdl: sdl.as_ref(),
        bpmn: bpmn.as_ref(),
        contract: contract.as_ref(),
        evidence: &evidence,
        events: &events,
        petri: None,
        decision: None,
        tla: None,
        uppaal: None,
    };

    let mut validator = abe_validator::CrossModelValidator::new();
    validator
        .register(Box::new(abe_validator::Cv002Rule))
        .register(Box::new(abe_validator::Cv003Rule))
        .register(Box::new(abe_validator::Cv004Rule))
        .register(Box::new(abe_validator::Cv009Rule));

    let report = validator.validate(&input);

    if args.json {
        println!("{}", render_json(&report.diagnostics));
    } else {
        print!("{}", render_diagnostics(&report.diagnostics));
        println!(
            "\n{} cross-model diagnostic(s); rules evaluated: {}",
            report.diagnostics.len(),
            report.rules_evaluated.join(", ")
        );
    }

    Ok(if report.passed() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    })
}

/// Parses a model file into an internal AST.
fn parse_model(path: &str, backend: &str) -> Result<abe_model::ModelAst, String> {
    let content = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let kind = match backend {
        "msc" => abe_model::ModelArtifactKind::Msc,
        "sdl" => abe_model::ModelArtifactKind::Sdl,
        "bpmn" => abe_model::ModelArtifactKind::Bpmn,
        other => return Err(format!("unknown backend `{other}`")),
    };
    let artifact = abe_model::ModelArtifact::new(
        StableId::new("artifact:cli-check").map_err(|e| e.to_string())?,
        kind,
        backend,
        "0.1.0",
        content,
        abe_core::Digest::of_str("cli-check"),
        "0.1.0",
    );
    let options = abe_model::ParseOptions::default();
    let document = match backend {
        "msc" => {
            let b = abe_backend_msc::MscBackend::new();
            b.parse(&artifact, &options)
                .map_err(|d| format!("msc parse failed: {}", render_diagnostics(&d)))?
        }
        "sdl" => {
            let b = abe_backend_sdl::SdlBackend::new();
            b.parse(&artifact, &options)
                .map_err(|d| format!("sdl parse failed: {}", render_diagnostics(&d)))?
        }
        "bpmn" => {
            let b = abe_backend_bpmn::BpmnBackend::new();
            b.parse(&artifact, &options)
                .map_err(|d| format!("bpmn parse failed: {}", render_diagnostics(&d)))?
        }
        _ => unreachable!("the backend has been validated"),
    };
    Ok(document.ast)
}

fn load_ir(path: &str) -> Result<CanonicalIrPackage, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    CanonicalIrPackage::from_json(&raw).map_err(|e| format!("invalid canonical ir json: {e}"))
}

/// Builds the consumer-side verifier used by the evidence verification service.
///
/// The service is only enabled when a trust ring is configured. When it is
/// enabled it **must** run on the persistent SQLite replay guard: an
/// in-memory guard loses every replay decision when the process restarts and
/// is not shared between instances, so it cannot deliver the anti-replay
/// guarantee that `/v1/evidence/verify` implies (audit finding ABE-N02 —
/// "SQLite ReplayGuard implemented" is not "production API enabled it").
///
/// * `Ok(None)` — no trust ring configured: the verification endpoint stays
///   unavailable and no verifier is installed.
/// * `Ok(Some(..))` — a persistent verifier over the configured replay
///   database.
/// * `Err(..)` — the configuration is inconsistent, the trust ring cannot be
///   loaded, or the replay database cannot be opened. The caller must refuse
///   to start the server: a verification service that silently degrades to a
///   weaker replay guarantee is exactly the defect this closes.
fn build_verifier(
    trust_keys: Option<&str>,
    replay_db: Option<&str>,
) -> Result<Option<std::sync::Arc<abe_evidence::verification::Verifier>>, String> {
    let trust_keys = trust_keys.map(str::trim).filter(|path| !path.is_empty());
    let replay_db = replay_db.map(str::trim).filter(|path| !path.is_empty());
    match (trust_keys, replay_db) {
        (None, None) => Ok(None),
        (None, Some(_)) => Err(concat!(
            "a replay database was configured but no trust ring was: set ABE_TRUST_KEYS to ",
            "enable the evidence verification service, or drop the replay database configuration",
        )
        .to_string()),
        (Some(_), None) => Err(concat!(
            "the evidence verification service requires a persistent replay guard: pass ",
            "--replay-db <path> (or set ABE_REPLAY_DB). The in-memory replay guard loses every ",
            "replay decision on restart and is not shared between instances",
        )
        .to_string()),
        (Some(keys), Some(db)) => {
            let ring = abe_evidence::verification::TrustRing::from_path(keys)
                .map_err(|e| format!("cannot load ABE_TRUST_KEYS {keys}: {e}"))?;
            let verifier =
                abe_evidence::verification::Verifier::new_persistent(ring, Path::new(db))
                    .map_err(|e| format!("cannot open replay database {db:?}: {e}"))?;
            Ok(Some(std::sync::Arc::new(verifier)))
        }
    }
}

fn run_serve(args: abe_cli::commands::ServeArgs) -> Result<std::process::ExitCode, String> {
    let mut state = abe_api::ApiState {
        store: args.storage_root.as_ref().map(FileStore::new),
        ..Default::default()
    };
    if let Some(index_path) = &args.index_db {
        let index = abe_storage::SqliteIndex::open(Path::new(index_path))
            .map_err(|e| format!("cannot open sqlite index `{index_path}`: {e}"))?;
        state.index = Some(std::sync::Arc::new(std::sync::Mutex::new(index)));
    }
    if let Some(token) = args
        .bearer_token
        .or_else(|| std::env::var("ABE_API_TOKEN").ok())
        .filter(|t| !t.is_empty())
    {
        state = state.with_bearer_token(token);
    }
    if let Some(verifier) = build_verifier(
        std::env::var("ABE_TRUST_KEYS").ok().as_deref(),
        args.replay_db
            .clone()
            .or_else(|| std::env::var("ABE_REPLAY_DB").ok())
            .as_deref(),
    )? {
        state = state.with_verifier(verifier);
    }

    let rt = tokio::runtime::Runtime::new()
        .map_err(|e| format!("cannot initialize async runtime: {e}"))?;
    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(&args.bind)
            .await
            .map_err(|e| format!("cannot bind {}: {e}", args.bind))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| format!("cannot inspect bound address: {e}"))?;
        println!("ABE REST API listening on http://{local_addr}");
        abe_api::serve(listener, state)
            .await
            .map_err(|e| format!("server error: {e}"))
    })?;

    Ok(std::process::ExitCode::SUCCESS)
}

#[cfg(test)]
mod replay_guard_configuration_tests {
    use super::*;

    /// A trust ring file with a syntactically valid anchor. The key bytes are
    /// irrelevant here: this test exercises the *configuration* path, not
    /// signature verification.
    fn write_trust_ring(dir: &Path) -> PathBuf {
        let path = dir.join("trust-ring.json");
        std::fs::write(
            &path,
            serde_json::json!({
                "keys": [{
                    "key_id": "key:test",
                    "key_version": 1,
                    "algorithm": "Ed25519",
                    "public_key_hex": "11".repeat(32),
                    "expires_at": null,
                    "revoked": false
                }]
            })
            .to_string(),
        )
        .expect("trust ring file is written");
        path
    }

    fn scratch_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "abe-cli-replay-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir is created");
        dir
    }

    /// ABE-N02: the verification service must not silently fall back to the
    /// in-memory replay guard. Without a replay database the server refuses to
    /// start.
    #[test]
    fn verification_service_without_replay_database_is_refused() {
        let dir = scratch_dir("no-db");
        let ring = write_trust_ring(&dir);

        let error = build_verifier(Some(ring.to_str().expect("utf-8 path")), None)
            .expect_err("a trust ring without a replay database must be refused");

        assert!(
            error.contains("persistent replay guard"),
            "the error must name the missing guarantee: {error}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A replay database without a trust ring is a configuration mistake that
    /// would otherwise be a silent no-op.
    #[test]
    fn replay_database_without_trust_ring_is_refused() {
        let dir = scratch_dir("no-ring");
        let db = dir.join("replay.db");

        let error = build_verifier(None, Some(db.to_str().expect("utf-8 path")))
            .expect_err("a replay database without a trust ring must be refused");

        assert!(
            error.contains("ABE_TRUST_KEYS"),
            "the error must name the missing trust ring: {error}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Without a trust ring there is no verification service at all — and
    /// therefore no verifier is installed.
    #[test]
    fn no_trust_ring_means_no_verifier() {
        assert!(
            build_verifier(None, None)
                .expect("an unconfigured service is not an error")
                .is_none(),
            "no trust ring must not install a verifier"
        );
    }

    /// ABE-N02: with a trust ring and a replay database the service runs on
    /// the persistent guard, and the database is really created on disk.
    #[test]
    fn configured_service_uses_the_persistent_replay_guard() {
        let dir = scratch_dir("persistent");
        let ring = write_trust_ring(&dir);
        let db = dir.join("replay.db");

        let verifier = build_verifier(
            Some(ring.to_str().expect("utf-8 path")),
            Some(db.to_str().expect("utf-8 path")),
        )
        .expect("a fully configured service starts")
        .expect("a configured service installs a verifier");

        assert!(
            !verifier.ring().keys.is_empty(),
            "the configured trust ring is the one that is used"
        );
        assert!(
            db.exists(),
            "the replay database must be created on disk, not kept in memory"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// An unreadable replay database must stop the service instead of
    /// degrading to an in-memory guard.
    #[test]
    fn unopenable_replay_database_is_refused() {
        let dir = scratch_dir("bad-db");
        let ring = write_trust_ring(&dir);
        // A directory is not a database file: opening it must fail.
        let db = dir.join("replay-as-a-directory");
        std::fs::create_dir_all(&db).expect("directory is created");

        let error = build_verifier(
            Some(ring.to_str().expect("utf-8 path")),
            Some(db.to_str().expect("utf-8 path")),
        )
        .expect_err("an unopenable replay database must be refused");

        assert!(
            error.contains("replay database"),
            "the error must name the replay database: {error}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod coverage_dimension_tests {
    use super::*;

    #[test]
    fn five_dimensions_are_explicit_and_data_sourced() {
        let executions = vec![serde_json::json!({
            "analysis": {
                "coverage": {
                    "metrics": [
                        {"metric": "states", "covered": 8, "model_element_total": 10},
                        {"metric": "transitions", "covered": 1, "model_element_total": 4},
                        {"metric": "actions", "covered": 2, "model_element_total": 2},
                    ]
                },
                "design_to_runtime": {"runtime_events": 20, "mapped_events": 18},
                "outcome_counts": {
                    "conformant": 7,
                    "uncovered": 2,
                    "unexpected": 1,
                    "violated": 0,
                    "inconclusive": 0,
                },
            }
        })];

        let coverage = five_dimensional_coverage(&executions, &[]);
        let coverage = coverage.as_object().expect("coverage object");

        assert_eq!(coverage["projection"]["evaluated"].as_bool(), Some(false));
        assert_eq!(coverage["projection"]["covered"].as_u64(), None);

        assert_eq!(coverage["model"]["evaluated"].as_bool(), Some(true));
        assert_eq!(coverage["model"]["covered"].as_u64(), Some(11));
        assert_eq!(coverage["model"]["total"].as_u64(), Some(16));

        assert_eq!(coverage["runtime"]["evaluated"].as_bool(), Some(true));
        assert_eq!(coverage["runtime"]["covered"].as_u64(), Some(18));
        assert_eq!(coverage["runtime"]["total"].as_u64(), Some(20));

        assert_eq!(coverage["test"]["evaluated"].as_bool(), Some(true));
        assert_eq!(coverage["test"]["covered"].as_u64(), Some(7));
        assert_eq!(coverage["test"]["total"].as_u64(), Some(8));

        assert_eq!(coverage["requirement"]["evaluated"].as_bool(), Some(false));
        assert_eq!(coverage["requirement"]["covered"].as_u64(), None);
    }
}
