use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, UiBuilder,
    Vec2,
};

use crate::app::{DesignerGesture, DesignerView, FrameApp};
use crate::debug::{DebugState, DebugStep};
use crate::designer::{self, LayoutKind};
use crate::editor;
use crate::model::{FileKind, Mode};
use crate::project::{FileNode, Project};
use crate::theme::*;

pub fn show(app: &mut FrameApp, ui: &mut egui::Ui) {
    match app.mode {
        Mode::Cpp => cpp_body(app, ui),
        Mode::Qml => qml_body(app, ui),
        Mode::Widgets => widgets_body(ui, app),
    }
}

fn empty_state(ui: &mut egui::Ui, text: &str) {
    let r = ui.available_rect_before_wrap();
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        golos_medium(13.0),
        QUIET,
    );
}

fn cpp_body(app: &mut FrameApp, ui: &mut egui::Ui) {
    let index = app.active_doc;
    let diagnostics = app
        .documents
        .get(index)
        .map(|doc| app.diagnostics_for(&doc.path))
        .unwrap_or_default();
    let breakpoints = app
        .documents
        .get(index)
        .map(|doc| app.breakpoints_for(&doc.path))
        .unwrap_or_default();
    let find_ranges: Vec<(usize, usize)> = if app.find_open {
        app.find_matches.iter().map(|m| (m.start, m.end)).collect()
    } else {
        Vec::new()
    };
    let find_current = if app.find_open {
        Some(app.find_index)
    } else {
        None
    };
    let focus_goto = !app.find_open;
    let Some(doc) = app.documents.get_mut(index) else {
        empty_state(ui, "Нет открытых файлов");
        return;
    };
    let lang = doc.kind.lang();
    let breakable = matches!(doc.kind, FileKind::Cpp | FileKind::Header);
    let goto = doc
        .goto_line
        .map(|line| (line, doc.goto_column.unwrap_or(1)));
    let output = editor::code_editor(
        ui,
        &mut doc.text,
        lang,
        &mut doc.caret_line,
        &diagnostics,
        &breakpoints,
        goto,
        &find_ranges,
        find_current,
        focus_goto,
    );
    doc.caret_line = output.caret.0;
    doc.caret_column = output.caret.1;
    doc.goto_line = None;
    doc.goto_column = None;
    let path = doc.path.clone();
    let changed = output.changed;
    if changed {
        doc.dirty = true;
    }
    if changed && app.find_open {
        // Keep highlights and replace ranges in sync with typed text.
        app.refresh_matches();
    }
    app.set_editor_caret(output.caret_index, output.caret_screen);
    if changed {
        app.close_completion();
    }
    if breakable {
        if let Some(line) = output.gutter_line {
            app.toggle_breakpoint(line);
        }
    }
    app.update_hover(&path, output.pointer);
}

fn qml_body(app: &mut FrameApp, ui: &mut egui::Ui) {
    if app.preview_expanded {
        qml_preview(ui, app);
        return;
    }
    let index = app.active_doc;
    let show_preview = app.preview_visible;
    let area = ui.available_rect_before_wrap();
    let left = if show_preview {
        Rect::from_min_size(
            area.min,
            Vec2::new((area.width() * 0.55).max(320.0), area.height()),
        )
    } else {
        area
    };
    let right = Rect::from_min_size(
        Pos2::new(left.right() + 1.0, area.top()),
        Vec2::new(
            (area.right() - left.right() - 1.0).max(160.0),
            area.height(),
        ),
    );
    if show_preview {
        ui.painter().line_segment(
            [left.right_top(), left.right_bottom()],
            Stroke::new(1.0, LINE),
        );
    }
    let focus_goto = !app.find_open;
    let find_ranges: Vec<(usize, usize)> = if app.find_open {
        app.find_matches.iter().map(|m| (m.start, m.end)).collect()
    } else {
        Vec::new()
    };
    let find_current = if app.find_open {
        Some(app.find_index)
    } else {
        None
    };
    let mut edited = false;
    {
        let Some(doc) = app.documents.get_mut(index) else {
            empty_state(ui, "Нет открытых файлов");
            return;
        };
        let lang = doc.kind.lang();
        let path = doc.path.clone();
        ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
            let goto = doc
                .goto_line
                .map(|line| (line, doc.goto_column.unwrap_or(1)));
            let output = editor::code_editor(
                ui,
                &mut doc.text,
                lang,
                &mut doc.caret_line,
                &[],
                &[],
                goto,
                &find_ranges,
                find_current,
                focus_goto,
            );
            doc.caret_line = output.caret.0;
            doc.caret_column = output.caret.1;
            doc.goto_line = None;
            doc.goto_column = None;
            if output.changed {
                doc.dirty = true;
            }
            edited = output.changed;
        });
        if edited && app.find_open {
            // Keep highlights and replace ranges in sync with typed text.
            app.refresh_matches();
        }
        app.update_hover(&path, None);
    }
    if show_preview {
        ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
            qml_preview(ui, app);
        });
    }
}

fn qml_preview(ui: &mut egui::Ui, app: &mut FrameApp) {
    let r = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(r, 0, BG);

    let running = app.is_preview_running();
    let expanded = app.preview_expanded;
    let embedded = app.has_preview_embed();
    let active = app.documents.get(app.active_doc).map(|doc| {
        let rel = app
            .project
            .as_ref()
            .map(|project| project.relative(&doc.path))
            .unwrap_or_else(|| doc.path.display().to_string());
        (
            doc.title.clone(),
            doc.kind == FileKind::Qml || doc.kind == FileKind::Js,
            rel,
        )
    });

    let header = Rect::from_min_size(r.min, Vec2::new(r.width(), 40.0));
    p.rect_filled(header, 0, TOP);
    p.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, LINE),
    );
    p.circle_filled(
        Pos2::new(r.left() + 15.0, header.center().y),
        2.5,
        if running { GREEN } else { QUIET },
    );
    p.text(
        Pos2::new(r.left() + 26.0, header.center().y),
        Align2::LEFT_CENTER,
        "Предпросмотр",
        golos_medium(13.0),
        SUB,
    );

    let mut toggle_expand = false;
    let mut stop = false;
    if running {
        let stop_rect = Rect::from_min_size(
            Pos2::new(r.right() - 12.0 - 46.0, header.center().y - 12.0),
            Vec2::new(46.0, 24.0),
        );
        let toggle_rect = Rect::from_min_size(
            Pos2::new(stop_rect.left() - 8.0 - 74.0, header.center().y - 12.0),
            Vec2::new(74.0, 24.0),
        );
        let stop_resp = ui.interact(
            stop_rect,
            ui.scope_id().with("preview-stop"),
            Sense::click(),
        );
        let toggle_resp = ui.interact(
            toggle_rect,
            ui.scope_id().with("preview-expand"),
            Sense::click(),
        );
        if stop_resp.hovered() || toggle_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        p.text(
            stop_rect.center(),
            Align2::CENTER_CENTER,
            "Стоп",
            golos_medium(12.0),
            if stop_resp.hovered() { ERROR } else { QUIET },
        );
        p.text(
            toggle_rect.center(),
            Align2::CENTER_CENTER,
            if expanded { "Свернуть" } else { "Развернуть" },
            golos_medium(12.0),
            if toggle_resp.hovered() { TEXT } else { QUIET },
        );
        if stop_resp.clicked() {
            stop = true;
        }
        if toggle_resp.clicked() {
            toggle_expand = true;
        }
    } else {
        p.text(
            Pos2::new(r.right() - 12.0, header.center().y),
            Align2::RIGHT_CENTER,
            "внешнее окно",
            mono(11.0),
            QUIET,
        );
    }

    let footer = Rect::from_min_size(
        Pos2::new(r.left(), r.bottom() - 36.0),
        Vec2::new(r.width(), 36.0),
    );
    p.rect_filled(footer, 0, TOP);
    p.line_segment(
        [footer.left_top(), footer.right_top()],
        Stroke::new(1.0, LINE),
    );
    p.text(
        Pos2::new(r.left() + 12.0, footer.center().y),
        Align2::LEFT_CENTER,
        "QML-предпросмотр",
        mono(11.0),
        QUIET,
    );
    p.text(
        Pos2::new(r.right() - 12.0, footer.center().y),
        Align2::RIGHT_CENTER,
        if embedded {
            "встроено в панель"
        } else {
            "qmlpreview / qml"
        },
        mono(11.0),
        QUIET,
    );

    let body = Rect::from_min_max(
        Pos2::new(r.left(), header.bottom() + 1.0),
        Pos2::new(r.right(), footer.top() - 1.0),
    );
    app.preview_rect = Some(body);

    if toggle_expand {
        app.preview_expanded = !app.preview_expanded;
    }
    if stop {
        app.stop_preview();
    }

    if expanded && running {
        // The native preview window covers this area; the text is a fallback
        // for the first frames before the window is embedded.
        if !embedded {
            ui.painter().text(
                body.center(),
                Align2::CENTER_CENTER,
                "Встраиваю окно предпросмотра…",
                golos_medium(12.0),
                QUIET,
            );
        }
        return;
    }

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(body.shrink2(Vec2::new(24.0, 20.0)))
            .layout(egui::Layout::top_down(egui::Align::Center)),
        |ui| {
            ui.add_space(36.0);
            if running {
                ui.label(
                    egui::RichText::new("Предпросмотр запущен")
                        .font(golos_medium(15.0))
                        .color(TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(if embedded {
                        "Окно встроено в панель"
                    } else {
                        "Окно открыто отдельно"
                    })
                    .font(golos_medium(11.0))
                    .color(QUIET),
                );
                ui.add_space(16.0);
                let expand = ui.add_sized(
                    [200.0, 34.0],
                    egui::Button::new(
                        egui::RichText::new("Развернуть предпросмотр")
                            .font(golos_medium(12.0))
                            .color(BLACK),
                    )
                    .fill(WHITE),
                );
                if expand.clicked() {
                    app.preview_expanded = true;
                }
                ui.add_space(8.0);
                let stop = ui.add_sized(
                    [200.0, 34.0],
                    egui::Button::new(
                        egui::RichText::new("Остановить")
                            .font(golos_medium(12.0))
                            .color(ERROR),
                    )
                    .fill(FIELD)
                    .stroke(Stroke::new(1.0, LINE)),
                );
                if stop.clicked() {
                    app.stop_preview();
                }
            } else {
                ui.label(
                    egui::RichText::new("QML-предпросмотр")
                        .font(golos_medium(15.0))
                        .color(TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Откроется отдельное окно. Ошибки и qDebug — в консоли.")
                        .font(golos_medium(11.0))
                        .color(QUIET),
                );
                ui.add_space(18.0);
                let project_btn = ui.add_sized(
                    [240.0, 36.0],
                    egui::Button::new(
                        egui::RichText::new("Предпросмотр проекта")
                            .font(golos_medium(12.0))
                            .color(BLACK),
                    )
                    .fill(WHITE),
                );
                if project_btn.clicked() {
                    app.start_preview_project();
                }
                ui.add_space(8.0);
                let is_qml = active
                    .as_ref()
                    .map(|(_, is_qml, _)| *is_qml)
                    .unwrap_or(false);
                let file_btn = ui
                    .add_enabled_ui(is_qml, |ui| {
                        ui.add_sized(
                            [240.0, 34.0],
                            egui::Button::new(
                                egui::RichText::new("Текущий QML-файл")
                                    .font(golos_medium(12.0))
                                    .color(if is_qml { TEXT } else { QUIET }),
                            )
                            .fill(FIELD)
                            .stroke(Stroke::new(1.0, LINE)),
                        )
                    })
                    .inner;
                if file_btn.clicked() {
                    app.start_preview_file();
                }
                if let Some((_, _, rel)) = &active {
                    ui.add_space(14.0);
                    ui.label(
                        egui::RichText::new(shorten(rel, 46))
                            .font(mono(11.0))
                            .color(QUIET),
                    );
                }
            }
        },
    );
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn widgets_body(ui: &mut egui::Ui, app: &mut FrameApp) {
    let is_ui = app
        .documents
        .get(app.active_doc)
        .map(|doc| doc.kind == FileKind::Ui)
        .unwrap_or(false);
    if !is_ui {
        if let Some(path) = app.project.as_ref().and_then(first_ui) {
            app.open_file(path);
        }
    }
    let is_ui = app
        .documents
        .get(app.active_doc)
        .map(|doc| doc.kind == FileKind::Ui)
        .unwrap_or(false);
    if !is_ui {
        empty_state(ui, "В проекте нет .ui-файлов");
        return;
    }
    app.ensure_designer();
    if app.designer_view == DesignerView::Xml || app.designer.is_none() {
        widgets_xml_view(app, ui);
    } else {
        widgets_designer_view(app, ui);
    }
}

fn first_ui(project: &Project) -> Option<std::path::PathBuf> {
    fn walk(nodes: &[FileNode], out: &mut Option<std::path::PathBuf>) {
        for node in nodes {
            if node.kind == FileKind::Ui {
                *out = Some(node.path.clone());
                return;
            }
            if !node.children.is_empty() {
                walk(&node.children, out);
                if out.is_some() {
                    return;
                }
            }
        }
    }
    let mut out = None;
    walk(&project.tree, &mut out);
    out
}

fn widgets_xml_view(app: &mut FrameApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(bar, 0, TOP);
    p.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, LINE));
    p.text(
        Pos2::new(bar.left() + 16.0, bar.center().y),
        Align2::LEFT_CENTER,
        "XML формы",
        golos_medium(12.0),
        SUB,
    );
    let btn = Rect::from_min_size(
        Pos2::new(bar.right() - 16.0 - 110.0, bar.center().y - 13.0),
        Vec2::new(110.0, 26.0),
    );
    let resp = ui.interact(btn, ui.scope_id().with("designer-toggle"), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.text(
        btn.center(),
        Align2::CENTER_CENTER,
        "Конструктор",
        golos_medium(11.0),
        if resp.hovered() { AMBER } else { SUB },
    );
    if resp.clicked() {
        app.designer_toggle_view();
    }
    if let Some(error) = &app.designer_error {
        let (error_rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 24.0),
            Sense::hover(),
        );
        p.text(
            Pos2::new(error_rect.left() + 16.0, error_rect.center().y),
            Align2::LEFT_CENTER,
            shorten(error, 110),
            mono(11.0),
            ERROR,
        );
    }
    let index = app.active_doc;
    let focus_goto = !app.find_open;
    let find_ranges: Vec<(usize, usize)> = if app.find_open {
        app.find_matches.iter().map(|m| (m.start, m.end)).collect()
    } else {
        Vec::new()
    };
    let find_current = if app.find_open {
        Some(app.find_index)
    } else {
        None
    };
    let mut edited = false;
    if let Some(doc) = app.documents.get_mut(index) {
        let lang = doc.kind.lang();
        let goto = doc
            .goto_line
            .map(|line| (line, doc.goto_column.unwrap_or(1)));
        let output = editor::code_editor(
            ui,
            &mut doc.text,
            lang,
            &mut doc.caret_line,
            &[],
            &[],
            goto,
            &find_ranges,
            find_current,
            focus_goto,
        );
        doc.caret_line = output.caret.0;
        doc.caret_column = output.caret.1;
        doc.goto_line = None;
        doc.goto_column = None;
        let path = doc.path.clone();
        if output.changed {
            doc.dirty = true;
        }
        edited = output.changed;
        app.update_hover(&path, None);
    }
    if edited && app.find_open {
        app.refresh_matches();
    }
}

fn designer_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: &str,
    label: &str,
    active: bool,
) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(("designer", id)), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        golos_medium(10.0),
        if active {
            AMBER
        } else if resp.hovered() {
            TEXT
        } else {
            QUIET
        },
    );
    resp.clicked()
}

fn widgets_designer_view(app: &mut FrameApp, ui: &mut egui::Ui) {
    let area = ui.available_rect_before_wrap();
    let preview = app.designer_preview;
    let inspector_w = if preview { 0.0 } else { 256.0 };
    let canvas = Rect::from_min_size(
        area.min,
        Vec2::new(
            (area.width() - inspector_w - if preview { 0.0 } else { 1.0 }).max(320.0),
            area.height(),
        ),
    );
    let inspector = Rect::from_min_size(
        Pos2::new(canvas.right() + 1.0, area.top()),
        Vec2::new((area.right() - canvas.right() - 1.0).max(0.0), area.height()),
    );
    if !preview {
        ui.painter().line_segment(
            [
                Pos2::new(canvas.right(), area.top()),
                Pos2::new(canvas.right(), area.bottom()),
            ],
            Stroke::new(1.0, LINE),
        );
    }

    let header = Rect::from_min_size(canvas.min, Vec2::new(canvas.width(), 40.0));
    let p = ui.painter().clone();
    p.rect_filled(header, 0, TOP);
    p.line_segment([header.left_bottom(), header.right_bottom()], Stroke::new(1.0, LINE));
    for dx in [-3.0_f32, 1.0] {
        for dy in [-3.0_f32, 1.0] {
            p.rect_stroke(
                Rect::from_min_size(
                    Pos2::new(header.left() + 16.0 + dx, header.center().y - 2.0 + dy),
                    Vec2::new(3.0, 3.0),
                ),
                CornerRadius::ZERO,
                Stroke::new(1.0, QUIET),
                StrokeKind::Inside,
            );
        }
    }
    p.text(
        Pos2::new(header.left() + 32.0, header.center().y),
        Align2::LEFT_CENTER,
        if preview { "Просмотр формы" } else { "Конструктор формы" },
        golos_medium(12.0),
        SUB,
    );

    let xml = Rect::from_min_size(
        Pos2::new(header.right() - 16.0 - 54.0, header.center().y - 13.0),
        Vec2::new(54.0, 26.0),
    );
    let prev = Rect::from_min_size(
        Pos2::new(xml.left() - 8.0 - 74.0, header.center().y - 13.0),
        Vec2::new(74.0, 26.0),
    );
    let snap = Rect::from_min_size(
        Pos2::new(prev.left() - 8.0 - 64.0, header.center().y - 13.0),
        Vec2::new(64.0, 26.0),
    );
    let fit = Rect::from_min_size(
        Pos2::new(snap.left() - 8.0 - 34.0, header.center().y - 13.0),
        Vec2::new(34.0, 26.0),
    );
    let plus = Rect::from_min_size(
        Pos2::new(fit.left() - 8.0 - 22.0, header.center().y - 13.0),
        Vec2::new(22.0, 26.0),
    );
    let zoom_label = Rect::from_min_size(
        Pos2::new(plus.left() - 4.0 - 44.0, header.center().y - 13.0),
        Vec2::new(44.0, 26.0),
    );
    let minus = Rect::from_min_size(
        Pos2::new(zoom_label.left() - 4.0 - 22.0, header.center().y - 13.0),
        Vec2::new(22.0, 26.0),
    );
    let size_text = app
        .designer
        .as_ref()
        .and_then(|designer| designer.form.geometry)
        .map(|(_, _, width, height)| format!("{width} × {height}"))
        .unwrap_or_default();
    p.text(
        Pos2::new(minus.left() - 12.0, header.center().y),
        Align2::RIGHT_CENTER,
        size_text,
        mono(11.0),
        QUIET,
    );

    if designer_button(
        ui,
        &p,
        xml,
        "xml",
        "XML",
        app.designer_view == DesignerView::Xml,
    ) {
        app.designer_toggle_view();
    }
    if designer_button(ui, &p, prev, "preview", "Просмотр", preview) {
        app.designer_preview = !preview;
    }
    if designer_button(ui, &p, snap, "snap", "Сетка 8", app.designer_snap) {
        app.designer_snap = !app.designer_snap;
    }
    if designer_button(ui, &p, fit, "fit", "Fit", app.designer_zoom == 0.0) {
        app.designer_zoom = 0.0;
        app.designer_pan = Vec2::ZERO;
    }
    if designer_button(ui, &p, plus, "plus", "+", false) {
        let zoom = if app.designer_zoom == 0.0 {
            1.0
        } else {
            app.designer_zoom
        };
        app.designer_zoom = (zoom + 0.1).min(3.0);
    }
    if designer_button(ui, &p, minus, "minus", "-", false) {
        let zoom = if app.designer_zoom == 0.0 {
            1.0
        } else {
            app.designer_zoom
        };
        app.designer_zoom = (zoom - 0.1).max(0.25);
    }
    p.text(
        zoom_label.center(),
        Align2::CENTER_CENTER,
        if app.designer_zoom == 0.0 {
            "авто".to_owned()
        } else {
            format!("{:.0}%", app.designer_zoom * 100.0)
        },
        mono(10.0),
        QUIET,
    );

    let body = Rect::from_min_max(
        Pos2::new(canvas.left(), header.bottom() + 1.0),
        canvas.max,
    );
    let zoom = app.designer_zoom;
    let pan = app.designer_pan;
    let output = {
        let Some(designer) = &app.designer else {
            return;
        };
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            designer::render(ui, designer, designer.selected.as_deref(), zoom, pan, preview)
        })
        .inner
    };
    let hits = output.hits;
    if !preview {
        let over = ui
            .ctx()
            .pointer_hover_pos()
            .map(|pos| body.contains(pos))
            .unwrap_or(false);
        if over {
            if ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle)) {
                let delta = ui.input(|i| i.pointer.delta());
                app.designer_pan += delta;
            }
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if ui.input(|i| i.modifiers.ctrl) && scroll != 0.0 {
                let zoom = if app.designer_zoom == 0.0 {
                    1.0
                } else {
                    app.designer_zoom
                };
                app.designer_zoom = (zoom + scroll * 0.0015).clamp(0.25, 3.0);
            }
        }
        let resp = ui.interact(body, ui.scope_id().with("designer-canvas"), Sense::click());
        if resp.clicked() {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                if let Some(hit) = hits.iter().rev().find(|hit| hit.rect.contains(pos)) {
                    app.designer_select(hit.path.clone());
                }
            }
        }

        let selected = app.designer.as_ref().and_then(|designer| designer.selected()).map(
            |node| {
                (
                    node.path.clone(),
                    node.geometry,
                    !node.layout_managed,
                    node.children.is_empty(),
                )
            },
        );
        if let Some((path, Some(geometry), true, is_leaf)) = selected {
            if let Some(hit) = hits.iter().find(|hit| hit.path == path) {
                let rect = hit.rect;
                let positions = [
                    rect.left_top(),
                    Pos2::new(rect.center().x, rect.top()),
                    rect.right_top(),
                    Pos2::new(rect.right(), rect.center().y),
                    rect.right_bottom(),
                    Pos2::new(rect.center().x, rect.bottom()),
                    rect.left_bottom(),
                    Pos2::new(rect.left(), rect.center().y),
                ];
                for (index, position) in positions.iter().enumerate() {
                    let handle = Rect::from_center_size(*position, Vec2::splat(7.0));
                    ui.painter()
                        .rect_filled(handle, CornerRadius::same(1), WHITE);
                    ui.painter().rect_stroke(
                        handle,
                        CornerRadius::same(1),
                        Stroke::new(1.0, AMBER),
                        StrokeKind::Inside,
                    );
                    let resp = ui.interact(
                        handle,
                        ui.scope_id().with(("designer-resize", index)),
                        Sense::drag(),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(resize_cursor(index));
                    }
                    if resp.drag_started() {
                        app.designer_gesture = Some(DesignerGesture::Resize {
                            path: path.clone(),
                            handle: index,
                            start: resp.interact_pointer_pos().unwrap_or(*position),
                            geometry,
                            scale: output.scale,
                        });
                        app.designer_gesture_geom = Some(geometry);
                    }
                }
                if is_leaf && path.len() > 1 {
                    let resp = ui.interact(
                        rect,
                        ui.scope_id().with("designer-move"),
                        Sense::drag(),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grab);
                    }
                    if resp.drag_started() {
                        app.designer_gesture = Some(DesignerGesture::Move {
                            path: path.clone(),
                            start: resp.interact_pointer_pos().unwrap_or(rect.center()),
                            geometry,
                            scale: output.scale,
                        });
                        app.designer_gesture_geom = Some(geometry);
                    }
                }
            }
        }

        if let Some(gesture) = app.designer_gesture.clone() {
            let (path, start, geometry, gesture_scale, is_move, handle) = match &gesture {
                DesignerGesture::Move {
                    path,
                    start,
                    geometry,
                    scale,
                } => (path.clone(), *start, *geometry, *scale, true, 0),
                DesignerGesture::Resize {
                    path,
                    start,
                    geometry,
                    scale,
                    handle,
                } => (path.clone(), *start, *geometry, *scale, false, *handle),
            };
            if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
                let dx = ((pointer.x - start.x) / gesture_scale).round() as i32;
                let dy = ((pointer.y - start.y) / gesture_scale).round() as i32;
                let mut x = geometry.0;
                let mut y = geometry.1;
                let mut width = geometry.2;
                let mut height = geometry.3;
                if is_move {
                    x += dx;
                    y += dy;
                } else {
                    match handle {
                        0 => {
                            x += dx;
                            y += dy;
                            width -= dx;
                            height -= dy;
                        }
                        1 => {
                            y += dy;
                            height -= dy;
                        }
                        2 => {
                            width += dx;
                            y += dy;
                            height -= dy;
                        }
                        3 => width += dx,
                        4 => {
                            width += dx;
                            height += dy;
                        }
                        5 => height += dy,
                        6 => {
                            x += dx;
                            width -= dx;
                            height += dy;
                        }
                        7 => {
                            x += dx;
                            width -= dx;
                        }
                        _ => {}
                    }
                }
                let geometry = snap_geometry((x, y, width.max(8), height.max(8)), app.designer_snap);
                app.designer_gesture_geom = Some(geometry);
                let ghost = Rect::from_min_size(
                    Pos2::new(
                        output.origin.x + geometry.0 as f32 * output.scale,
                        output.origin.y + geometry.1 as f32 * output.scale,
                    ),
                    Vec2::new(
                        geometry.2 as f32 * output.scale,
                        geometry.3 as f32 * output.scale,
                    ),
                );
                ui.painter().rect_stroke(
                    ghost,
                    CornerRadius::same(2),
                    Stroke::new(2.0, AMBER),
                    StrokeKind::Outside,
                );
            }
            if !ui.input(|i| i.pointer.any_down()) {
                if let Some(geometry) = app.designer_gesture_geom.take() {
                    app.designer_gesture = None;
                    app.designer_set_geometry(path, geometry);
                }
            }
        }
    }
    app.designer_hits = hits;
    if !preview {
        ui.scope_builder(UiBuilder::new().max_rect(inspector), |ui| {
            draw_inspector(ui, app);
        });
    }
}


fn draw_inspector(ui: &mut egui::Ui, app: &mut FrameApp) {
    let full = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(full, 0, BG);
    p.text(
        Pos2::new(full.left() + 12.0, full.top() + 18.0),
        Align2::LEFT_CENTER,
        "Объекты",
        golos_medium(13.0),
        TEXT,
    );
    let objects_rect = Rect::from_min_max(
        Pos2::new(full.left(), full.top() + 36.0),
        Pos2::new(full.right(), full.top() + full.height() * 0.45),
    );
    let widgets = app
        .designer
        .as_ref()
        .map(crate::designer::widget_paths)
        .unwrap_or_default();
    let selected = app.designer.as_ref().and_then(|designer| designer.selected.clone());
    ui.scope_builder(UiBuilder::new().max_rect(objects_rect), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("designer-objects")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for (path, name, class, depth) in widgets {
                    let (row, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 24.0),
                        Sense::click(),
                    );
                    let is_selected = selected.as_deref() == Some(path.as_slice());
                    if is_selected {
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                Pos2::new(row.left() + 6.0, row.top()),
                                Vec2::new((row.width() - 12.0).max(0.0), 24.0),
                            ),
                            CornerRadius::same(4),
                            SELECT,
                        );
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let x = row.left() + 12.0 + depth as f32 * 12.0;
                    ui.painter().text(
                        Pos2::new(x, row.center().y),
                        Align2::LEFT_CENTER,
                        shorten(&name, 16),
                        mono(11.0),
                        if is_selected { TEXT } else { SUB },
                    );
                    ui.painter().text(
                        Pos2::new(row.right() - 8.0, row.center().y),
                        Align2::RIGHT_CENTER,
                        shorten(&class, 14),
                        mono(9.0),
                        QUIET,
                    );
                    if resp.clicked() {
                        app.designer_select(path);
                    }
                }
            });
    });

    let props_top = objects_rect.bottom() + 8.0;
    p.text(
        Pos2::new(full.left() + 12.0, props_top + 18.0),
        Align2::LEFT_CENTER,
        "Свойства",
        golos_medium(13.0),
        TEXT,
    );
    let info = app
        .designer
        .as_ref()
        .and_then(|designer| designer.selected())
        .map(|node| {
            (
                node.name.clone(),
                node.class.clone(),
                node.props.clone(),
                node.geometry,
                !node.is_layout
                    && (node.layout.is_some() || !node.children.is_empty())
                    && !matches!(node.class.as_str(), "QTabWidget"),
                !node.layout_managed && node.path.len() > 1,
            )
        });
    let props_rect = Rect::from_min_max(
        Pos2::new(full.left(), props_top + 36.0),
        full.max,
    );
    ui.scope_builder(UiBuilder::new().max_rect(props_rect), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("designer-properties")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let Some((name, class, props, geometry, can_layout, can_z)) = &info else {
                    ui.label(
                        egui::RichText::new("Выберите виджет")
                            .font(golos_medium(11.0))
                            .color(QUIET),
                    );
                    return;
                };
                ui.label(egui::RichText::new(class).font(mono(10.0)).color(QUIET));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .button(
                            egui::RichText::new("Отменить")
                                .font(golos_medium(10.0)),
                        )
                        .clicked()
                    {
                        app.designer_undo();
                    }
                    if ui
                        .button(
                            egui::RichText::new("Повторить")
                                .font(golos_medium(10.0)),
                        )
                        .clicked()
                    {
                        app.designer_redo();
                    }
                });
                ui.add_space(6.0);
                if class == "QTabWidget" {
                    if ui
                        .button(
                            egui::RichText::new("Добавить вкладку")
                                .font(golos_medium(10.0)),
                        )
                        .clicked()
                    {
                        app.designer_add_tab_page();
                    }
                    ui.add_space(4.0);
                }
                if *can_layout {
                    ui.label(
                        egui::RichText::new("Лейаут")
                            .font(golos_medium(11.0))
                            .color(SUB),
                    );
                    ui.horizontal(|ui| {
                        if ui.small_button("HBox").clicked() {
                            app.designer_set_layout(Some(LayoutKind::HBox));
                        }
                        if ui.small_button("VBox").clicked() {
                            app.designer_set_layout(Some(LayoutKind::VBox));
                        }
                        if ui.small_button("Grid").clicked() {
                            app.designer_set_layout(Some(LayoutKind::Grid));
                        }
                        if ui.small_button("Без").clicked() {
                            app.designer_set_layout(None);
                        }
                    });
                    ui.add_space(4.0);
                }
                ui.label(
                    egui::RichText::new("objectName")
                        .font(golos_medium(11.0))
                        .color(SUB),
                );
                let mut name_value = name.clone();
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut name_value)
                        .font(mono(11.0))
                        .desired_width(f32::INFINITY),
                );
                if resp.lost_focus() {
                    app.designer_rename(&name_value);
                }
                ui.add_space(6.0);
                for (property, value) in props {
                    if property == "geometry" {
                        continue;
                    }
                    if property == "styleSheet" {
                        ui.label(
                            egui::RichText::new("styleSheet")
                                .font(golos_medium(11.0))
                                .color(SUB),
                        );
                        let mut text = value.clone();
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut text)
                                .font(mono(9.0))
                                .desired_rows(6)
                                .desired_width(f32::INFINITY),
                        );
                        if resp.lost_focus() {
                            app.designer_set_property("styleSheet", &text);
                        }
                        ui.add_space(4.0);
                        continue;
                    }
                    if value == "true" || value == "false" {
                        let mut checked = value == "true";
                        if ui.checkbox(&mut checked, property).changed() {
                            app.designer_set_property(
                                property,
                                if checked { "true" } else { "false" },
                            );
                        }
                    } else {
                        ui.label(
                            egui::RichText::new(property)
                                .font(golos_medium(11.0))
                                .color(SUB),
                        );
                        let mut text = value.clone();
                        let multiline = property == "text"
                            && matches!(class.as_str(), "QTextEdit" | "QPlainTextEdit");
                        let resp = if multiline {
                            ui.add(
                                egui::TextEdit::multiline(&mut text)
                                    .font(mono(10.0))
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY),
                            )
                        } else {
                            ui.add(
                                egui::TextEdit::singleline(&mut text)
                                    .font(mono(10.0))
                                    .desired_width(f32::INFINITY),
                            )
                        };
                        if resp.lost_focus() {
                            app.designer_set_property(property, &text);
                        }
                    }
                    ui.add_space(4.0);
                }
                if let Some((x, y, width, height)) = geometry {
                    ui.label(
                        egui::RichText::new("geometry")
                            .font(golos_medium(11.0))
                            .color(SUB),
                    );
                    let mut text = format!("{x},{y},{width},{height}");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut text)
                            .font(mono(10.0))
                            .desired_width(f32::INFINITY),
                    );
                    if resp.lost_focus() {
                        app.designer_set_property("geometry", &text);
                    }
                    ui.add_space(6.0);
                }
                egui::ComboBox::from_id_salt("designer-add-property")
                    .selected_text("Добавить свойство")
                    .show_ui(ui, |ui| {
                        for name in [
                            "text",
                            "windowTitle",
                            "placeholderText",
                            "toolTip",
                            "enabled",
                            "checked",
                            "minimumWidth",
                            "maximumHeight",
                        ] {
                            if ui.selectable_label(false, name).clicked() {
                                let default = if name == "enabled" || name == "checked" {
                                    "true"
                                } else if name == "minimumWidth" || name == "maximumHeight" {
                                    "0"
                                } else {
                                    ""
                                };
                                app.designer_set_property(name, default);
                            }
                        }
                    });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .button(
                            egui::RichText::new("Дублировать")
                                .font(golos_medium(10.0)),
                        )
                        .clicked()
                    {
                        app.designer_duplicate();
                    }
                    if ui
                        .button(
                            egui::RichText::new("Удалить")
                                .font(golos_medium(10.0))
                                .color(ERROR),
                        )
                        .clicked()
                    {
                        app.designer_delete();
                    }
                });
                if *can_z {
                    ui.horizontal(|ui| {
                        if ui
                            .button(
                                egui::RichText::new("Выше")
                                    .font(golos_medium(10.0)),
                            )
                            .clicked()
                        {
                            app.designer_move_widget(-1);
                        }
                        if ui
                            .button(
                                egui::RichText::new("Ниже")
                                    .font(golos_medium(10.0)),
                            )
                            .clicked()
                        {
                            app.designer_move_widget(1);
                        }
                    });
                }
                ui.label(
                    egui::RichText::new("Enter / клик вне поля — применить")
                        .font(golos_medium(9.0))
                        .color(QUIET),
                );
            });
    });
}

fn resize_cursor(handle: usize) -> CursorIcon {
    match handle {
        0 | 4 => CursorIcon::ResizeNwSe,
        2 | 6 => CursorIcon::ResizeNeSw,
        1 | 5 => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeHorizontal,
    }
}

fn snap_geometry(
    geometry: (i32, i32, i32, i32),
    snap: bool,
) -> (i32, i32, i32, i32) {
    if !snap {
        return geometry;
    }
    let round = |value: i32| ((value as f32 / 8.0).round() as i32) * 8;
    (
        round(geometry.0),
        round(geometry.1),
        round(geometry.2).max(8),
        round(geometry.3).max(8),
    )
}

fn debug_reason(status: &str) -> &'static str {
    match status {
        "breakpoint-hit" => "Останов на breakpoint",
        "end-stepping-range" => "Шаг выполнен",
        "function-finished" => "Функция завершена",
        "signal-received" => "Получен сигнал",
        "exited-normally" | "exited" => "Программа завершена",
        _ => "Останов",
    }
}

fn debug_button(ui: &egui::Ui, p: &egui::Painter, rect: Rect, label: &str, enabled: bool) -> bool {
    let resp = ui.interact(
        rect,
        ui.scope_id().with(("debug-btn", label)),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.rect_filled(rect, CornerRadius::same(5), FIELD);
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );
    let color = if !enabled {
        QUIET
    } else if resp.hovered() {
        TEXT
    } else {
        SUB
    };
    p.text(rect.center(), Align2::CENTER_CENTER, label, mono(11.0), color);
    enabled && resp.clicked()
}

pub fn debug_panel(app: &mut FrameApp, ui: &mut egui::Ui) {
    let r = ui.available_rect_before_wrap();
    let p = ui.painter().clone();
    let pad = 12.0;
    let mut y = r.top();

    let header = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), 36.0));
    p.text(
        Pos2::new(r.left() + pad, header.center().y),
        Align2::LEFT_CENTER,
        "Отладка",
        mono_medium(13.0),
        SUB,
    );
    let close = Rect::from_min_size(
        Pos2::new(r.right() - pad - 20.0, header.center().y - 10.0),
        Vec2::new(20.0, 20.0),
    );
    let cr = ui.interact(close, ui.scope_id().with("debug-close"), Sense::click());
    if cr.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.text(
        close.center(),
        Align2::CENTER_CENTER,
        "×",
        mono(13.0),
        if cr.hovered() { TEXT } else { QUIET },
    );
    if cr.clicked() {
        app.debug_visible = false;
    }
    p.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, LINE),
    );
    y += header.height() + 10.0;

    let state = app.debug_state();
    let (label, color) = match state {
        None => ("Не запущено", QUIET),
        Some(DebugState::Starting) => ("Запуск…", AMBER),
        Some(DebugState::Running) => ("Выполняется", GREEN),
        Some(DebugState::Paused) => ("Пауза", AMBER),
        Some(DebugState::Exited) => ("Завершено", ERROR),
    };
    p.text(
        Pos2::new(r.left() + pad, y + 9.0),
        Align2::LEFT_CENTER,
        label,
        mono(11.0),
        color,
    );
    y += 22.0;

    let reason = app
        .debug
        .as_ref()
        .map(|session| session.status.clone())
        .unwrap_or_default();
    if !reason.is_empty() {
        p.text(
            Pos2::new(r.left() + pad, y + 8.0),
            Align2::LEFT_CENTER,
            debug_reason(&reason),
            mono(11.0),
            QUIET,
        );
        y += 18.0;
    }

    let gap = 6.0;
    let bh = 26.0;
    let bw = ((r.width() - pad * 2.0 - gap * 2.0) / 3.0).max(40.0);
    let paused = state == Some(DebugState::Paused);
    let running = state == Some(DebugState::Running);
    let has_session = state.is_some();

    let at = |index: usize, top: f32| {
        Rect::from_min_size(
            Pos2::new(r.left() + pad + index as f32 * (bw + gap), top),
            Vec2::new(bw, bh),
        )
    };

    if debug_button(ui, &p, at(0, y), "Продолжить", paused) {
        app.debug_continue();
    }
    if debug_button(ui, &p, at(1, y), "Пауза", running) {
        app.debug_pause();
    }
    if debug_button(ui, &p, at(2, y), "Стоп", has_session) {
        app.stop_debug();
    }
    y += bh + gap;

    if debug_button(ui, &p, at(0, y), "Шаг", paused) {
        app.debug_step(DebugStep::Over);
    }
    if debug_button(ui, &p, at(1, y), "Внутрь", paused) {
        app.debug_step(DebugStep::Into);
    }
    if debug_button(ui, &p, at(2, y), "Выйти", paused) {
        app.debug_step(DebugStep::Out);
    }
    y += bh + 14.0;

    p.text(
        Pos2::new(r.left() + pad, y),
        Align2::LEFT_CENTER,
        "Стек",
        mono(11.0),
        SUB,
    );
    y += 20.0;

    let frames = app.debug_frames().to_vec();
    if frames.is_empty() {
        p.text(
            Pos2::new(r.left() + pad, y + 9.0),
            Align2::LEFT_CENTER,
            "Нет кадров",
            mono(11.0),
            QUIET,
        );
        y += 28.0;
    } else {
        let mut clicked = None;
        for frame in &frames {
            let row = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), 20.0));
            let resp = ui.interact(
                row,
                ui.scope_id().with(("debug-frame", frame.level)),
                Sense::click(),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                p.rect_filled(row, 0, SELECT);
            }
            let file = frame
                .file
                .as_ref()
                .and_then(|path| path.file_name())
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            let location = match frame.line {
                Some(line) => format!("{file}:{line}"),
                None => file,
            };
            let text = format!("#{} {}  {}", frame.level, frame.function, location);
            p.text(
                Pos2::new(row.left() + pad, row.center().y),
                Align2::LEFT_CENTER,
                text,
                mono(11.0),
                if resp.hovered() { TEXT } else { SUB },
            );
            if resp.clicked() {
                clicked = Some(frame.clone());
            }
            y += 20.0;
        }
        if let Some(frame) = clicked {
            app.debug_goto_frame(&frame);
        }
    }

    y += 14.0;
    p.text(
        Pos2::new(r.left() + pad, y),
        Align2::LEFT_CENTER,
        "Переменные",
        mono(11.0),
        SUB,
    );
    y += 20.0;

    let variables = app.debug_variables.clone();
    if variables.is_empty() {
        p.text(
            Pos2::new(r.left() + pad, y + 9.0),
            Align2::LEFT_CENTER,
            "Нет переменных",
            mono(11.0),
            QUIET,
        );
        y += 18.0;
    } else {
        // ScrollArea shrinks to its content (≤160), so the measured rect
        // gives the exact space the list took.
        let area = Rect::from_min_size(
            Pos2::new(r.left() + pad, y),
            Vec2::new(r.width() - pad * 2.0, 160.0),
        );
        let mut list = ui.new_child(UiBuilder::new().max_rect(area));
        let scroll = egui::ScrollArea::vertical()
            .id_salt("debug-variables")
            .max_height(160.0)
            .show(&mut list, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for variable in &variables {
                    // Full value stays in the model; the cap is display-only
                    // (Qt structs can print thousands of chars).
                    ui.label(
                        egui::RichText::new(format!(
                            "{} = {}",
                            variable.name,
                            shorten(&variable.value, 120)
                        ))
                        .font(mono(11.0))
                        .color(TEXT),
                    );
                }
            });
        y += scroll.inner_rect.height();
    }
    y += 14.0;

    p.text(
        Pos2::new(r.left() + pad, y),
        Align2::LEFT_CENTER,
        "Выражение",
        mono(11.0),
        SUB,
    );
    y += 20.0;

    let field_w = (r.width() - pad * 2.0 - 80.0 - gap).max(40.0);
    let field = Rect::from_min_size(Pos2::new(r.left() + pad, y), Vec2::new(field_w, 26.0));
    let button = Rect::from_min_size(Pos2::new(field.right() + gap, y), Vec2::new(80.0, 26.0));

    // Evaluate after painting: the field borrows app, so the call must wait.
    let mut evaluate = false;
    ui.put(
        field,
        egui::TextEdit::singleline(&mut app.watch_expr)
            .hint_text("Выражение")
            .id(egui::Id::unique("debug-watch-expr"))
            .font(mono(11.0)),
    );
    if debug_button(ui, &p, button, "Вычислить", paused) {
        evaluate = true;
    }
    y += 26.0 + 8.0;

    if let Some(result) = &app.watch_result {
        p.text(
            Pos2::new(r.left() + pad, y + 8.0),
            Align2::LEFT_CENTER,
            shorten(result, 300),
            mono(11.0),
            QUIET,
        );
    }
    if evaluate {
        app.debug_evaluate();
    }
}
