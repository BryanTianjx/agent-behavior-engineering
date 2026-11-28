//! TLC 反例解析与归档（ABE-ENG-001 §8.3、§12.4 POC-013）。
//!
//! 反例是证据：只有 TLC **真的**报告了反例，才构造 [`CounterExample`]。
//! 归档只保留归一化后的状态序列，丢弃耗时 / 进度 / 覆盖率等易变行，
//! 因此同一输入两次运行得到逐字节相同的归档与摘要。

use std::path::{Path, PathBuf};

use abe_model::CounterExample;

/// 从 TLC 输出解析反例。
///
/// 解析规则（对 TLC 1.7.x 的文本输出）：
/// - `<name> is violated` 之类的行构成一句可读摘要；
/// - `STATE <n>:` / `State <n>:` 开启一个新状态；
/// - 以 `/\` 或 `\/` 开头的行是 `变量 = 值` 赋值；
/// - 其余行（进度、耗时、覆盖率）一律忽略，避免把易变内容写进证据。
pub fn parse_output(property_id: &str, tool_version: &str, output: &str) -> CounterExample {
    let summary = summarize(output);
    let mut example = CounterExample::new(property_id, "tla", tool_version, summary);

    let mut assignments: Vec<(String, String)> = Vec::new();
    let mut in_state = false;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if is_state_header(trimmed) {
            if in_state || !assignments.is_empty() {
                example.push_step(std::mem::take(&mut assignments));
            }
            in_state = true;
            continue;
        }

        if let Some(rest) = strip_conjunct(trimmed) {
            if let Some((variable, value)) = rest.split_once('=') {
                let variable = variable.trim();
                if !variable.is_empty() {
                    assignments.push((variable.to_string(), value.trim().to_string()));
                }
            }
        }
    }

    if in_state || !assignments.is_empty() {
        example.push_step(assignments);
    }

    if example.trace.is_empty() {
        example.notes.push(
            "the tool output did not contain a parseable state trace; only the verdict is recorded"
                .to_string(),
        );
    }

    example
}

/// 反例归档文件名（固定、无路径信息）。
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

/// 把反例写入目录（JSON，可读）。
///
/// 同一反例重复写入得到逐字节相同的文件；内容即 `canonical_json` + 换行。
pub fn write_archive(example: &CounterExample, dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(archive_file_name(&example.property_id));
    let mut body = example.canonical_json();
    body.push('\n');
    std::fs::write(&path, body)?;
    Ok(path)
}

fn is_state_header(trimmed: &str) -> bool {
    let upper = trimmed.to_ascii_uppercase();
    upper.starts_with("STATE ") && upper.contains(':')
}

fn strip_conjunct(trimmed: &str) -> Option<&str> {
    trimmed
        .strip_prefix("/\\")
        .or_else(|| trimmed.strip_prefix("\\/"))
        .map(str::trim)
}

/// 从工具输出中提取一句稳定的摘要（不包含耗时/路径）。
fn summarize(output: &str) -> String {
    for line in output.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("is violated") {
            return format!("the external model checker reported a violation: {trimmed}");
        }
    }
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Deadlock reached") {
            return "the external model checker reported a deadlock".to_string();
        }
    }
    "the external model checker reported a counterexample".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TLC_OUTPUT: &str = "\
TLC2 Version 2.19 of 08 August 2024 (rev: 3a1c4b2)
Running breadth-first search Model-Checking with fp 11 and seed 1 with 1 workers on 1 states.
Starting... (2026-11-28 22:00:00)
Progress(1) at 1s: 2 states generated, 1 distinct states found, 0 states left on queue.
Error: Invariant I2 is violated.
Error: The behavior up to this point is:
STATE 1: <Initial predicate>
/\\ state = \"CREATED\"
/\\ attempt = 0
STATE 2: <Action line 1>
/\\ state = \"RUNNING\"
/\\ attempt = 0
STATE 3: <Action line 2>
/\\ state = \"WAITING_TOOL\"
/\\ attempt = 1
Finished in 02s at (2026-11-28 22:00:02)
3 states generated, 3 distinct states found, 0 states left on queue.
The depth of the complete state graph search is 3.
";

    #[test]
    fn parses_state_trace_and_summary() {
        let example = parse_output("I2", "1.7.4", TLC_OUTPUT);
        assert_eq!(example.schema, abe_model::COUNTEREXAMPLE_SCHEMA);
        assert_eq!(example.verifier_id, "tla");
        assert_eq!(example.trace.len(), 3);
        assert_eq!(example.trace[0].step, 1);
        assert_eq!(
            example.trace[0]
                .assignments
                .get("state")
                .map(String::as_str),
            Some("\"CREATED\"")
        );
        assert_eq!(
            example.trace[2]
                .assignments
                .get("attempt")
                .map(String::as_str),
            Some("1")
        );
        assert!(example.summary.contains("Invariant I2 is violated"));
        assert_eq!(example.notes.len(), 0);
    }

    #[test]
    fn parsing_is_deterministic_across_runs() {
        let first = parse_output("I2", "1.7.4", TLC_OUTPUT);
        let second = parse_output("I2", "1.7.4", TLC_OUTPUT);
        assert_eq!(first.canonical_json(), second.canonical_json());
        assert_eq!(first.digest(), second.digest());
        assert_eq!(first.render(), second.render());
    }

    #[test]
    fn volatile_timing_lines_do_not_change_the_archive() {
        let rerun = TLC_OUTPUT
            .replace("Progress(1) at 1s", "Progress(3) at 7s")
            .replace("Finished in 02s", "Finished in 19s");
        assert_ne!(TLC_OUTPUT, rerun);
        assert_eq!(
            parse_output("I2", "1.7.4", TLC_OUTPUT).digest(),
            parse_output("I2", "1.7.4", &rerun).digest(),
            "timing/progress lines must not leak into the archived evidence"
        );
    }

    #[test]
    fn unparseable_output_still_yields_a_readable_counterexample() {
        let example = parse_output("I2", "1.7.4", "Error: Invariant I2 is violated.\n");
        assert!(example.trace.is_empty());
        assert_eq!(example.notes.len(), 1);
        assert!(!example.render().trim().is_empty());
    }

    #[test]
    fn archive_file_name_is_path_free_and_stable() {
        assert_eq!(
            archive_file_name("I2/violated:step"),
            "I2_violated_step.counterexample.json"
        );
        assert_eq!(archive_file_name(""), "property.counterexample.json");
    }
}
