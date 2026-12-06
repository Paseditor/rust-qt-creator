use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Cpp,
    Qml,
    Widgets,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpp => "C++",
            Self::Qml => "QML",
            Self::Widgets => "Widgets",
        }
    }

    pub fn language(self) -> &'static str {
        match self {
            Self::Cpp => "C++17",
            Self::Qml => "QML",
            Self::Widgets => "Qt Widgets",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Cpp => "C++",
            Self::Qml => "QML",
            Self::Widgets => "Qt Widgets",
        }
    }

    pub fn all() -> [Mode; 3] {
        [Mode::Cpp, Mode::Qml, Mode::Widgets]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Cpp,
    Qml,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Cpp,
    Header,
    Qml,
    Ui,
    Cmake,
    Pro,
    Pri,
    Qrc,
    Js,
    Text,
    Folder,
}

impl FileKind {
    pub fn from_path(path: &Path) -> Self {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if name == "cmakelists.txt" {
            return Self::Cmake;
        }
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "cpp" | "cc" | "cxx" | "c" => Self::Cpp,
            "h" | "hpp" | "hh" | "hxx" => Self::Header,
            "qml" => Self::Qml,
            "ui" => Self::Ui,
            "cmake" => Self::Cmake,
            "pro" => Self::Pro,
            "pri" => Self::Pri,
            "qrc" => Self::Qrc,
            "js" => Self::Js,
            _ => Self::Text,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Cpp => "C+",
            Self::Header => "H",
            Self::Qml => "Q",
            Self::Ui => "UI",
            Self::Cmake => "CM",
            Self::Pro => "PRO",
            Self::Pri => "PRI",
            Self::Qrc => "QRC",
            Self::Js => "JS",
            Self::Text | Self::Folder => "",
        }
    }

    pub fn lang(self) -> Lang {
        match self {
            Self::Cpp | Self::Header => Lang::Cpp,
            Self::Qml | Self::Js => Lang::Qml,
            _ => Lang::Other,
        }
    }

    pub fn mode(self) -> Mode {
        match self {
            Self::Qml | Self::Js => Mode::Qml,
            Self::Ui => Mode::Widgets,
            _ => Mode::Cpp,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Document {
    pub path: PathBuf,
    pub title: String,
    pub kind: FileKind,
    pub text: String,
    pub saved: String,
    pub dirty: bool,
    pub caret_line: usize,
    pub caret_column: usize,
    pub goto_line: Option<usize>,
    pub goto_column: Option<usize>,
}

impl Document {
    pub fn new(path: PathBuf, text: String) -> Self {
        let title = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        let kind = FileKind::from_path(&path);
        Self {
            path,
            title,
            kind,
            saved: text.clone(),
            text,
            dirty: false,
            caret_line: 1,
            caret_column: 1,
            goto_line: None,
            goto_column: None,
        }
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.text.clone();
        self.dirty = false;
    }
}
