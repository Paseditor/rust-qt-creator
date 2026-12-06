use std::path::{Path, PathBuf};
use std::process::Command;

/// One changed file: the two-char porcelain status code plus its path
/// relative to the repository root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitEntry {
    pub code: String,
    pub path: PathBuf,
}

fn run(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|err| format!("git: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("git {} завершился с ошибкой", args.join(" "))
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Absolute path of the repository containing `root`, if any.
pub fn repo_root(root: &Path) -> Option<PathBuf> {
    let out = run(root, &["rev-parse", "--show-toplevel"]).ok()?;
    let path = PathBuf::from(out.trim());
    if path.as_os_str().is_empty() {
        None
    } else {
        Some(path)
    }
}

/// Current branch name (`HEAD` on a detached head, None without commits).
pub fn branch(root: &Path) -> Option<String> {
    let out = run(root, &["rev-parse", "--abbrev-ref", "HEAD"]).ok()?;
    let name = out.trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_owned())
    }
}

/// True when the `git` executable exists and runs at all (`--version`
/// needs no repository).
pub fn available() -> bool {
    run(Path::new("."), &["--version"]).is_ok()
}

/// All changed files from `git status --porcelain`; the error (missing
/// git, dubious ownership, …) is shown in the panel instead of masquerading
/// as "no changes".
// ponytail: quotePath=false keeps Cyrillic paths raw instead of quoted
// octal escapes, which stage/unstage/diff could not resolve.
pub fn status(root: &Path) -> Result<Vec<GitEntry>, String> {
    let out = run(
        root,
        &["-c", "core.quotePath=false", "status", "--porcelain"],
    )?;
    Ok(parse_status(&out))
}

/// Parses `git status --porcelain`: two status chars, one space, then the
/// path; renames arrive as `old -> new` and keep the new path.
fn parse_status(text: &str) -> Vec<GitEntry> {
    let mut entries = Vec::new();
    for line in text.lines() {
        // Shortest valid row is `XY p`; the prefix is ASCII, so byte
        // slicing is safe even for non-ASCII paths.
        if line.len() < 4 {
            continue;
        }
        let (Some(code), Some(rest)) = (line.get(..2), line.get(3..)) else {
            continue;
        };
        let path = match rest.find(" -> ") {
            Some(pos) => &rest[pos + 4..],
            None => rest,
        };
        entries.push(GitEntry {
            code: code.to_owned(),
            path: PathBuf::from(path),
        });
    }
    entries
}

/// Stages one repo-relative path.
pub fn stage(root: &Path, path: &Path) -> Result<(), String> {
    run(
        root,
        &["add", "--", &path.to_string_lossy()],
    )
    .map(|_| ())
}

/// Unstages one path; falls back to `reset` for git versions without
/// `restore --staged`.
pub fn unstage(root: &Path, path: &Path) -> Result<(), String> {
    let args = ["restore", "--staged", "--", &path.to_string_lossy()];
    if run(root, &args).is_ok() {
        return Ok(());
    }
    run(root, &["reset", "HEAD", "--", &path.to_string_lossy()]).map(|_| ())
}

/// Diff of one path against HEAD (staged and unstaged changes). A
/// repository without commits has no HEAD, so staged new files fall back
/// to the index diff.
pub fn diff(root: &Path, path: &Path) -> Result<String, String> {
    let args = ["diff", "HEAD", "--", &path.to_string_lossy()];
    match run(root, &args) {
        Ok(text) => Ok(text),
        Err(_) => run(root, &["diff", "--cached", "--", &path.to_string_lossy()]),
    }
}

/// Commits the staged index; empty messages are rejected before git runs.
pub fn commit(root: &Path, message: &str) -> Result<String, String> {
    if message.trim().is_empty() {
        return Err("Сообщение коммита пусто".to_owned());
    }
    run(root, &["commit", "-m", message])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_porcelain_status() {
        let text = " M src/main.cpp\n?? notes.txt\nM  staged.h\nR  old.cpp -> new.cpp\n";
        let entries = parse_status(text);
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].code, " M");
        assert_eq!(entries[0].path, PathBuf::from("src/main.cpp"));
        assert_eq!(entries[1].code, "??");
        assert_eq!(entries[3].path, PathBuf::from("new.cpp"));
    }

    #[test]
    fn parse_status_keeps_non_ascii_paths_raw() {
        let entries = parse_status("?? тест.txt\nR  старый.cpp -> новый.cpp\n");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].path, PathBuf::from("тест.txt"));
        assert_eq!(entries[1].path, PathBuf::from("новый.cpp"));
    }

    #[test]
    fn status_reports_unquoted_non_ascii_paths() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "frame-git-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let init = Command::new("git")
            .current_dir(&dir)
            .args(["init"])
            .output()
            .unwrap();
        if !init.status.success() {
            let _ = fs::remove_dir_all(&dir);
            return; // no usable git: nothing to assert
        }
        fs::write(dir.join("тест.txt"), "x\n").unwrap();

        let entries = status(&dir).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].code, "??");
        assert_eq!(entries[0].path, PathBuf::from("тест.txt"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn diff_falls_back_to_cached_on_unborn_head() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "frame-git-diff-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let init = Command::new("git")
            .current_dir(&dir)
            .args(["init"])
            .output()
            .unwrap();
        if !init.status.success() {
            let _ = fs::remove_dir_all(&dir);
            return; // no usable git: nothing to assert
        }
        let path = dir.join("тест.txt");
        fs::write(&path, "привет\n").unwrap();
        // `git add` needs no identity, so this works in a fresh repo
        // whose HEAD is unborn.
        let added = Command::new("git")
            .current_dir(&dir)
            .args(["add", "--", "тест.txt"])
            .output()
            .unwrap();
        assert!(added.status.success());

        // `git diff HEAD` fails on an unborn HEAD; the index diff answers.
        let text = diff(&dir, Path::new("тест.txt")).unwrap();
        assert!(text.contains("привет"), "diff: {text}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn commit_rejects_empty_message() {
        let root = Path::new(".");
        assert!(commit(root, "").is_err());
        assert!(commit(root, "   \t ").is_err());
    }
}
