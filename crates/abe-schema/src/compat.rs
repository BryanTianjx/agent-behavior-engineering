//! Canonical IR Schema compatibility comparison and reporting (ABE-GOV-02; ABE-ENG-001 §14, §15).
//!
//! This module expands two JSON Schemas into a "field path -> structural constraint" table, then takes the set difference,
//! producing three lists: **added / removed / changed**, and determines breaking changes per the third clause of ENG-001 §15 and
//! §3.2 of the Version Compatibility and Migration Policy:
//!
//! - Deleting / renaming a field => breaking;
//! - A change in field type => breaking;
//! - Tightening a constraint (adding a required field, narrowing an enum, `additionalProperties` false,
//!   tightening pattern / format / length bounds) => breaking;
//! - Adding an **optional** field, loosening a constraint, or widening an enum => compatible.
//!
//! The report is a **deterministic** artifact: no timestamps, no random values, fields and properties sorted by path;
//! two runs on the same pair of Schemas produce byte-identical output. The baseline must be given by the caller with a reproducible source
//! (a git reference or a file in the repository); ad-hoc local temporary copies are not accepted.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use abe_core::{Digest, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Format identifier of the machine-readable report. Any format mismatch is rejected on parse.
pub const REPORT_FORMAT: &str = "abe.ir-schema-compatibility/v1";

/// JSON Schema structural keywords that participate in the comparison.
///
/// Purely documentary fields such as `description` / `title` / `examples` do **not** participate in the comparison:
/// they do not affect whether an existing package passes structural validation, and including them would only drown out the real structural differences.
const STRUCTURAL_KEYWORDS: &[&str] = &[
    "type",
    "enum",
    "const",
    "pattern",
    "format",
    "minLength",
    "maxLength",
    "minItems",
    "maxItems",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "multipleOf",
    "uniqueItems",
    "additionalProperties",
];

/// Identifier for a single Schema: the report must make clear which two Schemas were compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaRef {
    /// Source label (for example `git:origin/main` or a repository-relative path).
    pub label: String,
    /// `$id` (if declared).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_id: Option<String>,
    /// `title` (if declared).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Content SHA-256 (lowercase hexadecimal).
    pub digest: String,
    /// Byte count.
    pub bytes: usize,
}

/// A property-level difference on a single field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributeDelta {
    /// Structural keyword name (`required` indicates a change in requiredness).
    pub attribute: String,
    /// Value before the change; `None` if absent.
    pub before: Option<String>,
    /// Value after the change; `None` if absent.
    pub after: Option<String>,
    /// Whether this difference breaks compatibility.
    pub breaking: bool,
    /// Human-readable description.
    pub summary: String,
}

/// An added / removed / changed entry for a field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    /// Canonical field path; the root is `""`, and properties have the form
    /// `/properties/agent_definition/properties/kind`.
    pub path: String,
    /// Whether this entry breaks compatibility.
    pub breaking: bool,
    /// Human-readable summary.
    pub summary: String,
    /// Property-level differences; empty for added / removed entries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deltas: Vec<AttributeDelta>,
}

/// Compatibility difference report (machine-readable body).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaDiff {
    /// Report format identifier, always [`REPORT_FORMAT`].
    pub format: String,
    /// Baseline Schema identifier.
    pub baseline: SchemaRef,
    /// Current Schema identifier.
    pub current: SchemaRef,
    /// List of added fields (sorted by path).
    pub added: Vec<FieldChange>,
    /// List of removed fields (sorted by path).
    pub removed: Vec<FieldChange>,
    /// List of changed fields (sorted by path).
    pub changed: Vec<FieldChange>,
    /// Whether there are breaking changes.
    pub breaking: bool,
    /// Reasons for breaking changes (sorted and deduplicated).
    pub breaking_reasons: Vec<String>,
}

/// Report verification verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportVerification {
    /// Failed items; empty means passed.
    pub problems: Vec<String>,
    /// Whether the actual differences break compatibility.
    pub breaking: bool,
    /// Number of actually added fields.
    pub added: usize,
    /// Number of actually removed fields.
    pub removed: usize,
    /// Number of actually changed fields.
    pub changed: usize,
}

impl ReportVerification {
    /// Whether it passed.
    pub fn passed(&self) -> bool {
        self.problems.is_empty()
    }
}

/// Comparison metadata for a field: requiredness + structural keyword values.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct FieldMeta {
    /// Whether it appears in the parent object's `required` list.
    required: bool,
    /// Structural keyword -> canonical value.
    attributes: BTreeMap<String, String>,
}

impl SchemaDiff {
    /// Compare two Schema documents and produce a report.
    ///
    /// `baseline_label` / `current_label` are reproducible source labels given by the caller
    /// (for example `git:<sha>` or a repository-relative path); the report thereby attests to the baseline source.
    pub fn compute(
        baseline_label: &str,
        baseline_raw: &str,
        current_label: &str,
        current_raw: &str,
    ) -> Result<Self> {
        let baseline_value = parse_schema(baseline_raw, baseline_label)?;
        let current_value = parse_schema(current_raw, current_label)?;

        let baseline = schema_ref(&baseline_value, baseline_raw, baseline_label);
        let current = schema_ref(&current_value, current_raw, current_label);

        let (added, removed, changed) = diff_maps(
            &flatten_schema(&baseline_value),
            &flatten_schema(&current_value),
        );

        let mut breaking_reasons: Vec<String> = added
            .iter()
            .chain(&removed)
            .chain(&changed)
            .filter(|change| change.breaking)
            .map(|change| format!("{}: {}", display_path(&change.path), change.summary))
            .collect();
        breaking_reasons.sort();
        breaking_reasons.dedup();

        Ok(Self {
            format: REPORT_FORMAT.to_string(),
            baseline,
            current,
            breaking: !breaking_reasons.is_empty(),
            breaking_reasons,
            added,
            removed,
            changed,
        })
    }

    /// Parse a committed machine-readable report.
    pub fn from_json(raw: &str) -> Result<Self> {
        let diff: Self = serde_json::from_str(raw).map_err(|e| {
            Error::Serialization(format!("compatibility report is not valid JSON: {e}"))
        })?;
        if diff.format != REPORT_FORMAT {
            return Err(Error::Other(format!(
                "unsupported compatibility report format `{}` (expected `{REPORT_FORMAT}`)",
                diff.format
            )));
        }
        Ok(diff)
    }

    /// Serialize into a machine-readable report (with a trailing newline for byte-for-byte comparison).
    pub fn to_json(&self) -> Result<String> {
        let mut text = serde_json::to_string_pretty(self).map_err(|e| {
            Error::Serialization(format!("cannot serialize compatibility report: {e}"))
        })?;
        text.push('\n');
        Ok(text)
    }

    /// Whether there are no structural differences.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }

    /// Total number of entries across the three lists.
    pub fn total(&self) -> usize {
        self.added.len() + self.removed.len() + self.changed.len()
    }

    /// Render a human-readable report (Markdown).
    pub fn markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("# Canonical IR Schema Compatibility Report\n\n");
        out.push_str(
            "> This file is generated by `abe schema compatibility-report`; do not edit it manually.\n\
             > To regenerate: `abe schema compatibility-report --baseline-ref <ref>` \
             --current <schema> \
             --json-out <report.json> \
             --markdown-out <report.md>`\n\n",
        );
        out.push_str("| Item | Baseline | Current |\n| --- | --- | --- |\n");
        let _ = writeln!(
            out,
            "| Source | `{}` | `{}` |",
            self.baseline.label, self.current.label
        );
        let _ = writeln!(
            out,
            "| `$id` | `{}` | `{}` |",
            self.baseline.schema_id.as_deref().unwrap_or("—"),
            self.current.schema_id.as_deref().unwrap_or("—")
        );
        let _ = writeln!(
            out,
            "| SHA-256 | `{}` | `{}` |",
            self.baseline.digest, self.current.digest
        );
        let _ = writeln!(
            out,
            "| Bytes | {} | {} |",
            self.baseline.bytes, self.current.bytes
        );
        out.push('\n');

        if self.is_empty() {
            out.push_str("## Conclusion: No Structural Differences\n\nThe structural constraints of the two Schemas match item by item; no migration is needed.\n\n");
        } else if self.breaking {
            let _ = writeln!(
                out,
                "## Conclusion: Breaking Changes ({} items total, {} break compatibility)\n",
                self.total(),
                self.breaking_reasons.len()
            );
            out.push_str(
                "Per the Version Compatibility and Migration Policy (ABE-POL-VER-001) §3.2, a breaking change must bump the \
                 `schema_version` major version and provide a migration report; the release gate will fail because of this report.\n\n"
            );
            out.push_str("Breaking items:\n\n");
            for reason in &self.breaking_reasons {
                let _ = writeln!(out, "- {reason}");
            }
            out.push('\n');
        } else {
            let _ = writeln!(
                out,
                "## Conclusion: Compatible Changes ({} items total, no breaking items)\n",
                self.total()
            );
        }

        push_table(&mut out, "Added fields", &self.added);
        push_table(&mut out, "Removed fields", &self.removed);
        push_table(&mut out, "Changed fields", &self.changed);
        out
    }

    /// Verify whether the "committed report" covers "this run's actual differences", and judge failure when there are breaking changes.
    ///
    /// `self` is the report in the repository and `actual` is the difference recomputed against the current baseline;
    /// `markdown` is the human-readable report in the repository (optional; if missing while there are real differences, that is a problem).
    pub fn verify(&self, actual: &SchemaDiff, markdown: Option<&str>) -> ReportVerification {
        let mut problems: Vec<String> = Vec::new();

        if actual.breaking {
            problems.push(format!(
                "Breaking changes must fail: {}",
                actual.breaking_reasons.join("; ")
            ));
        }

        if actual.breaking != self.breaking {
            problems.push(format!(
                "Report conclusion (breaking={}) is inconsistent with the actual difference (breaking={})",
                self.breaking, actual.breaking
            ));
        }

        for (section, reported, real) in [
            ("added", &self.added, &actual.added),
            ("removed", &self.removed, &actual.removed),
            ("changed", &self.changed, &actual.changed),
        ] {
            let reported_paths: BTreeSet<&str> = reported.iter().map(|c| c.path.as_str()).collect();
            let actual_paths: BTreeSet<&str> = real.iter().map(|c| c.path.as_str()).collect();
            for missing in actual_paths.difference(&reported_paths) {
                problems.push(format!(
                    "The report does not cover the actual {section} field `{}`",
                    display_path(missing)
                ));
            }
            for extra in reported_paths.difference(&actual_paths) {
                problems.push(format!(
                    "The report lists a {section} field `{}` that does not exist this time (report is stale)",
                    display_path(extra)
                ));
            }
        }

        if self.current.digest != actual.current.digest {
            problems.push(format!(
                "The report's current Schema digest `{}` is inconsistent with this Schema's `{}` (report is stale)",
                self.current.digest, actual.current.digest
            ));
        }

        if !actual.is_empty() && self.baseline.digest != actual.baseline.digest {
            problems.push(format!(
                "The report's baseline Schema digest `{}` is inconsistent with this baseline `{}` (please regenerate against the current baseline)",
                self.baseline.digest, actual.baseline.digest
            ));
        }

        if !actual.is_empty() {
            match markdown {
                None => problems.push(
                    "There are actual differences but no human-readable report (Markdown)"
                        .to_string(),
                ),
                Some(text) => {
                    for change in actual
                        .added
                        .iter()
                        .chain(&actual.removed)
                        .chain(&actual.changed)
                    {
                        let needle = display_path(&change.path);
                        if !text.contains(needle) {
                            problems.push(format!("The human-readable report does not contain the field path `{needle}`"));
                        }
                    }
                }
            }
        }

        ReportVerification {
            breaking: actual.breaking,
            added: actual.added.len(),
            removed: actual.removed.len(),
            changed: actual.changed.len(),
            problems,
        }
    }
}

fn push_table(out: &mut String, title: &str, items: &[FieldChange]) {
    let _ = writeln!(out, "## {title} ({})\n", items.len());
    if items.is_empty() {
        out.push_str("None.\n\n");
        return;
    }
    out.push_str("| Field Path | Breaking | Description |\n| --- | --- | --- |\n");
    for item in items {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} |",
            display_path(&item.path),
            if item.breaking { "Yes" } else { "No" },
            escape_cell(&item.summary)
        );
    }
    out.push('\n');
}

fn escape_cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// Path display in reports: the root node uses `$`; all others retain JSON Pointer form.
fn display_path(path: &str) -> &str {
    if path.is_empty() {
        "$"
    } else {
        path
    }
}

fn parse_schema(raw: &str, label: &str) -> Result<Value> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|e| Error::Serialization(format!("schema `{label}` is not valid JSON: {e}")))?;
    if !value.is_object() {
        return Err(Error::Other(format!(
            "schema `{label}` must be a JSON object at the document root"
        )));
    }
    Ok(value)
}

fn schema_ref(value: &Value, raw: &str, label: &str) -> SchemaRef {
    SchemaRef {
        label: label.to_string(),
        schema_id: value.get("$id").and_then(Value::as_str).map(str::to_string),
        title: value
            .get("title")
            .and_then(Value::as_str)
            .map(str::to_string),
        digest: Digest::of_str(raw).as_str().to_string(),
        bytes: raw.len(),
    }
}

fn flatten_schema(schema: &Value) -> BTreeMap<String, FieldMeta> {
    let mut out: BTreeMap<String, FieldMeta> = BTreeMap::new();
    collect_fields(schema, "", false, &mut out);
    out
}

/// Recursively expand a Schema: every object / property / `items` / composition branch becomes a path-bearing entry.
fn collect_fields(
    node: &Value,
    pointer: &str,
    required: bool,
    out: &mut BTreeMap<String, FieldMeta>,
) {
    let Some(object) = node.as_object() else {
        return;
    };

    let attributes: BTreeMap<String, String> = STRUCTURAL_KEYWORDS
        .iter()
        .filter_map(|key| {
            object
                .get(*key)
                .map(|value| ((*key).to_string(), canonical_value(key, value)))
        })
        .collect();
    out.insert(
        pointer.to_string(),
        FieldMeta {
            required,
            attributes,
        },
    );

    let required_names: BTreeSet<&str> = object
        .get("required")
        .and_then(Value::as_array)
        .map(|entries| entries.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    if let Some(properties) = object.get("properties").and_then(Value::as_object) {
        for (name, child) in properties {
            let child_pointer = format!("{pointer}/properties/{}", escape_pointer(name));
            collect_fields(
                child,
                &child_pointer,
                required_names.contains(name.as_str()),
                out,
            );
        }
    }

    if let Some(items) = object.get("items") {
        match items {
            Value::Array(entries) => {
                for (index, entry) in entries.iter().enumerate() {
                    collect_fields(entry, &format!("{pointer}/items/{index}"), false, out);
                }
            }
            _ => collect_fields(items, &format!("{pointer}/items"), false, out),
        }
    }

    if let Some(additional) = object.get("additionalProperties") {
        if additional.is_object() {
            collect_fields(
                additional,
                &format!("{pointer}/additionalProperties"),
                false,
                out,
            );
        }
    }

    for key in ["$defs", "definitions"] {
        if let Some(defs) = object.get(key).and_then(Value::as_object) {
            for (name, entry) in defs {
                collect_fields(
                    entry,
                    &format!("{pointer}/{key}/{}", escape_pointer(name)),
                    false,
                    out,
                );
            }
        }
    }

    for key in ["allOf", "anyOf", "oneOf", "prefixItems"] {
        if let Some(entries) = object.get(key).and_then(Value::as_array) {
            for (index, entry) in entries.iter().enumerate() {
                collect_fields(entry, &format!("{pointer}/{key}/{index}"), false, out);
            }
        }
    }
}

fn escape_pointer(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

fn canonical_value(key: &str, value: &Value) -> String {
    match key {
        "type" => match value {
            Value::Array(entries) => {
                let mut names: Vec<String> = entries.iter().map(compact).collect();
                names.sort();
                names.join("|")
            }
            _ => compact(value),
        },
        "enum" => {
            let mut values: Vec<String> = value
                .as_array()
                .map(|entries| entries.iter().map(compact).collect())
                .unwrap_or_default();
            values.sort();
            values.join("|")
        }
        _ => compact(value),
    }
}

fn compact(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| String::from("<unserializable>"))
}

fn diff_maps(
    baseline: &BTreeMap<String, FieldMeta>,
    current: &BTreeMap<String, FieldMeta>,
) -> (Vec<FieldChange>, Vec<FieldChange>, Vec<FieldChange>) {
    let mut added: Vec<FieldChange> = Vec::new();
    let mut removed: Vec<FieldChange> = Vec::new();
    let mut changed: Vec<FieldChange> = Vec::new();

    for (path, meta) in current {
        match baseline.get(path) {
            None => added.push(FieldChange {
                path: path.clone(),
                // Adding a required field immediately invalidates existing valid packages (ENG-001 §15, policy §3.2).
                breaking: meta.required,
                summary: if meta.required {
                    "Added required field (tightened requiredness constraint)".to_string()
                } else {
                    "Added optional field".to_string()
                },
                deltas: Vec::new(),
            }),
            Some(before) if before != meta => {
                let deltas = attribute_deltas(before, meta);
                let summary = deltas
                    .iter()
                    .map(|delta| delta.summary.clone())
                    .collect::<Vec<_>>()
                    .join("; ");
                changed.push(FieldChange {
                    path: path.clone(),
                    breaking: deltas.iter().any(|delta| delta.breaking),
                    summary,
                    deltas,
                });
            }
            Some(_) => {}
        }
    }

    for (path, meta) in baseline {
        if !current.contains_key(path) {
            removed.push(FieldChange {
                path: path.clone(),
                // Deleting a field necessarily breaks existing packages (policy §3.2 "Delete / rename a field").
                breaking: true,
                summary: if meta.required {
                    "Removed required field".to_string()
                } else {
                    "Removed field".to_string()
                },
                deltas: Vec::new(),
            });
        }
    }

    (added, removed, changed)
}

fn attribute_deltas(before: &FieldMeta, after: &FieldMeta) -> Vec<AttributeDelta> {
    let mut deltas: Vec<AttributeDelta> = Vec::new();

    if before.required != after.required {
        deltas.push(AttributeDelta {
            attribute: "required".to_string(),
            before: Some(before.required.to_string()),
            after: Some(after.required.to_string()),
            breaking: after.required,
            summary: if after.required {
                "Tightened requiredness constraint: optional -> required".to_string()
            } else {
                "Loosened requiredness constraint: required -> optional".to_string()
            },
        });
    }

    let keys: BTreeSet<&String> = before
        .attributes
        .keys()
        .chain(after.attributes.keys())
        .collect();
    for key in keys {
        let old = before.attributes.get(key);
        let new = after.attributes.get(key);
        if old == new {
            continue;
        }
        let (breaking, summary) = classify(key, old.map(String::as_str), new.map(String::as_str));
        deltas.push(AttributeDelta {
            attribute: key.clone(),
            before: old.cloned(),
            after: new.cloned(),
            breaking,
            summary,
        });
    }

    deltas
}

fn classify(attribute: &str, before: Option<&str>, after: Option<&str>) -> (bool, String) {
    let (Some(old), Some(new)) = (before, after) else {
        if after.is_some() {
            return (true, format!("Added constraint `{attribute}` (tightened)"));
        }
        // Removing a constraint is a loosening; but if `type` disappears, consumers lose their type basis, so treat it as breaking.
        let breaking = attribute == "type";
        return (
            breaking,
            format!("Removed constraint `{attribute}` (loosened)"),
        );
    };

    let tightened = match attribute {
        "type" | "pattern" | "format" | "const" => true,
        "enum" => enum_removes_values(old, new),
        "additionalProperties" => additional_properties_tightened(old, new),
        "uniqueItems" => old != "true" && new == "true",
        "minLength" | "minItems" | "minimum" | "exclusiveMinimum" | "multipleOf" => {
            match (numeric(old), numeric(new)) {
                (Some(old_value), Some(new_value)) => old_value < new_value,
                _ => true,
            }
        }
        "maxLength" | "maxItems" | "maximum" | "exclusiveMaximum" => {
            match (numeric(old), numeric(new)) {
                (Some(old_value), Some(new_value)) => old_value > new_value,
                _ => true,
            }
        }
        _ => true,
    };

    (tightened, format!("`{attribute}`: {old} -> {new}"))
}

fn enum_removes_values(old: &str, new: &str) -> bool {
    let old_values: BTreeSet<&str> = old.split('|').collect();
    let new_values: BTreeSet<&str> = new.split('|').collect();
    old_values.difference(&new_values).next().is_some()
}

fn additional_properties_tightened(old: &str, new: &str) -> bool {
    old != "false" && new == "false"
}

fn numeric(raw: &str) -> Option<f64> {
    raw.parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn document() -> Value {
        json!({
            "$id": "https://abe.dev/schemas/canonical-ir/v0.1/canonical-ir.schema.json",
            "title": "Fixture",
            "type": "object",
            "required": ["package_id", "states"],
            "additionalProperties": false,
            "properties": {
                "package_id": { "type": "string", "pattern": "^[a-z]{1,10}$" },
                "states": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["state_id"],
                        "properties": {
                            "state_id": { "type": "string" },
                            "kind": { "type": "string", "enum": ["initial", "terminal"] }
                        }
                    }
                }
            }
        })
    }

    fn raw(value: &Value) -> String {
        serde_json::to_string(value).expect("serialize")
    }

    fn diff(baseline: &Value, current: &Value) -> SchemaDiff {
        SchemaDiff::compute("baseline", &raw(baseline), "current", &raw(current)).expect("diff")
    }

    fn paths(changes: &[FieldChange]) -> Vec<&str> {
        changes.iter().map(|c| c.path.as_str()).collect()
    }

    #[test]
    fn identical_schemas_produce_empty_report() {
        let report = diff(&document(), &document());
        assert!(report.is_empty(), "expected empty diff, got {report:?}");
        assert!(!report.breaking);
        assert_eq!(report.total(), 0);
    }

    #[test]
    fn optional_addition_is_compatible() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "object" });
        let report = diff(&document(), &current);
        assert_eq!(paths(&report.added), vec!["/properties/metadata"]);
        assert!(report.removed.is_empty());
        assert!(report.changed.is_empty());
        assert!(!report.breaking, "optional addition must stay compatible");
    }

    #[test]
    fn required_addition_is_breaking() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "string" });
        current["required"] = json!(["package_id", "states", "metadata"]);
        let report = diff(&document(), &current);
        let change = report
            .added
            .iter()
            .find(|c| c.path == "/properties/metadata")
            .expect("metadata listed as added");
        assert!(change.breaking);
        assert!(report.breaking);
    }

    #[test]
    fn removal_is_breaking() {
        let mut current = document();
        current["properties"]
            .as_object_mut()
            .expect("object")
            .remove("package_id");
        current["required"] = json!(["states"]);
        let report = diff(&document(), &current);
        assert_eq!(paths(&report.removed), vec!["/properties/package_id"]);
        assert!(report.breaking);
    }

    #[test]
    fn type_change_is_breaking() {
        let mut current = document();
        current["properties"]["package_id"] = json!({ "type": "integer" });
        let report = diff(&document(), &current);
        let change = report
            .changed
            .iter()
            .find(|c| c.path == "/properties/package_id")
            .expect("package_id changed");
        assert!(change.breaking);
        assert!(change.deltas.iter().any(|d| d.attribute == "type"));
    }

    #[test]
    fn enum_widening_is_compatible_and_narrowing_is_breaking() {
        let kind_path = "/properties/states/items/properties/kind";

        let mut widened = document();
        widened["properties"]["states"]["items"]["properties"]["kind"]["enum"] =
            json!(["initial", "terminal", "intermediate"]);
        let report = diff(&document(), &widened);
        let change = report
            .changed
            .iter()
            .find(|c| c.path == kind_path)
            .expect("kind changed");
        assert!(!change.breaking, "adding an enum value is compatible");
        assert!(!report.breaking);

        let mut narrowed = document();
        narrowed["properties"]["states"]["items"]["properties"]["kind"]["enum"] =
            json!(["initial"]);
        let report = diff(&document(), &narrowed);
        let change = report
            .changed
            .iter()
            .find(|c| c.path == kind_path)
            .expect("kind changed");
        assert!(change.breaking, "removing an enum value is breaking");
    }

    #[test]
    fn required_tightening_is_breaking() {
        let mut current = document();
        current["properties"]["states"]["items"]["required"] = json!(["state_id", "kind"]);
        let report = diff(&document(), &current);
        let change = report
            .changed
            .iter()
            .find(|c| c.path == "/properties/states/items/properties/kind")
            .expect("kind became required");
        assert!(change.breaking);
        assert!(change.deltas.iter().any(|d| d.attribute == "required"));
    }

    #[test]
    fn additional_properties_true_to_false_is_breaking() {
        let mut baseline = document();
        baseline["additionalProperties"] = json!(true);
        let report = diff(&baseline, &document());
        let change = report
            .changed
            .iter()
            .find(|c| c.path.is_empty())
            .expect("root changed");
        assert!(change.breaking);
    }

    #[test]
    fn report_is_deterministic() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "object" });
        current["properties"]["states"]["items"]["properties"]["kind"]["enum"] =
            json!(["initial", "terminal", "intermediate"]);
        current["properties"]
            .as_object_mut()
            .expect("object")
            .remove("package_id");
        current["required"] = json!(["states"]);

        let first = diff(&document(), &current).to_json().expect("json");
        let second = diff(&document(), &current).to_json().expect("json");
        assert_eq!(first, second, "same schema pair must render identically");
        assert_eq!(
            diff(&document(), &current).markdown(),
            diff(&document(), &current).markdown()
        );
    }

    #[test]
    fn markdown_lists_all_three_sections() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "object" });
        current["properties"]["states"]["items"]["properties"]["kind"]["enum"] = json!(["initial"]);
        current["properties"]
            .as_object_mut()
            .expect("object")
            .remove("package_id");
        current["required"] = json!(["states"]);

        let report = diff(&document(), &current);
        let markdown = report.markdown();
        assert!(markdown.contains("## Added fields (1)"), "{markdown}");
        assert!(markdown.contains("## Removed fields (1)"), "{markdown}");
        assert!(markdown.contains("## Changed fields (1)"), "{markdown}");
        assert!(markdown.contains("/properties/package_id"), "{markdown}");
        assert!(markdown.contains("Breaking Changes"), "{markdown}");
    }

    #[test]
    fn verify_accepts_matching_report_and_rejects_drift() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "object" });
        let actual = diff(&document(), &current);
        let markdown = actual.markdown();

        let matching = SchemaDiff::from_json(&actual.to_json().expect("json")).expect("parse");
        let verification = matching.verify(&actual, Some(&markdown));
        assert!(verification.passed(), "{verification:?}");

        let mut stale = matching.clone();
        stale.added.clear();
        let verification = stale.verify(&actual, Some(&markdown));
        assert!(!verification.passed());
        assert!(verification
            .problems
            .iter()
            .any(|p| p.contains("does not cover the actual added field")));

        let mut extra = matching.clone();
        extra.removed.push(FieldChange {
            path: "/properties/ghost".to_string(),
            breaking: true,
            summary: "Removed field".to_string(),
            deltas: Vec::new(),
        });
        let verification = extra.verify(&actual, Some(&markdown));
        assert!(verification
            .problems
            .iter()
            .any(|p| p.contains("report is stale")));

        let verification = matching.verify(&actual, None);
        assert!(verification
            .problems
            .iter()
            .any(|p| p.contains("no human-readable report")));
    }

    #[test]
    fn verify_fails_on_breaking_change() {
        let mut current = document();
        current["properties"]
            .as_object_mut()
            .expect("object")
            .remove("package_id");
        current["required"] = json!(["states"]);
        let actual = diff(&document(), &current);
        let report = SchemaDiff::from_json(&actual.to_json().expect("json")).expect("parse");

        let verification = report.verify(&actual, Some(&actual.markdown()));
        assert!(!verification.passed());
        assert!(verification.breaking);
        assert!(verification
            .problems
            .iter()
            .any(|p| p.contains("Breaking changes must fail")));
    }

    #[test]
    fn json_round_trip_keeps_sections() {
        let mut current = document();
        current["properties"]["metadata"] = json!({ "type": "object" });
        current["properties"]["states"]["items"]["properties"]["kind"]["enum"] = json!(["initial"]);
        let report = diff(&document(), &current);
        let encoded = report.to_json().expect("json");
        let decoded = SchemaDiff::from_json(&encoded).expect("parse");
        assert_eq!(report, decoded);
    }

    #[test]
    fn rejects_unknown_report_format() {
        let encoded = diff(&document(), &document())
            .to_json()
            .expect("json")
            .replace(REPORT_FORMAT, "abe.ir-schema-compatibility/v0");
        let error = SchemaDiff::from_json(&encoded).expect_err("format must be validated");
        assert!(error
            .to_string()
            .contains("unsupported compatibility report format"));
    }
}
