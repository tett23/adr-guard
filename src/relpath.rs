//! 現在のディレクトリからの相対パス（ADR 0035）。

use std::path::{Component, Path, PathBuf};

/// `from` から `to` への相対パス。どちらもシンボリックリンクを解いた絶対パスとする。
/// `to` が `from` の下になければ `..` を使い、`./` は付けない。同じパスなら `.`。
pub fn relative_path(from: &Path, to: &Path) -> String {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let relative: PathBuf = std::iter::repeat_n(Component::ParentDir, from.len() - common)
        .chain(to[common..].iter().copied())
        .collect();
    if relative.as_os_str().is_empty() {
        ".".to_owned()
    } else {
        relative.to_string_lossy().into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(from: &str, to: &str) -> String {
        relative_path(Path::new(from), Path::new(to))
    }

    #[test]
    fn below() {
        assert_eq!(rel("/a/b", "/a/b/docs/adr/0001-a.md"), "docs/adr/0001-a.md");
    }

    #[test]
    fn sibling_and_parent() {
        assert_eq!(rel("/a/b/src", "/a/b/docs/x.md"), "../docs/x.md");
        assert_eq!(rel("/a/b/c/d", "/a/x.md"), "../../../x.md");
    }

    #[test]
    fn unrelated_branches() {
        assert_eq!(rel("/a/b", "/c/d/e.md"), "../../c/d/e.md");
        assert_eq!(rel("/", "/c/e.md"), "c/e.md");
    }

    #[test]
    fn same_path() {
        assert_eq!(rel("/a/b", "/a/b"), ".");
    }

    #[test]
    fn component_prefix_is_not_a_common_directory() {
        assert_eq!(rel("/a/bc", "/a/b/x.md"), "../b/x.md");
    }
}
