use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::model::FileKind;

#[derive(Clone, Debug)]
pub struct FileNode {
    pub name: String,
    pub path: PathBuf,
    pub kind: FileKind,
    pub expanded: bool,
    pub children: Vec<FileNode>,
}

#[derive(Clone, Debug)]
pub struct Project {
    pub root: PathBuf,
    pub name: String,
    pub pro: Option<PathBuf>,
    pub cmake: Option<PathBuf>,
    pub build_dir: PathBuf,
    pub run_target: Option<PathBuf>,
    pub tree: Vec<FileNode>,
}

impl Project {
    pub fn open(root: PathBuf) -> io::Result<Self> {
        let root = fs::canonicalize(&root).unwrap_or(root);
        // canonicalize on Windows adds the \\?\ prefix; the tree and editors
        // are easier to work with without it.
        let root_text = root.to_string_lossy().to_string();
        let root = PathBuf::from(root_text.strip_prefix(r"\\?\").unwrap_or(&root_text));
        if !root.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Папка не найдена: {}", root.display()),
            ));
        }
        let name = root
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "project".to_owned());
        let pro = find_pro(&root);
        let cmake = find_cmake(&root);
        let mut count = 0;
        let tree = scan_dir(&root, 0, &mut count).unwrap_or_default();
        let build_dir = detect_build_dir(&root);
        let target = pro
            .as_ref()
            .and_then(|p| target_from_pro(p))
            .or_else(|| cmake.as_ref().and_then(|c| target_from_cmake(c)))
            .unwrap_or_else(|| name.clone());
        let run_target = detect_run_target(&build_dir, &target);
        Ok(Self {
            root,
            name,
            pro,
            cmake,
            build_dir,
            run_target,
            tree,
        })
    }

    pub fn target_name(&self) -> String {
        self.pro
            .as_ref()
            .and_then(|p| target_from_pro(p))
            .or_else(|| self.cmake.as_ref().and_then(|c| target_from_cmake(c)))
            .unwrap_or_else(|| self.name.clone())
    }

    pub fn rows(&self) -> Vec<(usize, &FileNode)> {
        fn walk<'a>(out: &mut Vec<(usize, &'a FileNode)>, nodes: &'a [FileNode], indent: usize) {
            for node in nodes {
                out.push((indent, node));
                if node.kind == FileKind::Folder && node.expanded {
                    walk(out, &node.children, indent + 1);
                }
            }
        }
        let mut out = Vec::new();
        walk(&mut out, &self.tree, 0);
        out
    }

    pub fn toggle(&mut self, path: &Path) {
        fn walk(nodes: &mut [FileNode], path: &Path) {
            for node in nodes {
                if node.path == path {
                    node.expanded = !node.expanded;
                    return;
                }
                if !node.children.is_empty() {
                    walk(&mut node.children, path);
                }
            }
        }
        walk(&mut self.tree, path);
    }

    /// Expand every folder on the way to `path` so the active file is visible.
    pub fn expand_to(&mut self, path: &Path) -> bool {
        fn walk(nodes: &mut [FileNode], path: &Path) -> bool {
            for node in nodes {
                if node.path == path {
                    return true;
                }
                if !node.children.is_empty() && walk(&mut node.children, path) {
                    if node.kind == FileKind::Folder {
                        node.expanded = true;
                    }
                    return true;
                }
            }
            false
        }
        walk(&mut self.tree, path)
    }

    pub fn relative(&self, path: &Path) -> String {
        let text = path
            .strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        text.strip_prefix("//?/").unwrap_or(&text).to_string()
    }
}

fn find_pro(root: &Path) -> Option<PathBuf> {
    fn read(root: &Path) -> Option<PathBuf> {
        let mut found = Vec::new();
        for entry in fs::read_dir(root).ok()?.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e.eq_ignore_ascii_case("pro")).unwrap_or(false) {
                found.push(path);
            }
        }
        found.sort();
        found.into_iter().next()
    }
    if let Some(p) = read(root) {
        return Some(p);
    }
    for entry in fs::read_dir(root).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(p) = read(&path) {
                return Some(p);
            }
        }
    }
    None
}

fn target_from_pro(pro: &Path) -> Option<String> {
    let text = fs::read_to_string(pro).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("TARGET") {
            let rest = rest.trim_start_matches(['=', ' ', '\t']);
            if !rest.is_empty() && !rest.contains("$$") {
                return Some(rest.to_owned());
            }
        }
    }
    pro.file_stem()
        .map(|s| s.to_string_lossy().to_string())
}

pub fn find_cmake(root: &Path) -> Option<PathBuf> {
    let path = root.join("CMakeLists.txt");
    path.is_file().then_some(path)
}

pub fn target_from_cmake(cmake: &Path) -> Option<String> {
    let text = fs::read_to_string(cmake).ok()?;
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        let Some(idx) = lower.find("project(") else {
            continue;
        };
        // to_ascii_lowercase keeps byte length, so idx slices `line` safely.
        if idx > 0 {
            let before = lower.as_bytes()[idx - 1];
            if before.is_ascii_alphanumeric() || before == b'_' {
                continue; // e.g. `myproject(` — not a project declaration
            }
        }
        let rest = &line[idx + "project(".len()..];
        let token = rest
            .split(|c: char| c.is_whitespace() || c == ')')
            .next()
            .unwrap_or("")
            .trim_matches('"');
        if !token.is_empty() {
            return Some(token.to_owned());
        }
    }
    None
}

fn detect_build_dir(root: &Path) -> PathBuf {
    let build = root.join("build");
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    if let Ok(entries) = fs::read_dir(&build) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if !path.join("Makefile").is_file() && !path.join("CMakeCache.txt").is_file() {
                continue;
            }
            let modified = fs::metadata(&path)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
                best = Some((modified, path));
            }
        }
    }
    best.map(|(_, path)| path).unwrap_or(build)
}

pub fn detect_run_target(build_dir: &Path, target: &str) -> Option<PathBuf> {
    for sub in ["debug", "release"] {
        let candidate = build_dir.join(sub).join(format!("{target}.exe"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    for sub in ["debug", "release"] {
        let dir = build_dir.join(sub);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut exes: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .map(|e| e.eq_ignore_ascii_case("exe"))
                    .unwrap_or(false)
            })
            .collect();
        exes.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
        if let Some(path) = exes.pop() {
            return Some(path);
        }
    }
    // CMake layouts put exes anywhere under the build dir (Debug/, kit/, root).
    let mut exes: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    collect_exes(build_dir, 0, &mut exes);
    exes.sort_by_key(|(t, _)| *t);
    if let Some((_, path)) = exes
        .iter()
        .rev()
        .find(|(_, p)| p.file_stem().map(|s| s.eq_ignore_ascii_case(target)).unwrap_or(false))
    {
        return Some(path.clone());
    }
    exes.last().map(|(_, p)| p.clone())
}

fn collect_exes(dir: &Path, depth: usize, out: &mut Vec<(std::time::SystemTime, PathBuf)>) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            if name == "CMakeFiles" || name == ".git" {
                continue;
            }
            collect_exes(&path, depth + 1, out);
        } else if path
            .extension()
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false)
        {
            let modified = fs::metadata(&path)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            out.push((modified, path));
        }
    }
}

const SKIP: &[&str] = &[
    "build",
    ".git",
    ".qtcreator",
    ".vs",
    ".idea",
    "target",
    "dist",
    "node_modules",
    "__pycache__",
    ".cache",
];
const MAX_DEPTH: usize = 12;
const MAX_ENTRIES: usize = 6000;

fn scan_dir(root: &Path, depth: usize, count: &mut usize) -> io::Result<Vec<FileNode>> {
    let mut nodes = Vec::new();
    for entry in fs::read_dir(root)? {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if SKIP.contains(&name.as_str()) {
            continue;
        }
        if name.starts_with('.') && !matches!(name.as_str(), ".clang-format" | ".gitignore") {
            continue;
        }
        if path.is_dir() {
            if depth >= MAX_DEPTH || *count >= MAX_ENTRIES {
                continue;
            }
            *count += 1;
            let children = scan_dir(&path, depth + 1, count).unwrap_or_default();
            let expanded = depth == 0
                && matches!(
                    name.as_str(),
                    "src" | "Forms" | "qml" | "widgets" | "include"
                );
            nodes.push(FileNode {
                name,
                path,
                kind: FileKind::Folder,
                expanded,
                children,
            });
        } else if is_text_file(&name) {
            *count += 1;
            if *count > MAX_ENTRIES {
                break;
            }
            nodes.push(FileNode {
                name,
                path: path.clone(),
                kind: FileKind::from_path(&path),
                expanded: false,
                children: Vec::new(),
            });
        }
    }
    nodes.sort_by(|a, b| {
        let af = a.kind != FileKind::Folder;
        let bf = b.kind != FileKind::Folder;
        af.cmp(&bf)
            .then_with(|| folder_rank(&a.name).cmp(&folder_rank(&b.name)))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(nodes)
}

fn folder_rank(name: &str) -> u8 {
    match name {
        "src" => 0,
        "Forms" => 1,
        "qml" => 2,
        "widgets" => 3,
        "include" => 4,
        _ => 5,
    }
}

fn is_text_file(name: &str) -> bool {
    const EXACT: &[&str] = &[
        "CMakeLists.txt",
        ".clang-format",
        ".gitignore",
        "LICENSE",
        "Makefile",
    ];
    if EXACT.contains(&name) {
        return true;
    }
    let ext = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "cpp"
            | "cc"
            | "cxx"
            | "c"
            | "h"
            | "hpp"
            | "hh"
            | "hxx"
            | "qml"
            | "js"
            | "ui"
            | "pro"
            | "pri"
            | "qrc"
            | "cmake"
            | "json"
            | "md"
            | "txt"
            | "xml"
            | "yml"
            | "yaml"
            | "toml"
            | "ini"
            | "ts"
            | "qss"
            | "css"
            | "html"
            | "py"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("frame-proj-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("build/kit/debug")).unwrap();
        fs::write(root.join("CiR.pro"), "TEMPLATE = app\nQT += quick\n").unwrap();
        fs::write(root.join("src/main.cpp"), "int main() { return 0; }\n").unwrap();
        fs::write(root.join("build/kit/Makefile"), "# make\n").unwrap();
        fs::write(root.join("build/kit/debug/CiR.exe"), "stub").unwrap();
        root
    }

    #[test]
    fn scans_project_and_detects_build() {
        let root = fixture();
        let p = Project::open(root.clone()).unwrap();
        assert!(p.pro.is_some());
        assert!(p.build_dir.ends_with("kit"));
        assert!(p.run_target.as_ref().unwrap().ends_with("CiR.exe"));
        assert_eq!(p.relative(&p.root.join("src/main.cpp")), "src/main.cpp");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn folders_toggle() {
        let root = fixture();
        let mut p = Project::open(root.clone()).unwrap();
        let before = p.rows().len();
        let src = p.root.join("src");
        p.toggle(&src);
        let after = p.rows().len();
        assert!(after < before);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn target_defaults_to_pro_stem() {
        let root = fixture();
        let p = Project::open(root.clone()).unwrap();
        assert_eq!(p.target_name(), "CiR");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn parses_cmake_project_name() {
        let dir = std::env::temp_dir().join(format!("frame-cmake-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("CMakeLists.txt");
        std::fs::write(&file, "cmake_minimum_required(VERSION 3.16)\nproject(MyApp LANGUAGES CXX)\n").unwrap();
        assert_eq!(target_from_cmake(&file).as_deref(), Some("MyApp"));
        assert_eq!(find_cmake(&dir), Some(file));
        // comments skipped, `myproject(` boundary-rejected, case-insensitive match
        let tricky = dir.join("Tricky.txt");
        std::fs::write(&tricky, "# project(Fake)\nmyproject(Nope)\nPROJECT(Real)\n").unwrap();
        assert_eq!(target_from_cmake(&tricky).as_deref(), Some("Real"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn pro_wins_over_cmake() {
        let dir = std::env::temp_dir().join(format!("frame-pro-vs-cmake-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("CMakeLists.txt"), "project(CmakeApp)\n").unwrap();
        fs::write(dir.join("App.pro"), "TARGET = ProApp\n").unwrap();
        let p = Project::open(dir.clone()).unwrap();
        assert!(p.pro.is_some());
        assert!(p.cmake.is_some());
        assert_eq!(p.target_name(), "ProApp");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn stem_match_prefers_newest_exe() {
        let dir = std::env::temp_dir().join(format!("frame-cmake-newest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("a")).unwrap();
        fs::write(dir.join("a/App.exe"), "stub").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(150));
        fs::create_dir_all(dir.join("b")).unwrap();
        fs::write(dir.join("b/App.exe"), "stub").unwrap();
        let found = detect_run_target(&dir, "App").unwrap();
        assert!(found.starts_with(dir.join("b")), "got {}", found.display());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn detects_cmake_run_target() {
        let dir = std::env::temp_dir().join(format!("frame-cmake-run-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let build = dir.join("build");
        fs::create_dir_all(build.join("CMakeFiles")).unwrap();
        fs::create_dir_all(build.join("Debug")).unwrap();
        fs::write(build.join("CMakeFiles/x.exe"), "stub").unwrap();
        fs::write(build.join("Debug/App.exe"), "stub").unwrap();
        let found = detect_run_target(&build, "App").unwrap();
        assert!(found.ends_with("App.exe"), "got {}", found.display());
        // Recursive fallback: no debug/release dirs, prefers <target>.exe, skips CMakeFiles.
        let plain = dir.join("plain");
        fs::create_dir_all(plain.join("CMakeFiles")).unwrap();
        fs::write(plain.join("App.exe"), "stub").unwrap();
        fs::write(plain.join("CMakeFiles/tool.exe"), "stub").unwrap();
        assert_eq!(detect_run_target(&plain, "App"), Some(plain.join("App.exe")));
        let _ = fs::remove_dir_all(dir);
    }
}
