//! Alloy counterexample (instance) parsing and archiving (ABE-ENG-001 §8.3).
//!
//! An instance found by Alloy is a candidate counterexample meaning the checked assertion does not hold. Archiving keeps only
//! solutions in `key = value` / `key -> tuple` form, discarding solver timing and statistics lines,
//! so two archives of the same input are byte-for-byte identical.

use std::path::{Path, PathBuf};

use abe_model::CounterExample;

/// Parse an instance from Alloy Analyzer output.
///
/// Keep only reproducible structured assignments; volatile runtime statistics such as `Solver=`, `...ms.`, `vars.`/`clauses`
/// are all discarded.
pub fn parse_output(property_id: &str, tool_version: &str, output: &str) -> CounterExample {
    let mut example = CounterExample::new(
        property_id,
        "alloy",
        tool_version,
        "the alloy analyzer reported an instance for the checked property (counterexample candidate)",
    );

    let mut assignments: Vec<(String, String)> = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || is_volatile(trimmed) {
            continue;
        }
        let separator = match (trimmed.find('='), trimmed.find("->")) {
            (Some(eq), Some(arrow)) if eq < arrow => "=",
            (Some(_), Some(_)) => "->",
            (Some(_), None) => "=",
            (None, Some(_)) => "->",
            (None, None) => continue,
        };
        let Some((key, value)) = trimmed.split_once(separator) else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() || value.is_empty() || key.contains(' ') {
            continue;
        }
        assignments.push((key.to_string(), value.to_string()));
    }

    if assignments.is_empty() {
        example.notes.push(
            "the analyzer output did not contain a parseable instance; only the verdict is recorded"
                .to_string(),
        );
    } else {
        example.push_step(assignments);
    }

    example
}

fn is_volatile(trimmed: &str) -> bool {
    trimmed.starts_with("Solver=")
        || trimmed.starts_with("Executing ")
        || trimmed.contains(" vars.")
        || trimmed.contains(" clauses.")
        || trimmed.contains("primary vars")
        || trimmed.ends_with("ms.")
        || trimmed.starts_with("---")
        || trimmed.starts_with('#')
}

/// Counterexample archive file name (fixed, no path information).
pub fn archive_file_name(property_id: &str) -> String {
    let sanitized: String = property_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let sanitized = if sanitized.is_empty() {
        "property".to_string()
    } else {
        sanitized
    };
    format!("{sanitized}.counterexample.json")
}

/// Write the counterexample to a directory (JSON, human-readable).
pub fn write_archive(example: &CounterExample, dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(archive_file_name(&example.property_id));
    let mut body = example.canonical_json();
    body.push('\n');
    std::fs::write(&path, body)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALLOY_OUTPUT: &str = "\
Executing \"Run check$1 for 4\"
   Solver=sat4j Bitwidth=0 MaxSeq=0 SkolemDepth=1 Symmetry=20
   2 vars. 3 primary vars. 4 clauses. 26ms.
   Instance found. Predicate is consistent. 1ms.
---INSTANCE---
integers={}
univ={S1$0, S2$0}
State={S1$0, S2$0}
Transition.from={T1$0->S1$0}
Transition.to={T1$0->S2$0}
";

    #[test]
    fn parses_instance_and_drops_solver_noise() {
        let example = parse_output("structural", "6.2.0", ALLOY_OUTPUT);
        assert_eq!(example.verifier_id, "alloy");
        assert_eq!(example.trace.len(), 1);
        let assignments = &example.trace[0].assignments;
        assert_eq!(
            assignments.get("State").map(String::as_str),
            Some("{S1$0, S2$0}")
        );
        assert_eq!(
            assignments.get("Transition.from").map(String::as_str),
            Some("{T1$0->S1$0}")
        );
        assert!(
            !assignments.keys().any(|key| key.contains("Solver")),
            "solver metadata must not leak into the archive"
        );
        assert_eq!(example.notes.len(), 0);
    }

    #[test]
    fn parsing_is_deterministic_across_runs() {
        let first = parse_output("structural", "6.2.0", ALLOY_OUTPUT);
        let second = parse_output("structural", "6.2.0", ALLOY_OUTPUT);
        assert_eq!(first.canonical_json(), second.canonical_json());
        assert_eq!(first.digest(), second.digest());

        let rerun = ALLOY_OUTPUT
            .replace("26ms.", "31ms.")
            .replace("1ms.", "9ms.");
        assert_eq!(
            parse_output("structural", "6.2.0", &rerun).digest(),
            first.digest(),
            "solver timing must not change the archived evidence"
        );
    }

    #[test]
    fn unparseable_output_still_yields_a_readable_counterexample() {
        let example = parse_output("structural", "6.2.0", "Instance found.\n");
        assert!(example.trace.is_empty());
        assert_eq!(example.notes.len(), 1);
        assert!(!example.render().trim().is_empty());
    }
}
