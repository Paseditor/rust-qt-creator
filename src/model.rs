use std::collections::HashMap;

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
    Folder,
}

impl FileKind {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Cpp => "C+",
            Self::Header => "H",
            Self::Qml => "Q",
            Self::Ui => "UI",
            Self::Cmake => "CM",
            Self::Folder => "",
        }
    }

    pub fn language(self) -> &'static str {
        match self {
            Self::Cpp | Self::Header | Self::Cmake => "C++",
            Self::Qml => "QML",
            Self::Ui => "Qt Widgets",
            Self::Folder => "",
        }
    }

    pub fn lang(self) -> Lang {
        match self {
            Self::Cpp | Self::Header | Self::Cmake => Lang::Cpp,
            Self::Qml => Lang::Qml,
            Self::Ui | Self::Folder => Lang::Other,
        }
    }

    /// Which mode a file belongs to when opened.
    pub fn mode(self) -> Mode {
        match self {
            Self::Qml => Mode::Qml,
            Self::Ui => Mode::Widgets,
            _ => Mode::Cpp,
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileNode {
    pub name: String,
    pub path: String,
    pub kind: FileKind,
    pub children: Vec<FileNode>,
}

impl FileNode {
    fn file(name: &str, path: &str, kind: FileKind) -> Self {
        Self {
            name: name.to_owned(),
            path: path.to_owned(),
            kind,
            children: Vec::new(),
        }
    }

    fn folder(name: &str, path: &str, children: Vec<FileNode>) -> Self {
        Self {
            name: name.to_owned(),
            path: path.to_owned(),
            kind: FileKind::Folder,
            children,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub path: String,
    pub title: String,
    pub kind: FileKind,
}

impl Tab {
    pub fn new(path: &str, title: &str, kind: FileKind) -> Self {
        Self {
            path: path.to_owned(),
            title: title.to_owned(),
            kind,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RecentProject {
    pub name: String,
    pub path: String,
}

pub struct Project {
    pub name: String,
    pub tree: Vec<FileNode>,
    pub contents: HashMap<String, String>,
}

impl Project {
    pub fn demo() -> Self {
        let mut contents = HashMap::new();
        contents.insert("CMakeLists.txt".to_owned(), CMAKE.to_owned());
        contents.insert("src/main.cpp".to_owned(), MAIN_CPP.to_owned());
        contents.insert("src/GnssModel.cpp".to_owned(), GNSS_CPP.to_owned());
        contents.insert("src/GnssModel.h".to_owned(), GNSS_H.to_owned());
        contents.insert("qml/Main.qml".to_owned(), MAIN_QML.to_owned());
        contents.insert("widgets/ConnectionDialog.ui".to_owned(), DIALOG_UI.to_owned());

        let tree = vec![
            FileNode::file("CMakeLists.txt", "CMakeLists.txt", FileKind::Cmake),
            FileNode::folder(
                "src",
                "src",
                vec![
                    FileNode::file("main.cpp", "src/main.cpp", FileKind::Cpp),
                    FileNode::file("GnssModel.cpp", "src/GnssModel.cpp", FileKind::Cpp),
                    FileNode::file("GnssModel.h", "src/GnssModel.h", FileKind::Header),
                ],
            ),
            FileNode::folder(
                "qml",
                "qml",
                vec![FileNode::file("Main.qml", "qml/Main.qml", FileKind::Qml)],
            ),
            FileNode::folder(
                "widgets",
                "widgets",
                vec![FileNode::file(
                    "ConnectionDialog.ui",
                    "widgets/ConnectionDialog.ui",
                    FileKind::Ui,
                )],
            ),
        ];

        Self {
            name: "gnss-console".to_owned(),
            tree,
            contents,
        }
    }

    /// Flattened tree rows: `(indent_level, node)`. Folders are always expanded
    /// in the first milestone.
    pub fn rows(&self) -> Vec<(usize, &FileNode)> {
        fn walk<'a>(out: &mut Vec<(usize, &'a FileNode)>, nodes: &'a [FileNode], indent: usize) {
            for node in nodes {
                out.push((indent, node));
                if node.kind == FileKind::Folder {
                    walk(out, &node.children, indent + 1);
                }
            }
        }
        let mut out = Vec::new();
        walk(&mut out, &self.tree, 0);
        out
    }

    pub fn find(&self, path: &str) -> Option<&FileNode> {
        fn walk<'a>(nodes: &'a [FileNode], path: &str) -> Option<&'a FileNode> {
            for node in nodes {
                if node.path == path {
                    return Some(node);
                }
                if let Some(found) = walk(&node.children, path) {
                    return Some(found);
                }
            }
            None
        }
        walk(&self.tree, path)
    }
}

const CMAKE: &str = r#"cmake_minimum_required(VERSION 3.21)

project(gnss-console LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)
set(CMAKE_AUTORCC ON)
set(CMAKE_AUTOUIC ON)

find_package(Qt6 REQUIRED COMPONENTS Core Gui Qml Quick Widgets)
qt_standard_project_setup()

qt_add_executable(gnss-console
    src/main.cpp
    src/GnssModel.cpp
    src/GnssModel.h
)

qt_add_qml_module(gnss-console
    URI GnssConsole
    VERSION 1.0
    QML_FILES qml/Main.qml
)

target_link_libraries(gnss-console PRIVATE
    Qt6::Core Qt6::Gui Qt6::Qml Qt6::Quick Qt6::Widgets
)
"#;

const MAIN_CPP: &str = r#"#include <QApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>

#include "GnssModel.h"

int main(int argc, char *argv[])
{
    QApplication app(argc, argv);
    app.setApplicationName("GNSS Console");

    GnssModel receiver;
    QQmlApplicationEngine engine;

    engine.rootContext()->setContextProperty("receiver", &receiver);
    engine.loadFromModule("GnssConsole", "Main");

    if (engine.rootObjects().isEmpty())
        return 1;

    return app.exec();
}
"#;

const GNSS_H: &str = r#"#pragma once

#include <QObject>
#include <QString>

class GnssModel : public QObject
{
    Q_OBJECT
    Q_PROPERTY(bool fix READ fix NOTIFY changed)
    Q_PROPERTY(double latitude READ latitude NOTIFY changed)
    Q_PROPERTY(double longitude READ longitude NOTIFY changed)
    Q_PROPERTY(int satelliteCount READ satelliteCount NOTIFY changed)
    Q_PROPERTY(double hdop READ hdop NOTIFY changed)

public:
    explicit GnssModel(QObject *parent = nullptr);

    bool fix() const { return m_fix; }
    double latitude() const { return m_latitude; }
    double longitude() const { return m_longitude; }
    int satelliteCount() const { return m_satellites; }
    double hdop() const { return m_hdop; }

signals:
    void changed();

private:
    bool m_fix = false;
    double m_latitude = 0.0;
    double m_longitude = 0.0;
    int m_satellites = 0;
    double m_hdop = 0.0;
};
"#;

const GNSS_CPP: &str = r#"#include "GnssModel.h"

GnssModel::GnssModel(QObject *parent)
    : QObject(parent)
{
}
"#;

const MAIN_QML: &str = r##"import QtQuick
import QtQuick.Controls
import GnssConsole

ApplicationWindow {
    id: root
    width: 800
    height: 480
    visible: true
    title: "GNSS Console"
    color: "#101c22"

    ReceiverDashboard {
        id: dashboard
        anchors.fill: parent
        anchors.margins: 24
        fix: receiver.fix
        latitude: receiver.latitude
        longitude: receiver.longitude
        satellites: receiver.satelliteCount
        hdop: receiver.hdop
    }
}
"##;

const DIALOG_UI: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ui version="4.0">
 <class>ConnectionDialog</class>
 <widget class="QDialog" name="connectionDialog">
  <property name="windowTitle">
   <string>Подключение приёмника</string>
  </property>
  <layout class="QVBoxLayout" name="verticalLayout">
   <item>
    <widget class="QComboBox" name="portCombo"/>
   </item>
   <item>
    <widget class="QComboBox" name="baudCombo"/>
   </item>
   <item>
    <widget class="QPushButton" name="connectButton">
     <property name="text">
      <string>Подключить</string>
     </property>
    </widget>
   </item>
  </layout>
 </widget>
</resources>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_has_main_cpp() {
        let p = Project::demo();
        assert!(p.contents["src/main.cpp"].contains("QQmlApplicationEngine"));
    }

    #[test]
    fn rows_include_files_under_folders() {
        let p = Project::demo();
        let rows = p.rows();
        assert!(rows.iter().any(|(i, n)| *i == 1 && n.name == "main.cpp"));
        assert!(rows.iter().any(|(i, _)| *i == 0));
    }

    #[test]
    fn find_returns_node_and_mode() {
        let p = Project::demo();
        let node = p.find("qml/Main.qml").expect("missing Main.qml");
        assert_eq!(node.kind.mode(), Mode::Qml);
    }
}
