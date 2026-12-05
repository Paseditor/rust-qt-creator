use std::collections::BTreeMap;
use std::path::PathBuf;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2,
};
use xmltree::{Element, XMLNode};

use crate::theme;

const FORM_BG: Color32 = Color32::from_rgb(0xf2, 0xf0, 0xe7);
const FORM_TEXT: Color32 = Color32::from_rgb(0x22, 0x24, 0x21);
const FORM_LINE: Color32 = Color32::from_rgb(0xc9, 0xc6, 0xbc);
const FORM_FIELD: Color32 = Color32::from_rgb(0xfa, 0xf9, 0xf4);
const FORM_MUTED: Color32 = Color32::from_rgb(0x82, 0x7f, 0x74);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayoutKind {
    VBox,
    HBox,
    Grid,
    Form,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WidgetKind {
    Label,
    PushButton,
    LineEdit,
    ComboBox,
    CheckBox,
    RadioButton,
    SpinBox,
    TextEdit,
    GroupBox,
    Frame,
    ToolButton,
    ProgressBar,
    Slider,
    TableWidget,
    TabWidget,
}

impl WidgetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Label => "QLabel",
            Self::PushButton => "QPushButton",
            Self::LineEdit => "QLineEdit",
            Self::ComboBox => "QComboBox",
            Self::CheckBox => "QCheckBox",
            Self::RadioButton => "QRadioButton",
            Self::SpinBox => "QSpinBox",
            Self::TextEdit => "QTextEdit",
            Self::GroupBox => "QGroupBox",
            Self::Frame => "QFrame",
            Self::ToolButton => "QToolButton",
            Self::ProgressBar => "QProgressBar",
            Self::Slider => "QSlider",
            Self::TableWidget => "QTableWidget",
            Self::TabWidget => "QTabWidget",
        }
    }

    pub fn class(self) -> &'static str {
        self.label()
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Label => "Label",
            Self::PushButton => "Button",
            Self::LineEdit => "",
            Self::ComboBox => "Item 1",
            Self::CheckBox => "Check Box",
            Self::RadioButton => "Radio Button",
            Self::SpinBox => "",
            Self::TextEdit => "",
            Self::GroupBox => "Group Box",
            Self::Frame => "",
            Self::ToolButton => "Tool",
            Self::ProgressBar => "",
            Self::Slider => "",
            Self::TableWidget => "",
            Self::TabWidget => "",
        }
    }

    pub fn all() -> [WidgetKind; 15] {
        [
            Self::Label,
            Self::PushButton,
            Self::ToolButton,
            Self::LineEdit,
            Self::ComboBox,
            Self::CheckBox,
            Self::RadioButton,
            Self::SpinBox,
            Self::Slider,
            Self::ProgressBar,
            Self::TextEdit,
            Self::TableWidget,
            Self::GroupBox,
            Self::TabWidget,
            Self::Frame,
        ]
    }
}

#[derive(Clone, Debug)]
pub struct UiNode {
    pub path: Vec<usize>,
    pub class: String,
    pub name: String,
    pub text: String,
    pub props: BTreeMap<String, String>,
    pub geometry: Option<(i32, i32, i32, i32)>,
    pub layout: Option<LayoutKind>,
    pub layout_path: Option<Vec<usize>>,
    pub children: Vec<UiNode>,
    pub grid_pos: Option<(i32, i32)>,
    pub is_layout: bool,
    pub layout_managed: bool,
}

impl UiNode {
    pub fn find(&self, path: &[usize]) -> Option<&UiNode> {
        if self.path == path {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(path))
    }
}

pub struct UiDesigner {
    pub path: PathBuf,
    pub root: Element,
    pub form: UiNode,
    pub class_name: String,
    pub source: String,
    pub selected: Option<Vec<usize>>,
    pub undo: Vec<String>,
    pub redo: Vec<String>,
}

impl UiDesigner {
    pub fn parse(path: PathBuf, source: String) -> Result<Self, String> {
        let root = Element::parse(source.as_bytes()).map_err(|err| format!("Ошибка XML: {err}"))?;
        let class_name = root
            .get_child("class")
            .map(child_text)
            .unwrap_or_default();
        let (index, widget) = root
            .children
            .iter()
            .enumerate()
            .find_map(|(index, child)| {
                child
                    .as_element()
                    .filter(|element| element.name == "widget")
                    .map(|element| (index, element))
            })
            .ok_or_else(|| "В .ui нет корневого <widget>".to_owned())?;
        let form = parse_widget(widget, vec![index], None, false);
        Ok(Self {
            path,
            root,
            form,
            class_name,
            source,
            selected: None,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    pub fn serialize(&self) -> String {
        let mut buffer = Vec::new();
        let config = xmltree::EmitterConfig::new().perform_indent(true);
        if self.root.write_with_config(&mut buffer, config).is_err() {
            return self.source.clone();
        }
        String::from_utf8(buffer).unwrap_or_else(|_| self.source.clone())
    }

    pub fn selected(&self) -> Option<&UiNode> {
        self.selected
            .as_deref()
            .and_then(|path| self.form.find(path))
    }
}

fn child_text(element: &Element) -> String {
    let mut text = String::new();
    for child in &element.children {
        match child {
            XMLNode::Text(value) | XMLNode::CData(value) => text.push_str(value),
            _ => {}
        }
    }
    text.trim().to_owned()
}

fn parse_widget(
    element: &Element,
    path: Vec<usize>,
    grid: Option<(i32, i32)>,
    layout_managed: bool,
) -> UiNode {
    let class = element
        .attributes
        .get("class")
        .cloned()
        .unwrap_or_default();
    let name = element
        .attributes
        .get("name")
        .cloned()
        .unwrap_or_default();
    let mut props = BTreeMap::new();
    let mut text = String::new();
    let mut geometry = None;

    for child in &element.children {
        let Some(child) = child.as_element() else {
            continue;
        };
        if child.name == "property" {
            let Some(property) = child.attributes.get("name") else {
                continue;
            };
            if property == "geometry" {
                geometry = child
                    .children
                    .iter()
                    .filter_map(|node| node.as_element())
                    .find(|node| node.name == "rect")
                    .and_then(parse_rect);
                continue;
            }
            if matches!(
                property.as_str(),
                "minimumSize" | "maximumSize" | "sizeHint"
            ) {
                if let Some(value) = size_value(child) {
                    props.insert(property.clone(), value);
                }
                continue;
            }
            let Some(value) = scalar_value(child) else {
                continue;
            };
            props.insert(property.clone(), value.clone());
            if text.is_empty()
                && matches!(
                    property.as_str(),
                    "text" | "windowTitle" | "title" | "placeholderText"
                )
            {
                text = value;
            }
        } else if child.name == "attribute" {
            let Some(attribute) = child.attributes.get("name") else {
                continue;
            };
            if attribute == "title" {
                if let Some(value) = scalar_value(child) {
                    props.insert(attribute.clone(), value.clone());
                    if text.is_empty() {
                        text = value;
                    }
                }
            }
        }
    }

    let mut layout = None;
    let mut layout_path = None;
    let mut children = Vec::new();
    if let Some((layout_index, layout_element)) = element
        .children
        .iter()
        .enumerate()
        .find_map(|(index, child)| {
            child
                .as_element()
                .filter(|node| node.name == "layout")
                .map(|node| (index, node))
        })
    {
        let mut path_to_layout = path.clone();
        path_to_layout.push(layout_index);
        let layout_node = parse_layout(layout_element, path_to_layout);
        layout = layout_node.layout;
        layout_path = Some(layout_node.path.clone());
        children = layout_node.children;
    } else {
        for (index, child) in element.children.iter().enumerate() {
            let Some(child) = child.as_element() else {
                continue;
            };
            if child.name == "widget" {
                let mut path_to_child = path.clone();
                path_to_child.push(index);
                children.push(parse_widget(child, path_to_child, None, false));
            }
        }
    }

    UiNode {
        path,
        class,
        name,
        text,
        props,
        geometry,
        layout,
        layout_path,
        children,
        grid_pos: grid,
        is_layout: false,
        layout_managed,
    }
}

fn parse_layout(element: &Element, path: Vec<usize>) -> UiNode {
    let class = element
        .attributes
        .get("class")
        .cloned()
        .unwrap_or_default();
    let name = element
        .attributes
        .get("name")
        .cloned()
        .unwrap_or_default();
    let kind = layout_kind(&class);
    let mut children = Vec::new();
    for (item_index, item) in element.children.iter().enumerate() {
        let Some(item) = item.as_element() else {
            continue;
        };
        if item.name != "item" {
            continue;
        }
        let grid = item
            .attributes
            .get("row")
            .and_then(|row| row.parse::<i32>().ok())
            .zip(item.attributes.get("column").and_then(|col| col.parse::<i32>().ok()));
        for (child_index, child) in item.children.iter().enumerate() {
            let Some(child) = child.as_element() else {
                continue;
            };
            let mut path_to_child = path.clone();
            path_to_child.push(item_index);
            path_to_child.push(child_index);
            match child.name.as_str() {
                "widget" => children.push(parse_widget(child, path_to_child, grid, true)),
                "layout" => children.push(parse_layout(child, path_to_child)),
                "spacer" => children.push(parse_spacer(child, path_to_child)),
                _ => {}
            }
        }
    }
    UiNode {
        path: path.clone(),
        class: class.clone(),
        name,
        text: String::new(),
        props: BTreeMap::new(),
        geometry: None,
        layout: Some(kind),
        layout_path: Some(path),
        children,
        grid_pos: None,
        is_layout: true,
        layout_managed: true,
    }
}

fn layout_kind(class: &str) -> LayoutKind {
    match class {
        "QVBoxLayout" => LayoutKind::VBox,
        "QHBoxLayout" => LayoutKind::HBox,
        "QGridLayout" => LayoutKind::Grid,
        "QFormLayout" => LayoutKind::Form,
        _ => LayoutKind::Other,
    }
}

fn parse_spacer(element: &Element, path: Vec<usize>) -> UiNode {
    let mut width = 20;
    let mut height = 20;
    if let Some(property) = element
        .children
        .iter()
        .filter_map(|child| child.as_element())
        .find(|element| {
            element.name == "property"
                && element.attributes.get("name").map(String::as_str) == Some("sizeHint")
        })
    {
        if let Some(size) = property
            .children
            .iter()
            .filter_map(|child| child.as_element())
            .find(|element| element.name == "size")
        {
            for child in &size.children {
                let Some(child) = child.as_element() else {
                    continue;
                };
                let value = child_text(child).parse::<i32>().unwrap_or(0).max(1);
                match child.name.as_str() {
                    "width" => width = value,
                    "height" => height = value,
                    _ => {}
                }
            }
        }
    }
    UiNode {
        path,
        class: "Spacer".to_owned(),
        name: "spacer".to_owned(),
        text: String::new(),
        props: BTreeMap::new(),
        geometry: Some((0, 0, width, height)),
        layout: None,
        layout_path: None,
        children: Vec::new(),
        grid_pos: None,
        is_layout: false,
        layout_managed: true,
    }
}

fn parse_rect(element: &Element) -> Option<(i32, i32, i32, i32)> {
    let mut x = 0;
    let mut y = 0;
    let mut width = 0;
    let mut height = 0;
    for child in &element.children {
        let Some(child) = child.as_element() else {
            continue;
        };
        let Ok(value) = child_text(child).parse::<i32>() else {
            continue;
        };
        match child.name.as_str() {
            "x" => x = value,
            "y" => y = value,
            "width" => width = value,
            "height" => height = value,
            _ => {}
        }
    }
    (width > 0 && height > 0).then_some((x, y, width, height))
}

fn scalar_value(element: &Element) -> Option<String> {
    for child in &element.children {
        let Some(child) = child.as_element() else {
            continue;
        };
        if matches!(
            child.name.as_str(),
            "string" | "number" | "bool" | "enum" | "double" | "long" | "char" | "cstring"
        ) {
            return Some(child_text(child));
        }
    }
    let text = child_text(element);
    (!text.is_empty()).then_some(text)
}

fn size_value(property: &Element) -> Option<String> {
    let size = property
        .children
        .iter()
        .filter_map(|child| child.as_element())
        .find(|element| element.name == "size")?;
    let mut width = 0;
    let mut height = 0;
    for child in &size.children {
        let Some(child) = child.as_element() else {
            continue;
        };
        let value = child_text(child).parse::<i32>().ok()?;
        match child.name.as_str() {
            "width" => width = value,
            "height" => height = value,
            _ => {}
        }
    }
    Some(format!("{width},{height}"))
}

fn parse_size(value: &str) -> Option<(i32, i32)> {
    let (width, height) = value.trim().split_once(',')?;
    Some((width.trim().parse().ok()?, height.trim().parse().ok()?))
}

fn size_element(width: i32, height: i32) -> Element {
    let mut size = Element::new("size");
    for (tag, value) in [("width", width), ("height", height)] {
        let mut node = Element::new(tag);
        node.children.push(XMLNode::Text(value.to_string()));
        size.children.push(XMLNode::Element(node));
    }
    size
}

pub fn node_at<'a>(root: &'a Element, path: &[usize]) -> Option<&'a Element> {
    let mut current = root;
    for &index in path {
        current = current.children.get(index)?.as_element()?;
    }
    Some(current)
}

fn node_at_mut<'a>(root: &'a mut Element, path: &[usize]) -> Option<&'a mut Element> {
    let mut current = root;
    for &index in path {
        current = current.children.get_mut(index)?.as_mut_element()?;
    }
    Some(current)
}

fn property_index(element: &Element, name: &str) -> Option<usize> {
    element.children.iter().position(|child| {
        child
            .as_element()
            .map(|node| {
                node.name == "property"
                    && node.attributes.get("name").map(String::as_str) == Some(name)
            })
            .unwrap_or(false)
    })
}

fn set_scalar(property: &mut Element, value: &str, bool_value: bool, number_value: bool) {
    for child in &mut property.children {
        if let Some(element) = child.as_mut_element() {
            if matches!(
                element.name.as_str(),
                "string" | "number" | "bool" | "enum" | "double" | "long" | "char" | "cstring"
            ) {
                element.children = vec![XMLNode::Text(value.to_owned())];
                return;
            }
        }
    }
    let tag = if bool_value {
        "bool"
    } else if number_value {
        "number"
    } else {
        "string"
    };
    let mut element = Element::new(tag);
    element.children.push(XMLNode::Text(value.to_owned()));
    property.children = vec![XMLNode::Element(element)];
}

pub fn set_property(root: &mut Element, widget_path: &[usize], name: &str, value: &str) -> bool {
    let Some(widget) = node_at_mut(root, widget_path) else {
        return false;
    };
    if name == "objectName" {
        widget.attributes.insert("name".to_owned(), value.to_owned());
        return true;
    }
    if name == "geometry" {
        let Some((x, y, width, height)) = parse_geometry(value) else {
            return false;
        };
        let index = match property_index(widget, "geometry") {
            Some(index) => index,
            None => {
                let mut property = Element::new("property");
                property
                    .attributes
                    .insert("name".to_owned(), "geometry".to_owned());
                widget.children.push(XMLNode::Element(property));
                widget.children.len() - 1
            }
        };
        let Some(property) = widget
            .children
            .get_mut(index)
            .and_then(XMLNode::as_mut_element)
        else {
            return false;
        };
        property.children.clear();
        property
            .children
            .push(XMLNode::Element(rect_element(x, y, width, height)));
        return true;
    }
    if matches!(
        name,
        "minimumSize" | "maximumSize" | "sizeHint"
    ) {
        let Some((width, height)) = parse_size(value) else {
            return false;
        };
        let index = match property_index(widget, name) {
            Some(index) => index,
            None => {
                let mut property = Element::new("property");
                property
                    .attributes
                    .insert("name".to_owned(), name.to_owned());
                widget.children.push(XMLNode::Element(property));
                widget.children.len() - 1
            }
        };
        let Some(property) = widget
            .children
            .get_mut(index)
            .and_then(XMLNode::as_mut_element)
        else {
            return false;
        };
        property.children = vec![XMLNode::Element(size_element(width, height))];
        return true;
    }

    let bool_value = matches!(
        name,
        "enabled"
            | "checked"
            | "checkable"
            | "default"
            | "autoDefault"
            | "flat"
            | "visible"
            | "readOnly"
            | "frame"
            | "wordWrap"
    );
    let number_value = !bool_value
        && !matches!(
            name,
            "text" | "windowTitle" | "title" | "placeholderText" | "toolTip"
        )
        && value.parse::<f64>().is_ok();

    match property_index(widget, name) {
        Some(index) => {
            if let Some(property) = widget
                .children
                .get_mut(index)
                .and_then(XMLNode::as_mut_element)
            {
                set_scalar(property, value, bool_value, number_value);
                true
            } else {
                false
            }
        }
        None => {
            let mut property = Element::new("property");
            property
                .attributes
                .insert("name".to_owned(), name.to_owned());
            set_scalar(&mut property, value, bool_value, number_value);
            widget.children.push(XMLNode::Element(property));
            true
        }
    }
}

pub fn rename_widget(root: &mut Element, widget_path: &[usize], name: &str) -> bool {
    let Some(widget) = node_at(root, widget_path) else {
        return false;
    };
    let current = widget.attributes.get("name").cloned().unwrap_or_default();
    if current == name {
        return true;
    }
    let mut names = Vec::new();
    collect_names(root, &mut names);
    if names.iter().any(|existing| existing == name) {
        return false;
    }
    let Some(widget) = node_at_mut(root, widget_path) else {
        return false;
    };
    widget.attributes.insert("name".to_owned(), name.to_owned());
    true
}

pub fn delete_widget(root: &mut Element, widget_path: &[usize]) -> bool {
    if widget_path.len() < 2 {
        return false;
    }
    let parent_path = &widget_path[..widget_path.len() - 1];
    let parent_is_item = node_at(root, parent_path)
        .map(|element| element.name == "item")
        .unwrap_or(false);
    if parent_is_item {
        remove_child(root, &widget_path[..widget_path.len() - 1])
    } else {
        remove_child(root, widget_path)
    }
}

pub fn add_tab_page(
    root: &mut Element,
    tab_widget_path: &[usize],
) -> Option<Vec<usize>> {
    let tab = node_at_mut(root, tab_widget_path)?;
    let name = tab
        .attributes
        .get("name")
        .cloned()
        .unwrap_or_else(|| "tabWidget".to_owned());
    let count = tab
        .children
        .iter()
        .filter(|child| {
            child
                .as_element()
                .map(|element| element.name == "widget")
                .unwrap_or(false)
        })
        .count();
    let mut page = Element::new("widget");
    page.attributes
        .insert("class".to_owned(), "QWidget".to_owned());
    page.attributes
        .insert("name".to_owned(), format!("{name}Page{}", count + 1));
    let mut attribute = Element::new("attribute");
    attribute
        .attributes
        .insert("name".to_owned(), "title".to_owned());
    let mut title = Element::new("string");
    title
        .children
        .push(XMLNode::Text(format!("Tab {}", count + 1)));
    attribute.children.push(XMLNode::Element(title));
    page.children.push(XMLNode::Element(attribute));
    let index = tab.children.len();
    tab.children.push(XMLNode::Element(page));
    let mut path = tab_widget_path.to_vec();
    path.push(index);
    Some(path)
}

pub fn move_widget(
    root: &mut Element,
    widget_path: &[usize],
    direction: i8,
) -> Option<Vec<usize>> {
    if widget_path.len() < 2 {
        return None;
    }
    let parent_path = &widget_path[..widget_path.len() - 1];
    if node_at(root, parent_path)
        .map(|element| element.name == "item")
        .unwrap_or(false)
    {
        // Layout items are ordered by the layout, not by z-order.
        return None;
    }
    let index = widget_path[widget_path.len() - 1];
    let parent = node_at_mut(root, parent_path)?;
    let widget_indices: Vec<usize> = parent
        .children
        .iter()
        .enumerate()
        .filter(|(_, child)| {
            child
                .as_element()
                .map(|element| element.name == "widget")
                .unwrap_or(false)
        })
        .map(|(index, _)| index)
        .collect();
    let position = widget_indices.iter().position(|&candidate| candidate == index)?;
    let target_position = if direction < 0 {
        position.checked_sub(1)?
    } else {
        if position + 1 >= widget_indices.len() {
            return None;
        }
        position + 1
    };
    let target_index = widget_indices[target_position];
    parent.children.swap(index, target_index);

    let mut new_path = parent_path.to_vec();
    new_path.push(target_index);
    Some(new_path)
}

pub fn duplicate_widget(root: &mut Element, widget_path: &[usize]) -> Option<Vec<usize>> {
    if widget_path.len() < 2 {
        return None;
    }
    let parent_path = &widget_path[..widget_path.len() - 1];
    let parent_is_item = node_at(root, parent_path)
        .map(|element| element.name == "item")
        .unwrap_or(false);
    let class = node_at(root, widget_path)?
        .attributes
        .get("class")
        .cloned()
        .unwrap_or_default();
    let new_name = unique_name(root, &class);

    if parent_is_item {
        let mut item = node_at(root, parent_path)?.clone();
        let child_index = item
            .children
            .iter()
            .position(|child| {
                child
                    .as_element()
                    .map(|element| element.name == "widget")
                    .unwrap_or(false)
            })
            .unwrap_or(0);
        if let Some(widget) = item
            .children
            .get_mut(child_index)
            .and_then(XMLNode::as_mut_element)
        {
            widget
                .attributes
                .insert("name".to_owned(), new_name.clone());
        }
        let layout_path = &parent_path[..parent_path.len() - 1];
        let layout = node_at_mut(root, layout_path)?;
        let insert_at = parent_path.last()? + 1;
        layout
            .children
            .insert(insert_at, XMLNode::Element(item));
        let mut new_path = layout_path.to_vec();
        new_path.push(insert_at);
        new_path.push(child_index);
        Some(new_path)
    } else {
        let mut copy = node_at(root, widget_path)?.clone();
        copy.attributes
            .insert("name".to_owned(), new_name.clone());
        let parent = node_at_mut(root, parent_path)?;
        let insert_at = widget_path.last()? + 1;
        parent.children.insert(insert_at, XMLNode::Element(copy));
        let mut new_path = parent_path.to_vec();
        new_path.push(insert_at);
        Some(new_path)
    }
}

fn remove_child(root: &mut Element, path: &[usize]) -> bool {
    if path.is_empty() {
        return false;
    }
    let parent_path = &path[..path.len() - 1];
    let index = path[path.len() - 1];
    let Some(parent) = node_at_mut(root, parent_path) else {
        return false;
    };
    if index < parent.children.len() {
        parent.children.remove(index);
        true
    } else {
        false
    }
}

pub fn add_widget(
    root: &mut Element,
    parent_widget_path: &[usize],
    layout_path: Option<&[usize]>,
    kind: WidgetKind,
    at: Option<(i32, i32)>,
) -> Option<Vec<usize>> {
    let name = unique_name(root, kind.class());
    let mut widget = build_widget(kind, &name);
    if let Some(layout_path) = layout_path {
        let layout = node_at_mut(root, layout_path)?;
        let count = layout
            .children
            .iter()
            .filter(|child| {
                child
                    .as_element()
                    .map(|element| element.name == "item")
                    .unwrap_or(false)
            })
            .count();
        let mut item = Element::new("item");
        item.attributes
            .insert("row".to_owned(), (count / 2).to_string());
        item.attributes
            .insert("column".to_owned(), (count % 2).to_string());
        item.children.push(XMLNode::Element(widget));
        let item_index = layout.children.len();
        layout.children.push(XMLNode::Element(item));
        let mut path = layout_path.to_vec();
        path.push(item_index);
        path.push(0);
        Some(path)
    } else {
        let (x, y) = at.unwrap_or((20, 20));
        widget
            .children
            .push(XMLNode::Element(geometry_property(x, y, 120, 28)));
        let parent = node_at_mut(root, parent_widget_path)?;
        let index = parent.children.len();
        parent.children.push(XMLNode::Element(widget));
        let mut path = parent_widget_path.to_vec();
        path.push(index);
        Some(path)
    }
}

pub fn set_layout(
    root: &mut Element,
    widget_path: &[usize],
    kind: Option<LayoutKind>,
) -> bool {
    let new_layout_name = kind.map(|kind| unique_layout_name(root, kind));
    let Some(widget) = node_at_mut(root, widget_path) else {
        return false;
    };
    let existing = widget.children.iter().position(|child| {
        child
            .as_element()
            .map(|element| element.name == "layout")
            .unwrap_or(false)
    });

    match kind {
        Some(kind) => {
            let class = layout_class(kind);
            if let Some(index) = existing {
                let Some(layout) = widget
                    .children
                    .get_mut(index)
                    .and_then(XMLNode::as_mut_element)
                else {
                    return false;
                };
                layout
                    .attributes
                    .insert("class".to_owned(), class.to_owned());
                if kind == LayoutKind::Grid {
                    for (index, item) in layout
                        .children
                        .iter_mut()
                        .filter_map(XMLNode::as_mut_element)
                        .filter(|element| element.name == "item")
                        .enumerate()
                    {
                        item.attributes
                            .insert("row".to_owned(), (index / 2).to_string());
                        item.attributes
                            .insert("column".to_owned(), (index % 2).to_string());
                    }
                }
                true
            } else {
                let mut items = Vec::new();
                let mut keep = Vec::new();
                for child in std::mem::take(&mut widget.children) {
                    match child {
                        XMLNode::Element(element) if element.name == "widget" => {
                            let mut item = Element::new("item");
                            if kind == LayoutKind::Grid {
                                let index = items.len();
                                item.attributes
                                    .insert("row".to_owned(), (index / 2).to_string());
                                item.attributes
                                    .insert("column".to_owned(), (index % 2).to_string());
                            }
                            item.children.push(XMLNode::Element(element));
                            items.push(XMLNode::Element(item));
                        }
                        other => keep.push(other),
                    }
                }
                if items.is_empty() {
                    widget.children = keep;
                    return false;
                }
                let mut layout = Element::new("layout");
                layout
                    .attributes
                    .insert("class".to_owned(), class.to_owned());
                layout
                    .attributes
                    .insert("name".to_owned(), new_layout_name.clone().unwrap_or_default());
                layout.children = items;
                keep.push(XMLNode::Element(layout));
                widget.children = keep;
                true
            }
        }
        None => {
            let Some(index) = existing else {
                return false;
            };
            let Some(layout) = widget.children.get(index).and_then(XMLNode::as_element) else {
                return false;
            };
            let mut moved = Vec::new();
            let mut y = 10;
            for item in layout
                .children
                .iter()
                .filter_map(XMLNode::as_element)
                .filter(|element| element.name == "item")
            {
                let Some(child) = item
                    .children
                    .iter()
                    .filter_map(XMLNode::as_element)
                    .find(|element| element.name == "widget")
                else {
                    continue;
                };
                let mut child = child.clone();
                child.children.retain(|node| {
                    node.as_element()
                        .map(|element| {
                            !(element.name == "property"
                                && element.attributes.get("name").map(String::as_str)
                                    == Some("geometry"))
                        })
                        .unwrap_or(true)
                });
                child
                    .children
                    .push(XMLNode::Element(geometry_property(10, y, 120, 28)));
                moved.push(XMLNode::Element(child));
                y += 34;
            }
            widget.children.remove(index);
            widget.children.extend(moved);
            true
        }
    }
}

fn layout_class(kind: LayoutKind) -> &'static str {
    match kind {
        LayoutKind::VBox => "QVBoxLayout",
        LayoutKind::HBox => "QHBoxLayout",
        LayoutKind::Grid => "QGridLayout",
        LayoutKind::Form => "QFormLayout",
        LayoutKind::Other => "QVBoxLayout",
    }
}

fn unique_layout_name(root: &Element, kind: LayoutKind) -> String {
    let mut names = Vec::new();
    collect_element_names(root, &mut names);
    let base = match kind {
        LayoutKind::VBox => "verticalLayout",
        LayoutKind::HBox => "horizontalLayout",
        LayoutKind::Grid => "gridLayout",
        LayoutKind::Form => "formLayout",
        LayoutKind::Other => "layout",
    };
    let mut index = 1;
    loop {
        let candidate = format!("{base}{index}");
        if !names.iter().any(|name| name == &candidate) {
            return candidate;
        }
        index += 1;
    }
}

fn collect_element_names(element: &Element, names: &mut Vec<String>) {
    if let Some(name) = element.attributes.get("name") {
        names.push(name.clone());
    }
    for child in &element.children {
        if let Some(child) = child.as_element() {
            collect_element_names(child, names);
        }
    }
}

fn build_widget(kind: WidgetKind, name: &str) -> Element {
    let mut widget = Element::new("widget");
    widget
        .attributes
        .insert("class".to_owned(), kind.class().to_owned());
    widget
        .attributes
        .insert("name".to_owned(), name.to_owned());
    let text = kind.text();
    if !text.is_empty() {
        let mut property = Element::new("property");
        property
            .attributes
            .insert("name".to_owned(), "text".to_owned());
        let mut value = Element::new("string");
        value.children.push(XMLNode::Text(text.to_owned()));
        property.children.push(XMLNode::Element(value));
        widget.children.push(XMLNode::Element(property));
    }
    if kind == WidgetKind::TabWidget {
        for index in 1..=2 {
            let mut page = Element::new("widget");
            page.attributes
                .insert("class".to_owned(), "QWidget".to_owned());
            page.attributes
                .insert("name".to_owned(), format!("{name}Page{index}"));
            let mut attribute = Element::new("attribute");
            attribute
                .attributes
                .insert("name".to_owned(), "title".to_owned());
            let mut value = Element::new("string");
            value
                .children
                .push(XMLNode::Text(format!("Tab {index}")));
            attribute.children.push(XMLNode::Element(value));
            page.children.push(XMLNode::Element(attribute));
            widget.children.push(XMLNode::Element(page));
        }
    }
    widget
}

fn geometry_property(x: i32, y: i32, width: i32, height: i32) -> Element {
    let mut property = Element::new("property");
    property
        .attributes
        .insert("name".to_owned(), "geometry".to_owned());
    property
        .children
        .push(XMLNode::Element(rect_element(x, y, width, height)));
    property
}

fn rect_element(x: i32, y: i32, width: i32, height: i32) -> Element {
    let mut rect = Element::new("rect");
    for (tag, value) in [
        ("x", x),
        ("y", y),
        ("width", width),
        ("height", height),
    ] {
        let mut node = Element::new(tag);
        node.children.push(XMLNode::Text(value.to_string()));
        rect.children.push(XMLNode::Element(node));
    }
    rect
}

fn parse_geometry(text: &str) -> Option<(i32, i32, i32, i32)> {
    let parts: Vec<i32> = text
        .split(',')
        .map(|part| part.trim().parse::<i32>().ok())
        .collect::<Option<Vec<_>>>()?;
    (parts.len() == 4).then(|| (parts[0], parts[1], parts[2], parts[3]))
}

fn unique_name(root: &Element, class: &str) -> String {
    let mut names = Vec::new();
    collect_names(root, &mut names);
    let base = class.strip_prefix('Q').unwrap_or(class);
    let mut chars = base.chars();
    let first = chars
        .next()
        .map(|c| c.to_lowercase().collect::<String>())
        .unwrap_or_default();
    let stem = format!("{first}{}", chars.as_str());
    let mut index = 1;
    loop {
        let candidate = format!("{stem}{index}");
        if !names.iter().any(|name| name == &candidate) {
            return candidate;
        }
        index += 1;
    }
}

fn collect_names(element: &Element, names: &mut Vec<String>) {
    if element.name == "widget" {
        if let Some(name) = element.attributes.get("name") {
            names.push(name.clone());
        }
    }
    for child in &element.children {
        if let Some(child) = child.as_element() {
            collect_names(child, names);
        }
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Hit {
    pub rect: Rect,
    pub path: Vec<usize>,
}

pub struct RenderOutput {
    pub hits: Vec<Hit>,
    pub origin: Pos2,
    pub scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
struct Style {
    bg: Option<Color32>,
    fg: Option<Color32>,
    border: Option<(Color32, f32)>,
    radius: Option<f32>,
    font_size: Option<f32>,
    bold: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            bg: None,
            fg: Some(FORM_TEXT),
            border: None,
            radius: None,
            font_size: None,
            bold: false,
        }
    }
}

fn resolve_style(node: &UiNode, sheets: &[String], inherited: &Style) -> Style {
    let mut style = Style {
        bg: None,
        fg: inherited.fg,
        border: None,
        radius: None,
        font_size: inherited.font_size,
        bold: inherited.bold,
    };
    for css in sheets {
        for (selector, declarations) in parse_css_rules(css) {
            if selector_matches(&selector, &node.class, &node.name) {
                apply_css_declarations(&mut style, declarations);
            }
        }
    }
    style
}

fn parse_css_rules(css: &str) -> Vec<(String, String)> {
    let mut cleaned = String::new();
    let mut in_comment = false;
    let mut previous = '\0';
    for ch in css.chars() {
        if in_comment {
            if previous == '*' && ch == '/' {
                in_comment = false;
            }
            previous = ch;
            continue;
        }
        if previous == '/' && ch == '*' {
            in_comment = true;
            cleaned.pop();
            previous = ch;
            continue;
        }
        cleaned.push(ch);
        previous = ch;
    }

    let mut rules = Vec::new();
    let mut rest = cleaned.as_str();
    while let Some(open) = rest.find('{') {
        let selector = rest[..open].trim().to_owned();
        let Some(close) = rest[open + 1..].find('}') else {
            break;
        };
        let declarations = rest[open + 1..open + 1 + close].to_owned();
        if !selector.is_empty() && !selector.starts_with('@') {
            rules.push((selector, declarations));
        }
        rest = &rest[open + 1 + close + 1..];
    }
    rules
}

fn selector_matches(selector: &str, class: &str, name: &str) -> bool {
    selector.split(',').any(|part| {
        let part = part.trim();
        if part.is_empty() || part.starts_with('@') {
            return false;
        }
        let last = part
            .split(|ch: char| ch.is_whitespace() || ch == '>' || ch == '+' || ch == '~')
            .filter(|token| !token.is_empty())
            .last()
            .unwrap_or("");
        let last = last.split(':').next().unwrap_or(last);
        if last == "*" {
            return true;
        }
        let (type_selector, name_selector) = match last.split_once('#') {
            Some((type_selector, name_selector)) => (type_selector, Some(name_selector)),
            None => (last, None),
        };
        if let Some(name_selector) = name_selector {
            if name_selector != name {
                return false;
            }
        }
        if type_selector.is_empty() {
            return true;
        }
        type_selector == class || type_selector == "QWidget"
    })
}

fn apply_css_declarations(style: &mut Style, declarations: String) {
    for declaration in declarations.split(';') {
        let Some((property, value)) = declaration.split_once(':') else {
            continue;
        };
        let property = property.trim().to_lowercase();
        let value = value.trim().trim_end_matches("!important").trim();
        if value.is_empty() {
            continue;
        }
        match property.as_str() {
            "background" | "background-color" => {
                if let Some(color) = css_color(value) {
                    style.bg = Some(color);
                }
            }
            "color" => {
                if let Some(color) = css_color(value) {
                    style.fg = Some(color);
                }
            }
            "border" => {
                let trimmed = value.trim();
                if trimmed == "none" || trimmed == "0" {
                    style.border = None;
                } else if let Some(border) = css_border(trimmed) {
                    style.border = Some(border);
                }
            }
            "border-color" => {
                if let Some(color) = css_color(value) {
                    style.border = Some((color, style.border.map(|(_, w)| w).unwrap_or(1.0)));
                }
            }
            "border-width" => {
                if let Some(width) = css_px(value) {
                    style.border = Some((style.border.map(|(c, _)| c).unwrap_or(FORM_LINE), width));
                }
            }
            "border-style" => {
                if value.trim() == "none" {
                    style.border = None;
                }
            }
            "border-radius" => {
                if let Some(radius) = css_px(value) {
                    style.radius = Some(radius);
                }
            }
            "font-size" => {
                if let Some(size) = css_px(value) {
                    style.font_size = Some(size);
                }
            }
            "font-weight" => {
                if value == "bold" || value.parse::<u32>().map(|w| w >= 600).unwrap_or(false) {
                    style.bold = true;
                }
            }
            _ => {}
        }
    }
}

fn css_px(value: &str) -> Option<f32> {
    value
        .trim()
        .trim_end_matches("px")
        .trim()
        .parse::<f32>()
        .ok()
}

fn css_color(value: &str) -> Option<Color32> {
    let value = value.trim().to_lowercase();
    if let Some(hex) = value.strip_prefix('#') {
        return match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
                let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
                let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
                Some(Color32::from_rgb(r, g, b))
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                Some(Color32::from_rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                Some(Color32::from_rgb(r, g, b))
            }
            _ => None,
        };
    }
    if value.starts_with("rgb") {
        let inner = value.split_once('(')?.1.split_once(')')?.0;
        let parts: Vec<f32> = inner
            .split(',')
            .filter_map(|part| part.trim().parse::<f32>().ok())
            .collect();
        if parts.len() >= 3 {
            return Some(Color32::from_rgb(
                parts[0].clamp(0.0, 255.0) as u8,
                parts[1].clamp(0.0, 255.0) as u8,
                parts[2].clamp(0.0, 255.0) as u8,
            ));
        }
        return None;
    }
    let (r, g, b) = match value.as_str() {
        "gold" => (255, 215, 0),
        "gray" | "grey" => (128, 128, 128),
        "white" => (255, 255, 255),
        "black" => (0, 0, 0),
        "red" => (255, 0, 0),
        "green" => (0, 128, 0),
        "blue" => (0, 0, 255),
        "beige" => (245, 245, 220),
        "orange" => (255, 165, 0),
        "yellow" => (255, 255, 0),
        "silver" => (192, 192, 192),
        "lightgray" | "lightgrey" => (211, 211, 211),
        "darkgray" | "darkgrey" => (169, 169, 169),
        "transparent" => return Some(Color32::TRANSPARENT),
        _ => return None,
    };
    Some(Color32::from_rgb(r, g, b))
}

fn css_border(value: &str) -> Option<(Color32, f32)> {
    let mut width = 1.0;
    let mut color = FORM_LINE;
    for token in value.split_whitespace() {
        if let Some(parsed) = css_px(token) {
            width = parsed;
        } else if let Some(parsed) = css_color(token) {
            color = parsed;
        }
    }
    (width > 0.0).then_some((color, width))
}

fn styled_font(style: &Style, base: f32, scale: f32) -> FontId {
    let size = (style.font_size.unwrap_or(base) * scale).clamp(7.0, 24.0);
    if style.bold {
        theme::golos_medium(size)
    } else {
        FontId::proportional(size)
    }
}

fn readable(fg: Color32, bg: Color32) -> Color32 {
    let luminance = |color: Color32| {
        0.2126 * color.r() as f32 + 0.7152 * color.g() as f32 + 0.0722 * color.b() as f32
    };
    if (luminance(fg) - luminance(bg)).abs() < 80.0 {
        FORM_TEXT
    } else {
        fg
    }
}


pub fn render(
    ui: &mut egui::Ui,
    designer: &UiDesigner,
    selected: Option<&[usize]>,
    zoom: f32,
    pan: Vec2,
    preview: bool,
) -> RenderOutput {
    let canvas = ui.available_rect_before_wrap();
    let painter = ui.painter().clone();
    painter.rect_filled(canvas, 0, theme::BG);
    let painter = painter.with_clip_rect(canvas);
    let selected = if preview { None } else { selected };

    let form = &designer.form;
    let (form_w, form_h) = form_size(form);
    let fit = ((canvas.width() - 80.0) / form_w)
        .min((canvas.height() - 80.0) / form_h)
        .clamp(0.1, 2.0);
    let scale = if zoom > 0.0 { zoom } else { fit };
    let width = form_w * scale;
    let height = form_h * scale;
    let origin = Pos2::new(
        canvas.center().x + pan.x - width / 2.0,
        canvas.center().y + pan.y - height / 2.0,
    );
    let form_rect = Rect::from_min_size(origin, Vec2::new(width, height));
    let root_sheets: Vec<String> = form
        .props
        .get("styleSheet")
        .filter(|css| !css.trim().is_empty())
        .cloned()
        .into_iter()
        .collect();
    let form_style = resolve_style(form, &root_sheets, &Style::default());
    let form_bg = form_style.bg.unwrap_or(FORM_BG);
    let form_border = form_style
        .border
        .map(|(color, border_width)| Stroke::new((border_width * scale).max(0.5), color))
        .unwrap_or(Stroke::new(1.0, FORM_LINE));
    let form_radius = form_style
        .radius
        .map(|radius| CornerRadius::same((radius * scale).clamp(0.0, 24.0) as u8))
        .unwrap_or(CornerRadius::same(8));
    let form_fg = readable(form_style.fg.unwrap_or(FORM_TEXT), form_bg);

    if !preview {
        painter.text(
            Pos2::new(form_rect.left(), form_rect.top() - 14.0),
            Align2::LEFT_BOTTOM,
            &form.name,
            theme::mono(10.0),
            theme::SUB,
        );
        painter.text(
            Pos2::new(form_rect.right(), form_rect.top() - 14.0),
            Align2::RIGHT_BOTTOM,
            &form.class,
            theme::mono(10.0),
            theme::QUIET,
        );
    }

    painter.rect_filled(
        form_rect.translate(Vec2::new(0.0, 2.0)),
        form_radius,
        Color32::from_black_alpha(45),
    );
    painter.rect_filled(form_rect, form_radius, form_bg);
    painter.rect_stroke(form_rect, form_radius, form_border, StrokeKind::Inside);

    let is_dialog = form.class.contains("Dialog") || form.class.contains("Wizard");
    let content = if is_dialog {
        let title_height = (34.0 * scale).max(24.0);
        let title_rect = Rect::from_min_size(form_rect.min, Vec2::new(width, title_height));
        painter.line_segment(
            [
                Pos2::new(title_rect.left(), title_rect.bottom()),
                Pos2::new(title_rect.right(), title_rect.bottom()),
            ],
            Stroke::new(1.0, FORM_LINE),
        );
        let title = if form.text.is_empty() {
            if designer.class_name.is_empty() {
                form.name.clone()
            } else {
                designer.class_name.clone()
            }
        } else {
            form.text.clone()
        };
        painter.text(
            Pos2::new(title_rect.left() + 12.0 * scale, title_rect.center().y),
            Align2::LEFT_CENTER,
            title,
            styled_font(&form_style, 12.0, scale),
            form_fg,
        );
        Rect::from_min_max(
            Pos2::new(form_rect.left(), title_rect.bottom()),
            form_rect.max,
        )
    } else {
        form_rect
    };

    let mut hits = Vec::new();
    hits.push(Hit {
        rect: form_rect,
        path: form.path.clone(),
    });
    let inner = content.shrink(9.0 * scale);
    draw_children(
        &painter,
        form,
        inner,
        scale,
        selected,
        &mut hits,
        &form_style,
        &root_sheets,
    );
    RenderOutput {
        hits,
        origin,
        scale,
    }
}

fn draw_children(
    painter: &egui::Painter,
    node: &UiNode,
    rect: Rect,
    scale: f32,
    selected: Option<&[usize]>,
    hits: &mut Vec<Hit>,
    style: &Style,
    sheets: &[String],
) {
    let Some(layout) = node.layout else {
        for child in &node.children {
            if child.is_layout {
                draw_children(painter, child, rect, scale, selected, hits, style, sheets);
            } else {
                let child_rect = absolute_rect(child, rect, scale);
                draw_node(
                    painter, child, child_rect, scale, selected, hits, style, sheets,
                );
            }
        }
        return;
    };
    let rects = layout_rects(painter, layout, &node.children, rect, scale);
    for (child, child_rect) in rects {
        if child.is_layout {
            draw_children(
                painter, child, child_rect, scale, selected, hits, style, sheets,
            );
        } else {
            draw_node(
                painter, child, child_rect, scale, selected, hits, style, sheets,
            );
        }
    }
}

fn draw_node(
    painter: &egui::Painter,
    node: &UiNode,
    rect: Rect,
    scale: f32,
    selected: Option<&[usize]>,
    hits: &mut Vec<Hit>,
    inherited: &Style,
    sheets: &[String],
) {
    if node.is_layout {
        draw_children(
            painter, node, rect, scale, selected, hits, inherited, sheets,
        );
        return;
    }
    if node.class == "Spacer" {
        return;
    }
    let mut own_sheets = sheets.to_vec();
    if let Some(css) = node
        .props
        .get("styleSheet")
        .filter(|css| !css.trim().is_empty())
    {
        own_sheets.push(css.clone());
    }
    let style = resolve_style(node, &own_sheets, inherited);
    let field_bg = style.bg.unwrap_or(FORM_FIELD);
    let fg = readable(style.fg.unwrap_or(FORM_TEXT), field_bg);
    let font = styled_font(&style, 11.0, scale);
    let small = styled_font(&style, 9.0, scale);
    let stroke = style
        .border
        .map(|(color, width)| Stroke::new((width * scale).max(0.5), color))
        .unwrap_or(Stroke::new(1.0, FORM_LINE));
    let radius = style
        .radius
        .map(|radius| CornerRadius::same((radius * scale).clamp(0.0, 20.0) as u8))
        .unwrap_or(CornerRadius::same(3));
    hits.push(Hit {
        rect,
        path: node.path.clone(),
    });
    let outline_painter = painter;
    let painter = painter.with_clip_rect(rect);

    match node.class.as_str() {
        "QLabel" => {
            painter.text(
                Pos2::new(rect.left() + 4.0 * scale, rect.center().y),
                Align2::LEFT_CENTER,
                display_text(node),
                font,
                fg,
            );
        }
        "QPushButton" | "QToolButton" => {
            painter.rect_filled(rect, radius, field_bg);
            painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                display_text(node),
                font,
                fg,
            );
        }
        "QLineEdit" | "QSpinBox" => {
            painter.rect_filled(rect, radius, field_bg);
            painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
            let text = if node.text.is_empty() {
                node.props
                    .get("placeholderText")
                    .map(String::as_str)
                    .unwrap_or("")
            } else {
                &node.text
            };
            painter.text(
                Pos2::new(rect.left() + 6.0 * scale, rect.center().y),
                Align2::LEFT_CENTER,
                text,
                font,
                if node.text.is_empty() { FORM_MUTED } else { fg },
            );
            if node.class == "QSpinBox" {
                let cx = rect.right() - 7.0 * scale;
                let cy = rect.center().y;
                painter.line_segment(
                    [Pos2::new(cx, cy - 5.0), Pos2::new(cx, cy + 5.0)],
                    Stroke::new(1.0, FORM_MUTED),
                );
            }
        }
        "QComboBox" => {
            painter.rect_filled(rect, radius, field_bg);
            painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
            painter.text(
                Pos2::new(rect.left() + 6.0 * scale, rect.center().y),
                Align2::LEFT_CENTER,
                display_text(node),
                font,
                fg,
            );
            let cx = rect.right() - 8.0 * scale;
            let cy = rect.center().y;
            painter.line_segment(
                [Pos2::new(cx - 3.0, cy - 1.5), Pos2::new(cx, cy + 1.5)],
                Stroke::new(1.0, FORM_MUTED),
            );
            painter.line_segment(
                [Pos2::new(cx, cy + 1.5), Pos2::new(cx + 3.0, cy - 1.5)],
                Stroke::new(1.0, FORM_MUTED),
            );
        }
        "QCheckBox" => {
            let box_size = 11.0 * scale;
            let box_rect = Rect::from_center_size(
                Pos2::new(rect.left() + box_size / 2.0, rect.center().y),
                Vec2::splat(box_size),
            );
            painter.rect_filled(box_rect, CornerRadius::same(2), field_bg);
            painter.rect_stroke(box_rect, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.text(
                Pos2::new(box_rect.right() + 6.0 * scale, rect.center().y),
                Align2::LEFT_CENTER,
                display_text(node),
                font,
                fg,
            );
        }
        "QRadioButton" => {
            let radius = 5.0 * scale;
            let center = Pos2::new(rect.left() + radius, rect.center().y);
            painter.circle_stroke(center, radius, Stroke::new(1.0, FORM_MUTED));
            painter.text(
                Pos2::new(center.x + radius + 6.0 * scale, rect.center().y),
                Align2::LEFT_CENTER,
                display_text(node),
                font,
                fg,
            );
        }
        "QTextEdit" | "QPlainTextEdit" => {
            painter.rect_filled(rect, radius, field_bg);
            painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
            painter.text(
                Pos2::new(rect.left() + 6.0 * scale, rect.top() + 6.0 * scale),
                Align2::LEFT_TOP,
                display_text(node),
                font,
                FORM_MUTED,
            );
        }
        "QProgressBar" => {
            painter.rect_filled(rect, radius, field_bg);
            painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
            let padding = 2.0 * scale;
            let fill = Rect::from_min_size(
                rect.min + Vec2::splat(padding),
                Vec2::new(
                    ((rect.width() - padding * 2.0) * 0.6).max(1.0),
                    (rect.height() - padding * 2.0).max(1.0),
                ),
            );
            painter.rect_filled(fill, radius, theme::GREEN);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "60%",
                font,
                fg,
            );
        }
        "QSlider" => {
            let y = rect.center().y;
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 6.0 * scale, y),
                    Pos2::new(rect.right() - 6.0 * scale, y),
                ],
                Stroke::new(2.0 * scale, stroke.color),
            );
            let x = rect.left() + rect.width() * 0.55;
            painter.circle_filled(Pos2::new(x, y), 6.0 * scale, field_bg);
            painter.circle_stroke(Pos2::new(x, y), 6.0 * scale, stroke);
        }
        "QTableWidget" => {
            painter.rect_filled(rect, radius, field_bg);
            painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
            let header_height = 20.0 * scale;
            painter.rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(rect.width(), header_height)),
                radius,
                FORM_BG,
            );
            let columns = 3.0;
            let rows = 3.0;
            for column in 1..columns as usize {
                let x = rect.left() + rect.width() * column as f32 / columns;
                painter.line_segment(
                    [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                    Stroke::new(1.0, FORM_LINE),
                );
            }
            for row in 1..=rows as usize {
                let y = rect.top()
                    + header_height
                    + (rect.height() - header_height) * row as f32 / (rows + 1.0);
                painter.line_segment(
                    [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                    Stroke::new(1.0, FORM_LINE),
                );
            }
        }
        "QGroupBox" => {
            painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
            painter.text(
                Pos2::new(rect.left() + 10.0 * scale, rect.top() + 2.0 * scale),
                Align2::LEFT_CENTER,
                display_text(node),
                small,
                fg,
            );
            let inner = Rect::from_min_max(
                Pos2::new(rect.left() + 8.0 * scale, rect.top() + 16.0 * scale),
                rect.max - Vec2::new(8.0, 8.0) * scale,
            );
            draw_children(&painter, node, inner, scale, selected, hits, &style, &own_sheets);
        }
        "QFrame" => {
            painter.rect_stroke(rect, CornerRadius::ZERO, stroke, StrokeKind::Inside);
        }
        "QTabWidget" => {
            let tab_height = 26.0 * scale;
            let current = node
                .props
                .get("currentIndex")
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            let mut x = rect.left();
            let pages: Vec<&UiNode> = node.children.iter().filter(|c| !c.is_layout).collect();
            for (index, page) in pages.iter().enumerate() {
                let label = if page.text.is_empty() {
                    page.name.clone()
                } else {
                    page.text.clone()
                };
                let tab_w = (label.chars().count() as f32 * 7.0 + 18.0) * scale;
                let tab = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(tab_w, tab_height));
                painter.rect_filled(
                    tab,
                    radius,
                    if index == current { field_bg } else { FORM_BG },
                );
                painter.rect_stroke(tab, radius, stroke, StrokeKind::Inside);
                painter.text(
                    tab.center(),
                    Align2::CENTER_CENTER,
                    label,
                    small.clone(),
                    fg,
                );
                x += tab_w + 2.0 * scale;
            }
            let content = Rect::from_min_max(
                Pos2::new(rect.left(), rect.top() + tab_height),
                rect.max,
            );
            painter.rect_filled(content, radius, field_bg);
            painter.rect_stroke(content, radius, stroke, StrokeKind::Inside);
            if let Some(page) = pages.get(current).or_else(|| pages.first()) {
                draw_children(&painter, page, content.shrink(6.0 * scale), scale, selected, hits, &style, &own_sheets);
            }
        }
        _ => {
            if node.children.is_empty() {
                if !node.class.is_empty() {
                    painter.rect_stroke(rect, radius, Stroke::new(1.0, FORM_MUTED), StrokeKind::Inside);
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        &node.class,
                        small,
                        FORM_MUTED,
                    );
                }
            } else {
                draw_children(&painter, node, rect.shrink(4.0 * scale), scale, selected, hits, &style, &own_sheets);
            }
        }
    }

    if selected == Some(node.path.as_slice()) {
        outline_painter.rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(2),
            Stroke::new(2.0, theme::AMBER),
            StrokeKind::Outside,
        );
    }
}

fn absolute_rect(child: &UiNode, parent: Rect, scale: f32) -> Rect {
    if let Some((x, y, width, height)) = child.geometry {
        Rect::from_min_size(
            Pos2::new(
                parent.left() + x as f32 * scale,
                parent.top() + y as f32 * scale,
            ),
            Vec2::new(width as f32 * scale, height as f32 * scale),
        )
    } else {
        let height = 28.0 * scale;
        Rect::from_min_size(
            Pos2::new(parent.left(), parent.top()),
            Vec2::new(parent.width(), height),
        )
    }
}

fn layout_rects<'a>(
    painter: &egui::Painter,
    layout: LayoutKind,
    children: &'a [UiNode],
    rect: Rect,
    scale: f32,
) -> Vec<(&'a UiNode, Rect)> {
    let spacing = 6.0 * scale;
    let mut out = Vec::new();
    let visible: Vec<&UiNode> = children
        .iter()
        .filter(|child| !child.is_layout || !child.children.is_empty())
        .collect();
    if visible.is_empty() {
        return out;
    }
    match layout {
        LayoutKind::VBox | LayoutKind::Other => {
            let heights: Vec<f32> = visible
                .iter()
                .map(|child| preferred_size(child, painter, scale).1)
                .collect();
            let total: f32 = heights.iter().sum::<f32>() + spacing * (visible.len() - 1) as f32;
            let factor = if total > rect.height() && total > 0.0 {
                rect.height() / total
            } else {
                1.0
            };
            let mut y = rect.top();
            for (child, height) in visible.iter().zip(heights) {
                let h = height * factor;
                out.push((
                    *child,
                    Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), h)),
                ));
                y += h + spacing * factor;
            }
        }
        LayoutKind::HBox => {
            let widths: Vec<f32> = visible
                .iter()
                .map(|child| preferred_size(child, painter, scale).0)
                .collect();
            let total: f32 = widths.iter().sum::<f32>() + spacing * (visible.len() - 1) as f32;
            let factor = if total > rect.width() && total > 0.0 {
                rect.width() / total
            } else {
                1.0
            };
            let mut x = rect.left();
            for (child, width) in visible.iter().zip(widths) {
                let w = width * factor;
                out.push((
                    *child,
                    Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w, rect.height())),
                ));
                x += w + spacing * factor;
            }
        }
        LayoutKind::Grid => {
            let cols = visible
                .iter()
                .filter_map(|child| child.grid_pos.map(|(_, col)| col))
                .max()
                .unwrap_or(0)
                .max(0) as usize
                + 1;
            let rows = visible
                .iter()
                .filter_map(|child| child.grid_pos.map(|(row, _)| row))
                .max()
                .unwrap_or(0)
                .max(0) as usize
                + 1;
            let cell_w = (rect.width() - spacing * (cols as f32 - 1.0)) / cols as f32;
            let cell_h = (rect.height() - spacing * (rows as f32 - 1.0)) / rows as f32;
            for (index, child) in visible.iter().enumerate() {
                let (row, col) = child
                    .grid_pos
                    .unwrap_or((index as i32 / cols as i32, index as i32 % cols as i32));
                let x = rect.left() + col as f32 * (cell_w + spacing);
                let y = rect.top() + row as f32 * (cell_h + spacing);
                out.push((
                    *child,
                    Rect::from_min_size(
                        Pos2::new(x, y),
                        Vec2::new(cell_w.max(8.0), cell_h.max(8.0)),
                    ),
                ));
            }
        }
        LayoutKind::Form => {
            let label_w = rect.width() * 0.35;
            let field_w = rect.width() - label_w - spacing;
            for (index, child) in visible.iter().enumerate() {
                let (row, label) = (index / 2, index % 2 == 0);
                let h = preferred_size(child, painter, scale).1;
                let x = if label {
                    rect.left()
                } else {
                    rect.left() + label_w + spacing
                };
                let w = if label { label_w } else { field_w };
                let y = rect.top() + row as f32 * (h + spacing);
                out.push((
                    *child,
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w.max(8.0), h)),
                ));
            }
        }
    }
    out
}

fn preferred_size(node: &UiNode, painter: &egui::Painter, scale: f32) -> (f32, f32) {
    let text_w = |text: &str, size: f32| -> f32 {
        painter
            .layout_no_wrap(
                text.to_owned(),
                FontId::proportional((size * scale).clamp(8.0, 12.0)),
                FORM_TEXT,
            )
            .size()
            .x
    };
    let (mut width, mut height) = match node.class.as_str() {
        "QLabel" => (text_w(&display_text(node), 11.0) + 8.0 * scale, 20.0 * scale),
        "Spacer" => node
            .geometry
            .map(|(_, _, width, height)| {
                (width as f32 * scale, height as f32 * scale)
            })
            .unwrap_or((20.0 * scale, 20.0 * scale)),
        "QPushButton" => (
            text_w(&display_text(node), 11.0) + 28.0 * scale,
            30.0 * scale,
        ),
        "QLineEdit" | "QComboBox" | "QSpinBox" => (140.0 * scale, 28.0 * scale),
        "QCheckBox" | "QRadioButton" => (
            text_w(&display_text(node), 11.0) + 26.0 * scale,
            20.0 * scale,
        ),
        "QTextEdit" | "QPlainTextEdit" => (170.0 * scale, 80.0 * scale),
        "QToolButton" => (
            text_w(&display_text(node), 11.0) + 24.0 * scale,
            28.0 * scale,
        ),
        "QProgressBar" => (160.0 * scale, 20.0 * scale),
        "QSlider" => (160.0 * scale, 24.0 * scale),
        "QTableWidget" => (280.0 * scale, 160.0 * scale),
        "QGroupBox" => {
            let inner = preferred_container(node, painter, scale);
            (inner.0.max(180.0 * scale), inner.1.max(90.0 * scale))
        }
        "QTabWidget" => (300.0 * scale, 180.0 * scale),
        "QFrame" => (140.0 * scale, 60.0 * scale),
        _ => {
            if node.is_layout || node.layout.is_some() || !node.children.is_empty() {
                preferred_container(node, painter, scale)
            } else {
                (120.0 * scale, 40.0 * scale)
            }
        }
    };
    if let Some((hint_w, hint_h)) = node.props.get("sizeHint").and_then(|value| parse_size(value)) {
        width = hint_w as f32 * scale;
        height = hint_h as f32 * scale;
    }
    if let Some((min_w, min_h)) = node
        .props
        .get("minimumSize")
        .and_then(|value| parse_size(value))
    {
        width = width.max(min_w as f32 * scale);
        height = height.max(min_h as f32 * scale);
    }
    (width, height)
}

fn preferred_container(node: &UiNode, painter: &egui::Painter, scale: f32) -> (f32, f32) {
    let spacing = 6.0 * scale;
    let margin = 18.0 * scale;
    let sizes: Vec<(f32, f32)> = node
        .children
        .iter()
        .map(|child| preferred_size(child, painter, scale))
        .collect();
    if sizes.is_empty() {
        return (120.0 * scale, 60.0 * scale);
    }
    match node.layout.unwrap_or(LayoutKind::VBox) {
        LayoutKind::HBox => (
            sizes.iter().map(|(w, _)| *w).sum::<f32>() + spacing * (sizes.len() - 1) as f32 + margin,
            sizes.iter().map(|(_, h)| *h).fold(0.0, f32::max) + margin,
        ),
        LayoutKind::Grid => {
            let cols = node
                .children
                .iter()
                .filter_map(|child| child.grid_pos.map(|(_, col)| col))
                .max()
                .unwrap_or(0)
                .max(0) as usize
                + 1;
            let rows = ((node.children.len() + cols - 1) / cols).max(1);
            (
                sizes.iter().map(|(w, _)| *w).fold(0.0, f32::max) * cols as f32
                    + spacing * (cols as f32 - 1.0)
                    + margin,
                sizes.iter().map(|(_, h)| *h).fold(0.0, f32::max) * rows as f32
                    + spacing * (rows as f32 - 1.0)
                    + margin,
            )
        }
        _ => (
            sizes.iter().map(|(w, _)| *w).fold(0.0, f32::max) + margin,
            sizes.iter().map(|(_, h)| *h).sum::<f32>()
                + spacing * (sizes.len() - 1) as f32
                + margin,
        ),
    }
}

fn form_size(form: &UiNode) -> (f32, f32) {
    form.geometry
        .map(|(_, _, width, height)| (width as f32, height as f32))
        .unwrap_or((500.0, 360.0))
}

fn display_text(node: &UiNode) -> String {
    if !node.text.is_empty() {
        return node.text.clone();
    }
    if let Some(text) = node.props.get("text") {
        if !text.is_empty() {
            return text.clone();
        }
    }
    if let Some(text) = node.props.get("windowTitle") {
        if !text.is_empty() {
            return text.clone();
        }
    }
    if let Some(text) = node.props.get("title") {
        if !text.is_empty() {
            return text.clone();
        }
    }
    node.name.clone()
}

pub fn widget_paths(designer: &UiDesigner) -> Vec<(Vec<usize>, String, String, usize)> {
    fn walk(node: &UiNode, depth: usize, out: &mut Vec<(Vec<usize>, String, String, usize)>) {
        if !node.is_layout && node.class != "Spacer" {
            out.push((node.path.clone(), node.name.clone(), node.class.clone(), depth));
        }
        for child in &node.children {
            walk(child, if node.is_layout { depth } else { depth + 1 }, out);
        }
    }
    let mut out = Vec::new();
    walk(&designer.form, 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ui version="4.0">
 <class>ConnectionDialog</class>
 <widget class="QDialog" name="connectionDialog">
  <property name="geometry">
   <rect><x>0</x><y>0</y><width>420</width><height>260</height></rect>
  </property>
  <property name="windowTitle"><string>Подключение приёмника</string></property>
  <layout class="QVBoxLayout" name="verticalLayout">
   <item>
    <widget class="QComboBox" name="portCombo"/>
   </item>
   <item>
    <widget class="QPushButton" name="connectButton">
     <property name="text"><string>Подключить</string></property>
    </widget>
   </item>
  </layout>
 </widget>
</ui>"#;

    #[test]
    fn parses_form_and_widgets() {
        let designer = UiDesigner::parse(PathBuf::from("test.ui"), SAMPLE.to_owned()).unwrap();
        assert_eq!(designer.class_name, "ConnectionDialog");
        assert_eq!(designer.form.name, "connectionDialog");
        assert_eq!(designer.form.class, "QDialog");
        assert_eq!(designer.form.children.len(), 2);
        let widgets = widget_paths(&designer);
        assert!(widgets.iter().any(|(_, name, _, _)| name == "portCombo"));
        assert!(widgets.iter().any(|(_, name, _, _)| name == "connectButton"));
    }

    #[test]
    fn set_property_and_serialize() {
        let mut designer =
            UiDesigner::parse(PathBuf::from("test.ui"), SAMPLE.to_owned()).unwrap();
        let path = designer.form.path.clone();
        assert!(set_property(
            &mut designer.root,
            &path,
            "windowTitle",
            "Новое окно"
        ));
        let out = designer.serialize();
        assert!(out.contains("Новое окно"));
    }

    #[test]
    fn add_and_delete_widget() {
        let mut designer =
            UiDesigner::parse(PathBuf::from("test.ui"), SAMPLE.to_owned()).unwrap();
        let root_path = designer.form.path.clone();
        let layout_path = designer.form.layout_path.clone().unwrap();
        let path = add_widget(
            &mut designer.root,
            &root_path,
            Some(&layout_path),
            WidgetKind::LineEdit,
            None,
        )
        .unwrap();
        let out = designer.serialize();
        assert!(out.contains("QLineEdit"));
        assert!(delete_widget(&mut designer.root, &path));
        let out = designer.serialize();
        assert!(!out.contains("QLineEdit"));
    }

    #[test]
    fn duplicates_widget() {
        let mut designer =
            UiDesigner::parse(PathBuf::from("test.ui"), SAMPLE.to_owned()).unwrap();
        let path = widget_paths(&designer)
            .into_iter()
            .find(|(_, name, _, _)| name == "connectButton")
            .map(|(path, _, _, _)| path)
            .unwrap();
        let new_path = duplicate_widget(&mut designer.root, &path).unwrap();
        let out = designer.serialize();
        assert!(out.contains("pushButton1"));
        assert_ne!(new_path, path);
    }

    #[test]
    fn css_solid_color_border_and_font() {
        let mut style = Style::default();
        apply_css_declarations(
            &mut style,
            "background-color: gold; color: #112233; border: 2px solid beige; border-radius: 10px; font-weight: bold;"
                .to_owned(),
        );
        assert_eq!(style.bg, Some(Color32::from_rgb(255, 215, 0)));
        assert_eq!(style.fg, Some(Color32::from_rgb(0x11, 0x22, 0x33)));
        assert_eq!(style.border, Some((Color32::from_rgb(245, 245, 220), 2.0)));
        assert_eq!(style.radius, Some(10.0));
        assert!(style.bold);
    }

    #[test]
    fn selector_matches_name_and_class() {
        assert!(selector_matches(
            "QPushButton#connectButton",
            "QPushButton",
            "connectButton"
        ));
        assert!(selector_matches("#connectButton", "QPushButton", "connectButton"));
        assert!(selector_matches("QPushButton", "QPushButton", "other"));
        assert!(selector_matches("QWidget", "QPushButton", "other"));
        assert!(!selector_matches(
            "QPushButton#connectButton",
            "QPushButton",
            "other"
        ));
    }

    #[test]
    fn layout_widgets_are_managed() {
        let designer =
            UiDesigner::parse(PathBuf::from("test.ui"), SAMPLE.to_owned()).unwrap();
        let path = widget_paths(&designer)
            .into_iter()
            .find(|(_, name, _, _)| name == "connectButton")
            .map(|(path, _, _, _)| path)
            .unwrap();
        assert!(designer.form.find(&path).unwrap().layout_managed);
        assert!(!designer.form.layout_managed);
    }

    #[test]
    fn switches_and_breaks_layout() {
        let mut designer =
            UiDesigner::parse(PathBuf::from("test.ui"), SAMPLE.to_owned()).unwrap();
        let root = designer.form.path.clone();
        assert!(set_layout(&mut designer.root, &root, Some(LayoutKind::Grid)));
        assert!(designer.serialize().contains("QGridLayout"));
        assert!(set_layout(&mut designer.root, &root, None));
        let out = designer.serialize();
        assert!(!out.contains("<layout"));
        assert!(out.contains("geometry"));
    }

    #[test]
    fn parses_spacer_size() {
        const SPACER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ui version="4.0">
 <class>Form</class>
 <widget class="QWidget" name="form">
  <layout class="QVBoxLayout" name="verticalLayout">
   <item>
    <spacer>
     <property name="sizeHint">
      <size><width>40</width><height>20</height></size>
     </property>
    </spacer>
   </item>
   <item><widget class="QPushButton" name="button"/></item>
  </layout>
 </widget>
</ui>"#;
        let designer =
            UiDesigner::parse(PathBuf::from("test.ui"), SPACER.to_owned()).unwrap();
        let spacer = designer
            .form
            .children
            .iter()
            .find(|node| node.class == "Spacer")
            .unwrap();
        assert_eq!(spacer.geometry, Some((0, 0, 40, 20)));
        assert!(!widget_paths(&designer)
            .iter()
            .any(|(_, _, class, _)| class == "Spacer"));
    }

    #[test]
    fn tab_widget_gets_pages() {
        let mut designer =
            UiDesigner::parse(PathBuf::from("test.ui"), SAMPLE.to_owned()).unwrap();
        let root = designer.form.path.clone();
        let layout = designer.form.layout_path.clone().unwrap();
        add_widget(
            &mut designer.root,
            &root,
            Some(&layout),
            WidgetKind::TabWidget,
            None,
        )
        .unwrap();
        let out = designer.serialize();
        assert!(out.contains("QTabWidget"));
        assert!(out.contains("Page1"));
        assert!(out.contains("Tab 1"));
    }

    #[test]
    fn adds_tab_page() {
        let mut designer =
            UiDesigner::parse(PathBuf::from("test.ui"), SAMPLE.to_owned()).unwrap();
        let root = designer.form.path.clone();
        let layout = designer.form.layout_path.clone().unwrap();
        let tab = add_widget(
            &mut designer.root,
            &root,
            Some(&layout),
            WidgetKind::TabWidget,
            None,
        )
        .unwrap();
        add_tab_page(&mut designer.root, &tab).unwrap();
        let out = designer.serialize();
        assert!(out.contains("Page3"));
        assert!(out.contains("Tab 3"));
    }

    #[test]
    fn moves_widget_z_order() {
        const ABS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ui version="4.0">
 <class>Form</class>
 <widget class="QWidget" name="form">
  <widget class="QLabel" name="a">
   <property name="geometry"><rect><x>0</x><y>0</y><width>10</width><height>10</height></rect></property>
  </widget>
  <widget class="QLabel" name="b">
   <property name="geometry"><rect><x>0</x><y>0</y><width>10</width><height>10</height></rect></property>
  </widget>
 </widget>
</ui>"#;
        let mut designer =
            UiDesigner::parse(PathBuf::from("test.ui"), ABS.to_owned()).unwrap();
        let a = designer.form.children[0].path.clone();
        let b = designer.form.children[1].path.clone();
        let moved = move_widget(&mut designer.root, &a, 1).unwrap();
        assert_eq!(moved, b);
        let out = designer.serialize();
        assert!(out.find("name=\"b\"").unwrap() < out.find("name=\"a\"").unwrap());
        assert!(move_widget(&mut designer.root, &moved, -1).is_some());
        assert!(move_widget(&mut designer.root, &a, -1).is_none());
    }
}
