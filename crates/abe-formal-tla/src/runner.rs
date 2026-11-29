//! TLC 子进程调用。
//!
//! 外部工具以**受限子进程**运行（ABE-ENG-001 §11）：
//! - 固定工具版本；
//! - 超时上限；
//! - 内存上限；
//! - 默认不允许网络访问。
//!
//! 调用形式**不**在代码里自成一套：启动器、主类、产物名与参数顺序都来自
//! `tools/tla/tool.lock.json`，并由 `tests/argv_contract.rs` 逐 token 钉住
//! （QA-002：此前代码把性质 ID 当成 `-config` 的文件名，与登记清单不一致，
//! 工具装好后必然立刻失败）。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use abe_core::{Error, Result};
use abe_model::Property;

/// 未登记产物名时的回退值（**不是**版本声明，仅用于定位文件）。
const FALLBACK_ARTIFACT_NAME: &str = "tla2tools.jar";

/// 未登记主类时的回退值（清单缺失时工具本来就不可用）。
const FALLBACK_MAIN_CLASS: &str = "tlc2.TLC";

/// 投影模块里由转换不变量生成的不变量算子前缀（与 `projector` 一致）。
const INVARIANT_PREFIX: &str = "Invariant_";

/// TLC 执行结论。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TlcOutcome {
    /// 性质成立。
    Verified,
    /// 发现反例。
    CounterexampleFound,
    /// 结论未知。
    Unknown,
    /// 超时。
    Timeout,
    /// 工具错误。
    ToolError,
    /// 工具不可用。
    ToolUnavailable,
}

impl TlcOutcome {
    /// 是否判定为通过。**只有** `Verified` 才是通过。
    pub fn is_verified(&self) -> bool {
        matches!(self, TlcOutcome::Verified)
    }
}

/// 启动方式。
///
/// 生产路径是 [`TlcLaunch::Pinned`]：`<launcher> -cp <workdir>/<artifact> <main_class> …`，
/// 与 `tools/tla/tool.lock.json` 的 `invocation` 一一对应。
/// [`TlcLaunch::Direct`] 只用于显式指定一个可执行文件（测试替身、本地包装脚本），
/// 没有 `-cp` 前缀，因此**不能**被当作「与登记清单对齐」的调用。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TlcLaunch {
    /// 按登记清单用 `<launcher> -cp <jar> <main_class>` 启动。
    #[default]
    Pinned,
    /// 直接执行给定启动器（无 `-cp` 前缀）。
    Direct,
}

/// `materialize` 落盘后的工具输入。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterializedTla {
    /// 投影出的 `.tla` 模块。
    pub module: PathBuf,
    /// 与模块配套的 `.cfg` 配置（`-config` 的实参）。
    pub config: PathBuf,
}

/// TLC 运行器。
#[derive(Clone, Debug)]
pub struct TlcRunner {
    /// 启动器可执行文件（`Pinned` 时是登记清单的 `launcher`，即 `java`）。
    pub binary: String,
    /// 启动方式。
    pub launch: TlcLaunch,
    /// 显式指定的产物 jar；`None` 时按 `<workdir>/<artifact.name>` 定位。
    pub jar: Option<PathBuf>,
    /// 锁定的工具版本。
    pub tool_version: String,
    /// 超时秒数。
    pub timeout_seconds: u64,
    /// 内存上限（MB）。
    pub memory_limit_mb: u64,
    /// 模块落盘目录（`None` 时使用系统临时目录下的 `abe-formal-tla/`）。
    ///
    /// 工具输入必须落盘才可复跑；目录只影响路径，不影响被检查内容。
    pub workdir: Option<PathBuf>,
    /// 反例归档目录（`None` 时只把反例写进报告，不落盘）。
    pub archive_dir: Option<PathBuf>,
}

impl Default for TlcRunner {
    fn default() -> Self {
        Self {
            // 启动器、主类与版本都来自 `tools/tla/tool.lock.json`（ABE-ENG-001 §4、§11）：
            // 不在代码里写死版本字符串，也不假设 PATH 上有一个 `tlc2` 包装脚本。
            binary: crate::toolchain::pinned_launcher()
                .unwrap_or("java")
                .to_string(),
            launch: TlcLaunch::Pinned,
            jar: None,
            tool_version: crate::toolchain::pinned_version()
                .unwrap_or(crate::toolchain::UNREGISTERED_VERSION)
                .to_string(),
            timeout_seconds: 60,
            memory_limit_mb: 2048,
            workdir: None,
            archive_dir: None,
        }
    }
}

impl TlcRunner {
    /// 构造运行器，直接使用给定启动器（[`TlcLaunch::Direct`]）。
    ///
    /// 显式给出启动器意味着调用方自己负责启动前缀，因此该路径不参与
    /// 「argv 与登记清单一致」的契约；需要契约保证时用 `TlcRunner::default()`。
    pub fn new(binary: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            launch: TlcLaunch::Direct,
            ..Self::default()
        }
    }

    /// 设置启动方式。
    pub fn with_launch(mut self, launch: TlcLaunch) -> Self {
        self.launch = launch;
        self
    }

    /// 显式指定产物 jar（覆盖 `<workdir>/<artifact.name>`）。
    pub fn with_jar(mut self, jar: impl Into<PathBuf>) -> Self {
        self.jar = Some(jar.into());
        self
    }

    /// 产物 jar 路径：`with_jar` 优先，否则是登记产物名在本次工作目录下的路径。
    pub fn jar_path(&self) -> PathBuf {
        if let Some(jar) = &self.jar {
            return jar.clone();
        }
        let artifact = crate::toolchain::pinned_artifact_name().unwrap_or(FALLBACK_ARTIFACT_NAME);
        self.resolved_workdir().join(artifact)
    }

    /// 本次生效的工作目录（`workdir` 未设置时用系统临时目录下的固定子目录）。
    fn resolved_workdir(&self) -> PathBuf {
        self.workdir
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("abe-formal-tla"))
    }

    /// 设置反例归档目录。
    pub fn with_archive_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.archive_dir = Some(dir.into());
        self
    }

    /// 设置模块落盘目录。
    pub fn with_workdir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.workdir = Some(dir.into());
        self
    }

    /// 实际交给启动器的参数表（含程序名，不含任何隐式参数）。
    ///
    /// 这是与 `tools/tla/tool.lock.json` 的 `invocation` 对齐的**唯一**构造点：
    /// `run()` 直接用它拼 `Command`，契约用例也断言它，因此「测试绿」与
    /// 「真实调用形式」不可能各说各话。
    ///
    /// 两处刻意**不出现**的参数（QA-002 / QA-003）：
    /// - `-deadlock`：TLC 的参数说明是「if specified, DO NOT CHECK FOR DEADLOCK」。
    ///   带上它会让 ABE 解析的 `Deadlock reached` 分支永不可达，并把存在死锁的
    ///   规格报成「没有错误」。TLC 默认检查死锁，正是这里要的语义。
    /// - `-timeout`：TLC 1.7.4 的官方参数表里没有这个 CLI 选项。墙钟超时由
    ///   ABE 的子进程监督强制（见 [`TlcRunner::run`]），结论映射为 `TIMEOUT`；
    ///   塞进一个未经确认的 token 只会让真实执行的每一次都变成工具错误。
    pub fn command_argv(&self, config: &Path, module: &Path) -> Vec<String> {
        let mut argv = Vec::new();
        match self.launch {
            TlcLaunch::Pinned => {
                let main_class = crate::toolchain::pinned_main_class()
                    .unwrap_or(FALLBACK_MAIN_CLASS)
                    .to_string();
                argv.push(self.binary.clone());
                argv.push("-cp".to_string());
                argv.push(self.jar_path().to_string_lossy().to_string());
                argv.push(main_class);
            }
            TlcLaunch::Direct => argv.push(self.binary.clone()),
        }
        argv.push("-config".to_string());
        argv.push(config.to_string_lossy().to_string());
        argv.push("-workers".to_string());
        argv.push("1".to_string());
        argv.push(module.to_string_lossy().to_string());
        argv
    }

    /// 把工具输入落盘（`.tla` 模块 + 与它配套的 `.cfg` 配置）。
    ///
    /// 投影内容是**内存里的文本**；TLC 只能检查文件，因此校验前先落盘。
    /// `-config` 只接受配置文件，所以性质 ID 不能直接交给工具：配置按模块里
    /// 真实定义的算子生成（见 [`tlc_config`]）。
    ///
    /// 文件名取模块头里的 `MODULE <name>`：TLC/SANY 要求文件 stem 与根模块名
    /// 一致，不一致的输入会在解析阶段被拒绝（QA-001）。模块头还必须等于
    /// [`crate::projector::module_name`] 由投影标识算出的名字——两者不一致说明
    /// 投影与文件名约定已经分叉，此时**失败关闭**，不把一个注定被工具拒绝的
    /// 输入当成「已就绪」。
    pub fn materialize(
        &self,
        artifact_id: &str,
        content: &str,
        properties: &[Property],
    ) -> std::io::Result<MaterializedTla> {
        let declared = crate::projector::declared_module_name(content).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "the projected module declares no `---- MODULE <name> ----` header; TLC cannot parse it",
            )
        })?;
        let expected = crate::projector::module_name(artifact_id);
        if declared != expected {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "the module declares `{declared}` but the artifact id `{artifact_id}` names it `{expected}`; TLC requires the file stem to match the top level module name"
                ),
            ));
        }

        let dir = self.resolved_workdir();
        std::fs::create_dir_all(&dir)?;
        let module = dir.join(format!("{declared}.tla"));
        std::fs::write(&module, content)?;
        let config = dir.join(format!("{declared}.cfg"));
        std::fs::write(&config, tlc_config(content, properties))?;
        Ok(MaterializedTla { module, config })
    }

    /// 运行 TLC（墙钟超时由 ABE 监督，工具侧没有超时参数）。
    ///
    /// 工具不可用时返回 `ToolUnavailable`，**不得**当作通过。
    ///
    /// `timeout_seconds` 由调用方给定：执行期必须固定资源限制（ABE-ENG-001 §11）。
    pub fn run(
        &self,
        module_path: &Path,
        config_path: &Path,
        timeout_seconds: u64,
    ) -> Result<(TlcOutcome, String)> {
        if !module_path.exists() {
            return Err(Error::Other(format!(
                "tla module {} does not exist",
                module_path.display()
            )));
        }
        if !config_path.exists() {
            return Err(Error::Other(format!(
                "tla config {} does not exist",
                config_path.display()
            )));
        }
        let argv = self.command_argv(config_path, module_path);
        let mut command = Command::new(&argv[0]);
        command
            .args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = command.spawn().map_err(|e| {
            Error::Other(format!(
                "cannot execute tlc `{}`: {e} (tool unavailable; this is NOT a pass)",
                self.binary
            ))
        })?;

        // 墙钟超时由 ABE 负责：工具自身的 `-timeout` 不被信任为唯一防线
        // （ABE-ENG-001 §11）。超时是 TIMEOUT，绝不等于通过。
        let deadline = Instant::now() + Duration::from_secs(timeout_seconds.max(1));
        let timed_out = loop {
            match child.try_wait() {
                Ok(Some(_)) => break false,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    break true;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(25)),
                Err(error) => {
                    return Err(Error::Other(format!(
                        "cannot supervise tlc `{}`: {error}",
                        self.binary
                    )))
                }
            }
        };

        if timed_out {
            // 杀死后**不**读取管道：工具可能派生仍持有管道的子进程，
            // 阻塞读会让「超时」变成实际等待。超时本身即结论。
            let _ = child.wait();
            return Ok((
                TlcOutcome::Timeout,
                format!("killed after the {timeout_seconds}s wall-clock limit"),
            ));
        }

        let output = child
            .wait_with_output()
            .map_err(|e| Error::Other(format!("cannot read tlc output: {e}")))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let combined = format!("{stdout}\n{stderr}");

        let outcome = if combined.contains("Model checking completed. No error has been found") {
            TlcOutcome::Verified
        } else if combined.contains("Error: Invariant")
            || combined.contains("Deadlock reached")
            || combined.contains("Behavior reachable")
        {
            TlcOutcome::CounterexampleFound
        } else {
            // 不再用裸 `contains("timeout")` 分类：模型里的变量名、注释、错误
            // 原文都可能出现这个词，把它读成 TIMEOUT 会把「工具报错」说成
            // 「超时」（结论失真但还是不通过，只是诊断误导）。墙钟超时是 ABE
            // 自己监督的，在杀掉子进程的分支里直接给出 `Timeout`，不依赖工具
            // 输出措辞；工具输出里出现无法识别的超时提示时按 `ToolError`
            // 处理——两者都不是通过，安全方向一致。
            TlcOutcome::ToolError
        };

        Ok((outcome, combined))
    }

    /// 工具是否可用。
    ///
    /// `Pinned` 模式下「可用」必须同时满足两件事：登记的启动器能跑起来，**且**
    /// 登记的产物 jar 真的在工作目录里。只探测 `java` 会把「有 JVM、没 jar」
    /// 说成可用，随后必然得到工具错误——那等于把不可用伪装成可验证。
    pub fn is_available(&self) -> bool {
        match self.launch {
            TlcLaunch::Pinned => {
                let jar = self.jar_path();
                let jar_ok = jar
                    .metadata()
                    .map(|meta| meta.is_file() && meta.len() > 0)
                    .unwrap_or(false);
                // `java -version` 退出码 0；`-help` 在部分启动器上不是有效参数。
                jar_ok && launcher_answers(&self.binary, "-version")
            }
            // 直接启动器（`tlc2`、包装脚本）沿用 `-help` 探测。
            TlcLaunch::Direct => launcher_answers(&self.binary, "-help"),
        }
    }
}

/// 启动器是否对探测参数给出成功退出码。
fn launcher_answers(binary: &str, probe: &str) -> bool {
    Command::new(binary)
        .arg(probe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// 模块里定义的算子名（按出现顺序，去重）。
fn operator_names(module: &str) -> Vec<&str> {
    let mut names: Vec<&str> = Vec::new();
    for line in module.lines() {
        let trimmed = line.trim();
        let Some((name, _)) = trimmed.split_once(" ==") else {
            continue;
        };
        let name = name.trim_end();
        let valid = !name.is_empty()
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            && !name.starts_with(|ch: char| ch.is_ascii_digit());
        if valid && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// 由投影模块推导 TLC 配置文件（`.cfg`）。
///
/// 硬约束（ABE-ENG-001 §8.3、§11）：
/// - `-config` 只接受**配置文件**，把性质 ID 当文件名传过去只会得到一个工具错误；
/// - 配置只引用模块里**真实定义**的算子（`Spec` / `Invariant_*`），不伪造检查点；
/// - 被投影成逐字文本行的性质（尚未投影为可检查算子，见 E3-02 的 QA-001 后续卡）
///   在配置里明确声明「未被本配置引用」，不因为它们存在就假装检查过。
pub fn tlc_config(module: &str, properties: &[Property]) -> String {
    let defined = operator_names(module);
    let mut config = String::new();
    config.push_str("\\* Generated by abe-formal-tla from the projected module; do not edit.\n");
    if !properties.is_empty() {
        let listed = properties
            .iter()
            .map(|property| {
                format!(
                    "{} [{}]",
                    property.property_id,
                    property.property_type.as_deref().unwrap_or("unspecified")
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        config.push_str(&format!("\\* Selected properties: {listed}\n"));
        config.push_str(
            "\\* Properties are projected as literal text lines, not as operators: this configuration does not reference them.\n",
        );
    }

    if defined.contains(&"Spec") {
        config.push_str("SPECIFICATION Spec\n");
    } else {
        if defined.contains(&"Init") {
            config.push_str("INIT Init\n");
        }
        if defined.contains(&"Next") {
            config.push_str("NEXT Next\n");
        }
    }

    for name in defined
        .iter()
        .filter(|name| name.starts_with(INVARIANT_PREFIX))
    {
        config.push_str(&format!("INVARIANT {name}\n"));
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    fn property(id: &str, kind: &str) -> Property {
        Property {
            property_id: id.to_string(),
            name: id.to_string(),
            expression: "TRUE".to_string(),
            property_type: Some(kind.to_string()),
        }
    }

    const MODULE: &str = "\
---- MODULE tla_pkg_tool_agent ----
States == {\"S1\"}
Invariant_TR_1_1 == TRUE \\* IR invariant
Invariant_TR_2_1 == TRUE \\* IR invariant
VARIABLE state
vars == <<state>>
Init == state \\in States
Next == /\\ state' \\in States
Spec == Init /\\ [][Next]_vars
====
";

    #[test]
    fn config_references_the_module_not_the_property_id() {
        let config = tlc_config(MODULE, &[property("P-default", "invariant")]);
        assert!(config.contains("SPECIFICATION Spec"), "got:\n{config}");
        assert!(
            config.contains("INVARIANT Invariant_TR_1_1"),
            "every projected invariant must be checked, got:\n{config}"
        );
        assert!(config.contains("INVARIANT Invariant_TR_2_1"));
        assert!(
            !config.contains("INVARIANT P-default"),
            "the property id must not be used as a cfg file or invariant name, got:\n{config}"
        );
        // 性质体仍是逐字文本：配置必须明确声明它没有被引用，而不是假装检查过。
        assert!(config.contains("does not reference them"), "got:\n{config}");
    }

    #[test]
    fn config_falls_back_to_init_and_next_without_a_spec_operator() {
        let module = "---- MODULE M ----\nInit == TRUE\nNext == TRUE\n====\n";
        let config = tlc_config(module, &[]);
        assert!(config.contains("INIT Init"), "got:\n{config}");
        assert!(config.contains("NEXT Next"), "got:\n{config}");
        assert!(!config.contains("SPECIFICATION"), "got:\n{config}");
        assert!(!config.contains("INVARIANT"), "got:\n{config}");
    }

    #[test]
    fn config_is_deterministic_for_the_same_module() {
        let first = tlc_config(MODULE, &[property("P-default", "invariant")]);
        let second = tlc_config(MODULE, &[property("P-default", "invariant")]);
        assert_eq!(first, second);
    }

    #[test]
    fn operator_scan_ignores_non_definition_lines() {
        let names = operator_names("a == 1\n  b == 2\nnot a definition\n");
        assert_eq!(names, vec!["a", "b"]);
    }

    /// 配置里的每个检查点都必须是模块**真实定义**的算子（QA-R2-003）。
    /// 幻名（例如把性质 ID 当算子名）会让 TLC 在解析阶段失败，或者更糟：
    /// 让「配置里有条目」被误读成「性质被检查过」。
    #[test]
    fn config_references_only_operators_the_module_defines() {
        let module = "\
---- MODULE tla_pkg_tool_agent ----
States == {\"S1\"}
VARIABLE state
vars == <<state>>
Init == state \\in States
Next == \\E a \\in Actions: state' \\in States
Spec == Init /\\ [][Next]_vars
====
";
        let config = tlc_config(module, &[property("P-default", "invariant")]);
        let defined = operator_names(module);
        let mut checked = 0;
        for line in config.lines().filter(|line| !line.starts_with('\\')) {
            let trimmed = line.trim();
            for keyword in ["SPECIFICATION", "INVARIANT", "INIT", "NEXT"] {
                let Some(name) = trimmed.strip_prefix(keyword).map(str::trim) else {
                    continue;
                };
                assert!(
                    defined.contains(&name),
                    "`{keyword} {name}` is not an operator the module defines ({defined:?}); \
                     the configuration must not invent checkpoints, cfg:\n{config}"
                );
                checked += 1;
            }
        }
        assert!(
            checked > 0,
            "the configuration must reference at least one operator"
        );
        assert!(
            !defined.contains(&"Invariant_TR_1_1"),
            "sanity: this module defines no invariant operator"
        );
        assert!(
            !config.lines().any(|line| line.starts_with("INVARIANT")),
            "a module without invariant operators must not get an INVARIANT entry, cfg:\n{config}"
        );
    }

    /// 模块**确实**定义了不变量算子时，配置必须把它列进 `INVARIANT`；
    /// 同一份 `tlc_config` 在两种模块上给出与真实定义一致的结论。
    #[test]
    fn config_checks_every_invariant_operator_the_module_defines() {
        let module = "\
---- MODULE m ----
Invariant_TR_1_1 == TRUE
Init == TRUE
Next == TRUE
====
";
        let config = tlc_config(module, &[]);
        assert!(
            config.contains("INVARIANT Invariant_TR_1_1"),
            "got:\n{config}"
        );
        assert!(config.contains("INIT Init"), "got:\n{config}");
        assert!(config.contains("NEXT Next"), "got:\n{config}");
    }

    #[test]
    fn pinned_argv_uses_the_registered_jar_and_config_path() {
        let workdir = PathBuf::from("/tmp/abe-argv-unit");
        let runner = TlcRunner::default().with_workdir(&workdir);
        let config = workdir.join("tla_pkg.cfg");
        let module = workdir.join("tla_pkg.tla");
        let argv = runner.command_argv(&config, &module);
        assert_eq!(
            argv,
            vec![
                "java".to_string(),
                "-cp".to_string(),
                workdir.join("tla2tools.jar").to_string_lossy().to_string(),
                "tlc2.TLC".to_string(),
                "-config".to_string(),
                config.to_string_lossy().to_string(),
                "-workers".to_string(),
                "1".to_string(),
                module.to_string_lossy().to_string(),
            ]
        );
        // `-deadlock` 在 TLC 里是「不检查死锁」，`-timeout` 不是 TLC 1.7.4 的
        // CLI 选项：两者都不得出现在真实调用里（QA-002 / QA-003）。
        assert!(!argv.contains(&"-deadlock".to_string()));
        assert!(!argv.contains(&"-timeout".to_string()));
    }

    #[test]
    fn explicit_jar_overrides_the_workdir_artifact() {
        let runner = TlcRunner::default()
            .with_workdir("/tmp/abe-argv-unit")
            .with_jar("/opt/tla/tla2tools.jar");
        assert_eq!(runner.jar_path(), PathBuf::from("/opt/tla/tla2tools.jar"));
        let argv = runner.command_argv(Path::new("/tmp/x.cfg"), Path::new("/tmp/x.tla"));
        assert_eq!(argv[2], "/opt/tla/tla2tools.jar");
    }

    #[test]
    fn direct_launcher_argv_has_no_classpath_prefix() {
        let runner = TlcRunner::new("/usr/local/bin/tlc2");
        let argv = runner.command_argv(Path::new("/tmp/x.cfg"), Path::new("/tmp/x.tla"));
        assert_eq!(argv[0], "/usr/local/bin/tlc2");
        assert!(!argv.contains(&"-cp".to_string()));
        assert_eq!(argv[1], "-config");
    }

    #[test]
    fn materialize_names_the_file_after_the_declared_module() {
        let dir = std::env::temp_dir().join(format!("abe-tla-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let runner = TlcRunner::default().with_workdir(&dir);
        let artifact_id = "tla:pkg:tool-agent";

        let materialized = runner
            .materialize(artifact_id, MODULE, &[property("P-default", "invariant")])
            .expect("materialize names the file after the module header");
        assert_eq!(
            materialized.module.file_stem().and_then(|s| s.to_str()),
            Some("tla_pkg_tool_agent"),
            "the file stem must be the sanitized projection id, got {:?}",
            materialized.module
        );
        assert_eq!(
            crate::projector::declared_module_name(MODULE),
            Some("tla_pkg_tool_agent")
        );
        assert_eq!(
            crate::projector::module_name(artifact_id),
            "tla_pkg_tool_agent"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn materialize_rejects_a_module_name_that_disagrees_with_the_artifact_id() {
        let dir = std::env::temp_dir().join(format!("abe-tla-mismatch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let runner = TlcRunner::default().with_workdir(&dir);
        // 模块头写回 `ABehavior`（QA-001 修复前的形态）：TLC 会因文件名与模块名
        // 不一致拒绝解析，因此这里必须失败关闭，而不是把文件落盘。
        let stale = MODULE.replace("tla_pkg_tool_agent", "ABehavior");
        let error = runner
            .materialize("tla:pkg:tool-agent", &stale, &[])
            .expect_err("a module name that does not match the artifact id must be rejected");
        assert!(
            error
                .to_string()
                .contains("TLC requires the file stem to match"),
            "got: {error}"
        );
        assert!(!dir.join("ABehavior.tla").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pinned_availability_requires_both_launcher_and_jar() {
        let dir = std::env::temp_dir().join(format!("abe-tla-avail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");

        let mut runner = TlcRunner::default().with_workdir(&dir);
        // `/bin/true` 一定存在且对 `-version` 退出 0，用来把「启动器可用」与
        // 「产物是否存在」两个条件分开验证。
        runner.binary = "/bin/true".to_string();
        assert!(
            !runner.is_available(),
            "a missing jar must not count as an available tool"
        );

        std::fs::write(runner.jar_path(), b"jar placeholder").expect("write jar placeholder");
        assert!(
            runner.is_available(),
            "launcher + jar must both be required, not just the launcher"
        );

        runner.binary = "abe-nonexistent-java-for-tests".to_string();
        assert!(
            !runner.is_available(),
            "a missing launcher must not count as an available tool"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
