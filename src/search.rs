use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

const MAX_HITS: usize = 500;
const MAX_FILE: u64 = 1024 * 1024;
const MAX_DEPTH: usize = 12;
const MAX_PREVIEW: usize = 160;

const SKIPPED_DIRS: &[&str] = &["build", ".git", "target", ".qtcreator", "node_modules"];
const TEXT_EXTS: &[&str] = &[
    "cpp", "h", "hpp", "c", "cc", "cxx", "qml", "js", "ts", "ui", "pro", "pri", "cmake", "txt",
    "md", "json",
];

#[derive(Clone)]
pub struct SearchHit {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub preview: String,
}

/// Literal, case-sensitive search; at most `limit` hits. Empty query: none.
pub fn search_text(path: &Path, text: &str, query: &str, limit: usize) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    if query.is_empty() {
        return hits;
    }
    for (line_no, line) in text.lines().enumerate() {
        let mut byte = 0;
        while let Some(offset) = line[byte..].find(query) {
            if hits.len() >= limit {
                return hits;
            }
            let at = byte + offset;
            hits.push(SearchHit {
                path: path.to_path_buf(),
                line: line_no + 1,
                column: line[..at].chars().count() + 1,
                preview: line.trim().chars().take(MAX_PREVIEW).collect(),
            });
            byte = at + query.len();
        }
    }
    hits
}

/// Project-wide search on a worker thread; poll `results`/`is_running` from the UI.
pub struct SearchJob {
    results: Arc<Mutex<Vec<SearchHit>>>,
    running: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl SearchJob {
    pub fn start(root: PathBuf, query: String) -> Self {
        let results = Arc::new(Mutex::new(Vec::new()));
        let running = Arc::new(AtomicBool::new(true));
        let worker_results = results.clone();
        let worker_running = running.clone();
        let handle = std::thread::spawn(move || {
            walk(&root, 0, &query, &worker_running, &worker_results);
            worker_running.store(false, Ordering::SeqCst);
        });
        Self {
            results,
            running,
            handle: Some(handle),
        }
    }

    pub fn results(&self) -> Vec<SearchHit> {
        self.results
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Signals the worker; the thread is joined on drop, never by the UI.
    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

impl Drop for SearchJob {
    fn drop(&mut self) {
        self.stop();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn walk(
    dir: &Path,
    depth: usize,
    query: &str,
    running: &AtomicBool,
    out: &Mutex<Vec<SearchHit>>,
) {
    if depth > MAX_DEPTH || !running.load(Ordering::SeqCst) {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if !running.load(Ordering::SeqCst) {
            return;
        }
        let path = entry.path();
        if path.is_dir() {
            let skip = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(|name| {
                    SKIPPED_DIRS
                        .iter()
                        .any(|dir| name.eq_ignore_ascii_case(dir))
                })
                .unwrap_or(false);
            if !skip {
                walk(&path, depth + 1, query, running, out);
            }
            continue;
        }
        if !searchable(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() > MAX_FILE {
            continue;
        }
        let remaining = {
            let guard = match out.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if guard.len() >= MAX_HITS {
                return;
            }
            MAX_HITS - guard.len()
        };
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let hits = search_text(&path, &text, query, remaining);
        if let Ok(mut guard) = out.lock() {
            guard.extend(hits);
        }
    }
}

fn searchable(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| TEXT_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_literal_lines() {
        let hits = search_text(Path::new("a.cpp"), "one two\none", "one", 50);
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].line, hits[0].column), (1, 1));
        assert_eq!((hits[1].line, hits[1].column), (2, 1));
        assert!(search_text(Path::new("a"), "abc", "", 50).is_empty());
        assert_eq!(search_text(Path::new("a"), "a", "a", 1).len(), 1);
    }
}
