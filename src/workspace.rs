use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind,
    UiBuilder, Vec2,
};

use crate::app::FrameApp;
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
    let Some(doc) = app.documents.get_mut(index) else {
        empty_state(ui, "Нет открытых файлов");
        return;
    };
    let lang = doc.kind.lang();
    let changed = editor::code_editor(ui, &mut doc.text, lang, &mut doc.caret_line);
    if changed {
        doc.dirty = true;
    }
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
    {
        let Some(doc) = app.documents.get_mut(index) else {
            empty_state(ui, "Нет открытых файлов");
            return;
        };
        let lang = doc.kind.lang();
        ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
            let changed = editor::code_editor(ui, &mut doc.text, lang, &mut doc.caret_line);
            if changed {
                doc.dirty = true;
            }
        });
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
    let index = app.active_doc;
    let is_ui = app
        .documents
        .get(index)
        .map(|doc| doc.kind == FileKind::Ui)
        .unwrap_or(false);
    if !is_ui {
        if let Some(path) = app.project.as_ref().and_then(first_ui) {
            app.open_file(path);
        }
    }
    let index = app.active_doc;
    let Some(doc) = app.documents.get_mut(index) else {
        empty_state(ui, "В проекте нет .ui-файлов");
        return;
    };
    if doc.kind != FileKind::Ui {
        empty_state(ui, "В проекте нет .ui-файлов");
        return;
    }

    let area = ui.available_rect_before_wrap();
    let left = Rect::from_min_size(
        area.min,
        Vec2::new((area.width() * 0.45).max(300.0), area.height()),
    );
    let right = Rect::from_min_size(
        Pos2::new(left.right() + 1.0, area.top()),
        Vec2::new((area.right() - left.right() - 1.0).max(240.0), area.height()),
    );
    ui.painter().line_segment(
        [left.right_top(), left.right_bottom()],
        Stroke::new(1.0, LINE),
    );
    let lang = doc.kind.lang();
    ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
        let changed = editor::code_editor(ui, &mut doc.text, lang, &mut doc.caret_line);
        if changed {
            doc.dirty = true;
        }
    });
    ui.scope_builder(UiBuilder::new().max_rect(right), widgets_designer);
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

fn widgets_designer(ui: &mut egui::Ui) {
    let area = ui.available_rect_before_wrap();
    let inspector_w = 256.0;
    let canvas_w = (area.width() - inspector_w - 1.0).max(320.0);
    let canvas = Rect::from_min_size(area.min, Vec2::new(canvas_w, area.height()));
    let divider_x = canvas.right();
    let inspector = Rect::from_min_size(
        Pos2::new(divider_x + 1.0, area.top()),
        Vec2::new((area.right() - divider_x - 1.0).max(160.0), area.height()),
    );
    let p = ui.painter().clone();
    p.line_segment(
        [
            Pos2::new(divider_x, area.top()),
            Pos2::new(divider_x, area.bottom()),
        ],
        Stroke::new(1.0, LINE),
    );

    let header = Rect::from_min_size(canvas.min, Vec2::new(canvas.width(), 40.0));
    p.rect_filled(header, 0, TOP);
    p.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, LINE),
    );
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
        "Сетка 8 px",
        mono(11.0),
        QUIET,
    );
    p.text(
        Pos2::new(header.right() - 12.0, header.center().y),
        Align2::RIGHT_CENTER,
        "420 × 260    95%",
        mono(11.0),
        QUIET,
    );

    let body = Rect::from_min_max(
        Pos2::new(canvas.left(), header.bottom() + 1.0),
        canvas.max,
    );
    let dw = 420.0_f32.min((body.width() - 80.0).max(300.0));
    let dh = 260.0_f32.min((body.height() - 80.0).max(200.0));
    let dialog = Rect::from_center_size(body.center(), Vec2::new(dw, dh));

    p.text(
        Pos2::new(dialog.left(), dialog.top() - 14.0),
        Align2::LEFT_CENTER,
        "ConnectionDialog",
        mono(10.0),
        SUB,
    );
    p.text(
        Pos2::new(dialog.right(), dialog.top() - 14.0),
        Align2::RIGHT_CENTER,
        "QDialog",
        mono(10.0),
        QUIET,
    );

    let dialog_bg = Color32::from_rgb(0xf2, 0xf0, 0xe7);
    let dialog_text = Color32::from_rgb(0x22, 0x24, 0x21);
    let field_bg = Color32::from_rgb(0xfa, 0xf9, 0xf4);
    let field_line = Color32::from_rgb(0xd9, 0xd6, 0xcc);
    p.rect_filled(dialog, CornerRadius::same(8), dialog_bg);
    p.rect_stroke(
        dialog,
        CornerRadius::same(8),
        Stroke::new(1.0, field_line),
        StrokeKind::Inside,
    );

    p.text(
        Pos2::new(dialog.left() + 16.0, dialog.top() + 20.0),
        Align2::LEFT_CENTER,
        "Подключение приёмника",
        golos_medium(14.0),
        dialog_text,
    );
    let xc = Pos2::new(dialog.right() - 18.0, dialog.top() + 20.0);
    p.line_segment(
        [
            Pos2::new(xc.x - 4.0, xc.y - 4.0),
            Pos2::new(xc.x + 4.0, xc.y + 4.0),
        ],
        Stroke::new(1.0, QUIET),
    );
    p.line_segment(
        [
            Pos2::new(xc.x - 4.0, xc.y + 4.0),
            Pos2::new(xc.x + 4.0, xc.y - 4.0),
        ],
        Stroke::new(1.0, QUIET),
    );
    p.line_segment(
        [
            Pos2::new(dialog.left(), dialog.top() + 40.0),
            Pos2::new(dialog.right(), dialog.top() + 40.0),
        ],
        Stroke::new(1.0, field_line),
    );

    let row = |p: &egui::Painter, y: f32, label: &str, value: &str| {
        p.text(
            Pos2::new(dialog.left() + 16.0, y),
            Align2::LEFT_CENTER,
            label,
            golos_medium(12.0),
            dialog_text,
        );
        let field = Rect::from_min_size(
            Pos2::new(dialog.left() + 150.0, y - 14.0),
            Vec2::new(dialog.width() - 166.0, 28.0),
        );
        p.rect_filled(field, CornerRadius::same(4), field_bg);
        p.rect_stroke(
            field,
            CornerRadius::same(4),
            Stroke::new(1.0, field_line),
            StrokeKind::Inside,
        );
        p.text(
            Pos2::new(field.left() + 8.0, field.center().y),
            Align2::LEFT_CENTER,
            value,
            mono(11.0),
            dialog_text,
        );
        let cx = field.right() - 12.0;
        let cy = field.center().y;
        p.line_segment(
            [Pos2::new(cx - 3.0, cy - 1.5), Pos2::new(cx, cy + 1.5)],
            Stroke::new(1.0, QUIET),
        );
        p.line_segment(
            [Pos2::new(cx, cy + 1.5), Pos2::new(cx + 3.0, cy - 1.5)],
            Stroke::new(1.0, QUIET),
        );
    };
    row(&p, dialog.top() + 72.0, "Порт", "/dev/ttyUSB0");
    row(&p, dialog.top() + 112.0, "Скорость, бод", "9600");

    let check = Rect::from_min_size(
        Pos2::new(dialog.left() + 16.0, dialog.top() + 150.0),
        Vec2::new(14.0, 14.0),
    );
    p.rect_filled(check, CornerRadius::same(2), field_bg);
    p.rect_stroke(
        check,
        CornerRadius::same(2),
        Stroke::new(1.0, field_line),
        StrokeKind::Inside,
    );
    p.text(
        Pos2::new(check.right() + 8.0, check.center().y),
        Align2::LEFT_CENTER,
        "Подключаться автоматически",
        golos_medium(11.0),
        dialog_text,
    );

    p.line_segment(
        [
            Pos2::new(dialog.left(), dialog.bottom() - 52.0),
            Pos2::new(dialog.right(), dialog.bottom() - 52.0),
        ],
        Stroke::new(1.0, field_line),
    );
    p.text(
        Pos2::new(dialog.right() - 150.0, dialog.bottom() - 26.0),
        Align2::RIGHT_CENTER,
        "Отмена",
        golos_medium(12.0),
        dialog_text,
    );
    let connect = Rect::from_min_size(
        Pos2::new(dialog.right() - 16.0 - 112.0, dialog.bottom() - 42.0),
        Vec2::new(112.0, 32.0),
    );
    p.rect_filled(connect, CornerRadius::same(4), dialog_bg);
    p.rect_stroke(
        connect,
        CornerRadius::same(4),
        Stroke::new(1.0, AMBER),
        StrokeKind::Inside,
    );
    p.text(
        connect.center(),
        Align2::CENTER_CENTER,
        "Подключить",
        golos_medium(12.0),
        dialog_text,
    );

    p.text(
        Pos2::new(dialog.left(), dialog.bottom() + 12.0),
        Align2::LEFT_CENTER,
        "connectButton",
        mono(10.0),
        SUB,
    );
    p.text(
        Pos2::new(dialog.right(), dialog.bottom() + 12.0),
        Align2::RIGHT_CENTER,
        "QPushButton",
        mono(10.0),
        QUIET,
    );

    draw_inspector(&p, inspector);
}

fn draw_inspector(p: &egui::Painter, r: Rect) {
    p.rect_filled(r, 0, BG);
    p.text(
        Pos2::new(r.left() + 12.0, r.top() + 18.0),
        Align2::LEFT_CENTER,
        "Объекты",
        golos_medium(13.0),
        TEXT,
    );

    let objects = [
        ("connectionDialog", "QDialog", false),
        ("portCombo", "QComboBox", false),
        ("baudCombo", "QComboBox", false),
        ("connectButton", "QPushButton", true),
    ];
    let mut y = r.top() + 48.0;
    for (name, ty, selected) in objects {
        let row = Rect::from_min_size(Pos2::new(r.left(), y - 14.0), Vec2::new(r.width(), 26.0));
        if selected {
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(r.left() + 8.0, y - 14.0),
                    Vec2::new(r.width() - 16.0, 26.0),
                ),
                CornerRadius::same(4),
                SELECT,
            );
        }
        p.text(
            Pos2::new(r.left() + 12.0, y),
            Align2::LEFT_CENTER,
            name,
            mono(12.0),
            if selected { TEXT } else { SUB },
        );
        let name_w = name.chars().count() as f32 * 7.2;
        p.text(
            Pos2::new(r.left() + 12.0 + name_w + 8.0, y),
            Align2::LEFT_CENTER,
            ty,
            mono(9.0),
            QUIET,
        );
        let _ = row;
        y += 30.0;
    }

    p.text(
        Pos2::new(r.left() + 12.0, y + 14.0),
        Align2::LEFT_CENTER,
        "Свойства",
        golos_medium(13.0),
        TEXT,
    );
    p.text(
        Pos2::new(r.left() + 12.0, y + 34.0),
        Align2::LEFT_CENTER,
        "QPushButton",
        mono(10.0),
        QUIET,
    );

    let props = [
        ("objectName", "connectButton"),
        ("text", "Подключить"),
        ("enabled", "true"),
        ("default", "true"),
        ("minimumWidth", "112"),
    ];
    let mut py = y + 60.0;
    for (name, value) in props {
        p.text(
            Pos2::new(r.left() + 12.0, py),
            Align2::LEFT_CENTER,
            name,
            golos_medium(11.0),
            SUB,
        );
        let field = Rect::from_min_size(
            Pos2::new(r.right() - 128.0, py - 12.0),
            Vec2::new(116.0, 24.0),
        );
        p.rect_filled(field, CornerRadius::same(4), FIELD);
        p.rect_stroke(
            field,
            CornerRadius::same(4),
            Stroke::new(1.0, LINE),
            StrokeKind::Inside,
        );
        p.text(
            Pos2::new(field.left() + 7.0, field.center().y),
            Align2::LEFT_CENTER,
            value,
            mono(10.0),
            SUB,
        );
        py += 30.0;
    }
}
