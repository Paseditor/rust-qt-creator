use std::path::{Path, PathBuf};

use crate::model::FileKind;
use crate::project::FileNode;

/// Popup mode: project files or clangd workspace symbols.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum QuickMode {
    #[default]
    Files,
    Symbols,
}

/// One row of the quick open popup.
#[derive(Clone)]
pub struct QuickItem {
    pub label: String,
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub detail: String,
}

/// State of the Ctrl+P / Ctrl+Shift+O popup.
#[derive(Default)]
pub struct QuickOpenState {
    pub mode: QuickMode,
    pub query: String,
    pub index: usize,
    pub items: Vec<QuickItem>,
}

/// Case-insensitive subsequence score; `None` when the needle doesn't match.
/// Higher is better: consecutive runs and word starts win, shorter paths win ties.
pub fn fuzzy_score(needle: &str, haystack: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
    }
    let needle: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    let haystack: Vec<char> = haystack.chars().flat_map(char::to_lowercase).collect();
    let mut score = 0i32;
    let mut prev: Option<usize> = None;
    let mut cursor = 0usize;
    for ch in needle {
        let pos = cursor + haystack[cursor..].iter().position(|h| *h == ch)?;
        score += match prev {
            Some(prev) if prev + 1 == pos => 8,
            _ => 2,
        };
        if pos == 0 || !haystack[pos - 1].is_alphanumeric() {
            score += 4;
        }
        prev = Some(pos);
        cursor = pos + 1;
    }
    Some(score - haystack.len() as i32 / 8)
}

/// Every file (not folder) in the project tree, in tree order.
pub fn collect_files(nodes: &[FileNode]) -> Vec<PathBuf> {
    fn walk(nodes: &[FileNode], out: &mut Vec<PathBuf>) {
        for node in nodes {
            if node.kind == FileKind::Folder {
                walk(&node.children, out);
            } else {
                out.push(node.path.clone());
            }
        }
    }
    let mut out = Vec::new();
    walk(nodes, &mut out);
    out
}

/// Fuzzy-filter files against the query, best first (score desc, then path),
/// top 20. An empty query keeps the path order. Label is the file name,
/// detail is its folder relative to the project root.
pub fn filter_files(paths: &[PathBuf], root: &Path, query: &str) -> Vec<QuickItem> {
    let mut scored: Vec<(i32, &PathBuf, String)> = paths
        .iter()
        .map(|path| {
            let text = path
                .strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            (path, text)
        })
        .filter_map(|(path, text)| fuzzy_score(query, &text).map(|score| (score, path, text)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
    scored
        .into_iter()
        .take(20)
        .map(|(_, path, text)| {
            let (dir, name) = match text.rsplit_once('/') {
                Some((dir, name)) => (format!("{dir}/"), name.to_owned()),
                None => (String::new(), text.clone()),
            };
            QuickItem {
                label: name,
                path: path.clone(),
                line: 1,
                column: 1,
                detail: dir,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matches_subsequence() {
        assert!(fuzzy_score("mcp", "src/main.cpp").is_some());
        assert!(fuzzy_score("zzz", "src/main.cpp").is_none());
        assert!(fuzzy_score("", "anything").is_some());
    }

    #[test]
    fn fuzzy_prefers_consecutive_and_word_starts() {
        let tight = fuzzy_score("main", "main.cpp").unwrap();
        let loose = fuzzy_score("main", "domain_maint.c").unwrap();
        assert!(tight > loose);
        // Case-insensitive.
        assert!(fuzzy_score("MCP", "src/main.cpp").is_some());
    }

    #[test]
    fn filters_files_score_then_path() {
        let root = Path::new("D:/p");
        let paths = vec![
            PathBuf::from("D:/p/src/main.cpp"),
            PathBuf::from("D:/p/src/MainWindow.cpp"),
            PathBuf::from("D:/p/docs/notes.txt"),
            PathBuf::from("D:/p/main.cpp"),
        ];
        let items = filter_files(&paths, root, "main.cpp");
        // The two main.cpp files outrank MainWindow.cpp; the shorter path
        // wins the tie.
        assert_eq!(items[0].label, "main.cpp");
        assert_eq!(items[0].path, PathBuf::from("D:/p/main.cpp"));
        assert_eq!(items[0].detail, "");
        let src = items
            .iter()
            .find(|item| item.path == PathBuf::from("D:/p/src/main.cpp"))
            .unwrap();
        assert_eq!(src.detail, "src/");
        assert!(items
            .iter()
            .all(|item| item.path != PathBuf::from("D:/p/docs/notes.txt")));
    }

    #[test]
    fn filter_files_empty_query_keeps_order_and_caps() {
        let root = Path::new("D:/p");
        let paths: Vec<PathBuf> = (0..30)
            .map(|i| PathBuf::from(format!("D:/p/f{i:02}.txt")))
            .collect();
        let items = filter_files(&paths, root, "");
        assert_eq!(items.len(), 20);
        assert_eq!(items[0].label, "f00.txt");
    }

    #[test]
    fn collect_files_skips_folders() {
        let tree = vec![FileNode {
            name: "src".to_owned(),
            path: PathBuf::from("src"),
            kind: FileKind::Folder,
            expanded: false,
            children: vec![FileNode {
                name: "main.cpp".to_owned(),
                path: PathBuf::from("src/main.cpp"),
                kind: FileKind::Cpp,
                expanded: false,
                children: Vec::new(),
            }],
        }];
        assert_eq!(collect_files(&tree), vec![PathBuf::from("src/main.cpp")]);
    }
}
