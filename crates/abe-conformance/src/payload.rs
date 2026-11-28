//! 证据载荷仓库的两种现成实现。
//!
//! `integrity_digest` 只能通过重算载荷字节的摘要来校验，因此外部入口
//! （CLI / REST）必须把「载荷从哪里来」显式表达出来。这里提供两个最小的
//! 适配器，避免每个入口各自重复实现：
//!
//! - [`DirectoryPayloadRepository`]：以本地目录为根，按 `payload_ref` 解析文件（CLI）；
//! - [`InlinePayloadRepository`]：载荷随请求一起传入，不触碰服务器文件系统（REST）。
//!
//! 两者都**不得**把「载荷不可得」当成相符：解析失败、越界路径一律返回 `None`，
//! 由 [`crate::ConformanceEngine::check_with_payloads`] 记为 `ABE-CONF-016` error。

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::report::PayloadRepository;

/// 以目录为根的载荷仓库。
///
/// `payload_ref` 按相对路径解析到根目录之内。安全约束：只接受纯相对路径，
/// 绝对路径与任何 `..` 段都按「载荷不可得」处理；解析结果再经 `canonicalize`
/// 校验其真实路径仍在根目录内，因此根目录内的软链接也无法指向根外字节 ——
/// 根目录之外的字节不属于本次校验范围，读到它们只会把校验结论变成假的。
#[derive(Clone, Debug)]
pub struct DirectoryPayloadRepository {
    root: PathBuf,
}

impl DirectoryPayloadRepository {
    /// 以 `root` 为载荷根目录构造仓库。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// 载荷根目录。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 把 `payload_ref` 解析为根目录内的路径；越界引用返回 `None`。
    ///
    /// 词法检查只挡得住 `..` 与绝对路径；软链接要等 `canonicalize` 之后才知道
    /// 真实落点，所以这里对根与被解析目标各做一次 `canonicalize`，再要求
    /// 真实路径以根为前缀。任一环节失败（含目标不存在、读取失败）都按
    /// 「载荷不可得」处理，由引擎记为 `ABE-CONF-016` error。
    fn resolve(&self, payload_ref: &str) -> Option<PathBuf> {
        let relative = Path::new(payload_ref);
        if relative.as_os_str().is_empty() {
            return None;
        }
        let confined = relative
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir));
        if !confined {
            return None;
        }
        let root = self.root.canonicalize().ok()?;
        let resolved = root.join(relative).canonicalize().ok()?;
        if !resolved.starts_with(&root) {
            return None;
        }
        Some(resolved)
    }
}

impl PayloadRepository for DirectoryPayloadRepository {
    fn payload(&self, payload_ref: &str) -> Option<Vec<u8>> {
        let path = self.resolve(payload_ref)?;
        std::fs::read(path).ok()
    }
}

/// 载荷随请求内联传入的仓库。
///
/// 键是 `payload_ref`（与证据信封声明的引用逐字比较），值是载荷字节。
/// 该实现不读取文件系统，因此适合服务器端：外部调用方无法用它指向任意路径。
#[derive(Clone, Debug, Default)]
pub struct InlinePayloadRepository {
    entries: BTreeMap<String, Vec<u8>>,
}

impl InlinePayloadRepository {
    /// 空仓库。
    pub fn new() -> Self {
        Self::default()
    }

    /// 插入一条载荷；同一 `payload_ref` 重复插入时返回旧值。
    pub fn insert(
        &mut self,
        payload_ref: impl Into<String>,
        payload: impl Into<Vec<u8>>,
    ) -> Option<Vec<u8>> {
        self.entries.insert(payload_ref.into(), payload.into())
    }

    /// 已装载的载荷条数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否没有任何载荷。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl PayloadRepository for InlinePayloadRepository {
    fn payload(&self, payload_ref: &str) -> Option<Vec<u8>> {
        self.entries.get(payload_ref).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_repository_reads_files_inside_the_root() {
        // 用本 crate 的 Cargo.toml 作为确定存在的载荷，避免依赖临时目录。
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repository = DirectoryPayloadRepository::new(&root);
        let payload = repository
            .payload("Cargo.toml")
            .expect("Cargo.toml is readable from the package root");
        assert!(!payload.is_empty(), "载荷字节不得为空");
    }

    /// 每个用例私有的临时目录（不与其他测试或并发进程共用）。
    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "abe-payload-repository-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("temp payload root is creatable");
        root
    }

    #[test]
    fn directory_repository_refuses_to_escape_the_root() {
        let root = temp_root("escape");
        std::fs::write(root.join("inside.json"), b"inside").expect("control payload is writable");
        let repository = DirectoryPayloadRepository::new(&root);
        assert_eq!(
            repository.payload("inside.json"),
            Some(b"inside".to_vec()),
            "根目录内的相对引用必须可读（证明根目录存在）"
        );
        for escaping in [
            "../secret.json",
            "payload/../../secret.json",
            "/etc/passwd",
            "",
        ] {
            assert!(
                repository.payload(escaping).is_none(),
                "越界引用 `{escaping}` 必须按载荷不可得处理"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn directory_repository_refuses_symlinks_that_escape_the_root() {
        let base = temp_root("symlink");
        let root = base.join("root");
        std::fs::create_dir_all(root.join("payload")).expect("nested payload dir is creatable");
        let outside = base.join("outside.json");
        std::fs::write(&outside, b"outside bytes").expect("outside payload is writable");
        std::os::unix::fs::symlink(&outside, root.join("payload/tool-result.json"))
            .expect("symlink is creatable");

        let repository = DirectoryPayloadRepository::new(&root);
        assert!(
            repository.payload("payload/tool-result.json").is_none(),
            "软链接指向根外文件时必须按载荷不可得处理，不得读到根外字节"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn directory_repository_reports_absent_payloads_as_none() {
        let repository = DirectoryPayloadRepository::new("/tmp/abe-payload-root-does-not-exist");
        assert!(repository.payload("payload/tool-result.json").is_none());
    }

    #[test]
    fn inline_repository_matches_refs_verbatim() {
        let mut repository = InlinePayloadRepository::new();
        assert!(repository.is_empty());
        repository.insert(
            "payload/capability.json",
            b"{\"capability\":\"tool.read\"}".to_vec(),
        );
        assert_eq!(repository.len(), 1);
        assert_eq!(
            repository.payload("payload/capability.json"),
            Some(b"{\"capability\":\"tool.read\"}".to_vec())
        );
        assert!(
            repository.payload("./payload/capability.json").is_none(),
            "引用必须逐字匹配，不做路径归一化"
        );
    }
}
