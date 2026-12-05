use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kit {
    pub name: String,
    pub qmake: PathBuf,
    pub make: PathBuf,
    pub qt_bin: PathBuf,
    pub make_bin: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProject {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProjectSettings {
    #[serde(default)]
    pub build_dir: Option<PathBuf>,
    #[serde(default)]
    pub run_target: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub kit: Option<Kit>,
    #[serde(default)]
    pub recents: Vec<RecentProject>,
    #[serde(default)]
    pub projects: HashMap<String, ProjectSettings>,
}

impl Settings {
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("Frame").join("settings.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        fs::write(path, text)
    }

    pub fn push_recent(&mut self, name: &str, path: &Path) {
        self.recents.retain(|r| r.path != path);
        self.recents.insert(
            0,
            RecentProject {
                name: name.to_owned(),
                path: path.to_path_buf(),
            },
        );
        self.recents.truncate(8);
    }

    pub fn project_settings(&self, path: &Path) -> ProjectSettings {
        self.projects
            .get(&project_key(path))
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_project_settings(&mut self, path: &Path, value: ProjectSettings) {
        self.projects.insert(project_key(path), value);
    }
}

pub fn project_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Find Qt installations under common roots and pair each with a MinGW make.
pub fn detect_kits() -> Vec<Kit> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for base in ["D:\\Qt", "C:\\Qt"] {
        let p = PathBuf::from(base);
        if p.is_dir() {
            roots.push(p);
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let p = PathBuf::from(home).join("Qt");
        if p.is_dir() {
            roots.push(p);
        }
    }

    let mut kits: Vec<Kit> = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if path.join("bin").join("qmake.exe").is_file() {
                push_kit(&mut kits, &root, &path);
            }
            let Ok(subs) = fs::read_dir(&path) else {
                continue;
            };
            for sub in subs.flatten() {
                let kit_dir = sub.path();
                if kit_dir.is_dir() && kit_dir.join("bin").join("qmake.exe").is_file() {
                    push_kit(&mut kits, &root, &kit_dir);
                }
            }
        }
    }

    kits.sort_by(|a, b| a.name.cmp(&b.name));
    kits.dedup_by(|a, b| a.qmake == b.qmake);
    kits
}

fn push_kit(kits: &mut Vec<Kit>, root: &Path, kit_dir: &Path) {
    let qmake = kit_dir.join("bin").join("qmake.exe");
    let qt_bin = kit_dir.join("bin");
    let version = version_from_path(kit_dir);
    let Some(make) = find_make(root, &version) else {
        return;
    };
    let make_bin = make.parent().map(Path::to_path_buf).unwrap_or_default();
    let kit_name = kit_dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let lower = kit_name.to_lowercase();
    // Desktop x86_64 only: skip cross-compile kits that cannot run here.
    if lower.contains("arm64")
        || lower.contains("armv7")
        || lower.contains("wasm")
        || lower.contains("android")
        || lower.contains("winrt")
    {
        return;
    }
    let is_mingw = lower.contains("mingw");
    let name = if is_mingw {
        format!("Qt {version} · MinGW · {kit_name}")
    } else {
        format!("Qt {version} · {kit_name}")
    };
    kits.push(Kit {
        name,
        qmake,
        make,
        qt_bin,
        make_bin,
    });
}

fn version_from_path(kit_dir: &Path) -> String {
    let parent = kit_dir
        .parent()
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if parent.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        parent
    } else {
        kit_dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Qt".to_owned())
    }
}

fn find_make(root: &Path, version: &str) -> Option<PathBuf> {
    let tools = root.join("Tools");
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(&tools) {
        for entry in entries.flatten() {
            let dir = entry.path();
            let make = dir.join("bin").join("mingw32-make.exe");
            if make.is_file() {
                candidates.push(make);
            }
        }
    }
    if candidates.is_empty() {
        return None;
    }

    let preferred = if version.starts_with("5.15") {
        "mingw810_64"
    } else if version.starts_with("6.11") {
        "mingw1310_64"
    } else if version.starts_with("6.") {
        "mingw1310_64"
    } else {
        ""
    };
    candidates
        .iter()
        .find(|p| {
            !preferred.is_empty()
                && p.to_string_lossy()
                    .to_lowercase()
                    .contains(preferred)
        })
        .cloned()
        .or_else(|| candidates.into_iter().next())
}

/// Pick the kit a Qt 5.15 MinGW project most likely wants.
pub fn default_kit(kits: &[Kit]) -> Option<Kit> {
    kits.iter()
        .find(|k| k.name.contains("5.15") && k.name.contains("mingw81_64"))
        .or_else(|| {
            kits.iter()
                .find(|k| {
                    k.name.contains("5.15")
                        && k.name.to_lowercase().contains("mingw")
                        && !k.name.contains("_32")
                })
        })
        .or_else(|| {
            kits.iter().find(|k| {
                k.name.to_lowercase().contains("mingw") && k.name.contains("64")
            })
        })
        .or_else(|| kits.iter().find(|k| k.name.to_lowercase().contains("mingw")))
        .or_else(|| kits.first())
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let mut s = Settings::default();
        s.kit = Some(Kit {
            name: "Qt 5.15.2 · MinGW".to_owned(),
            qmake: PathBuf::from("qmake.exe"),
            make: PathBuf::from("mingw32-make.exe"),
            qt_bin: PathBuf::from("qt/bin"),
            make_bin: PathBuf::from("mingw/bin"),
        });
        s.push_recent("gnss", Path::new("D:/Projects/GNSS_Software"));
        let text = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(back.kit, s.kit);
        assert_eq!(back.recents.len(), 1);
    }

    #[test]
    fn recent_is_deduped() {
        let mut s = Settings::default();
        s.push_recent("a", Path::new("D:/a"));
        s.push_recent("b", Path::new("D:/b"));
        s.push_recent("a", Path::new("D:/a"));
        assert_eq!(s.recents.len(), 2);
        assert_eq!(s.recents[0].name, "a");
    }
}
