use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Stroke, TextBuffer, TextEdit, UiBuilder,
};

use crate::lsp::{Diagnostic, Severity};
use crate::model::Lang;
use crate::theme::{self, AMBER, DIM, FIELD, GREEN, TEAL, TEXT, VIOLET};

const LINE_HEIGHT: f32 = 22.0;
const GUTTER: f32 = 48.0;
const TEXT_LEFT: f32 = 60.0;

pub struct EditorOutput {
    pub changed: bool,
    pub gutter_line: Option<usize>,
    pub caret: (usize, usize),
    pub caret_index: Option<usize>,
    pub caret_screen: Option<egui::Pos2>,
    pub pointer: Option<(usize, usize, egui::Pos2)>,
}

pub fn line_at(top: f32, y: f32) -> usize {
    if y < top {
        0
    } else {
        ((y - top) / LINE_HEIGHT).floor() as usize + 1
    }
}

pub fn line_column(text: &str, index: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    for ch in text.chars().take(index) {
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

fn fmt(color: Color32) -> egui::TextFormat {
    egui::TextFormat {
        font_id: theme::mono(13.0),
        color,
        line_height: Some(LINE_HEIGHT),
        ..Default::default()
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn cpp_keyword(word: &str) -> bool {
    matches!(
        word,
        "int" | "char"
            | "return"
            | "if"
            | "else"
            | "for"
            | "while"
            | "void"
            | "class"
            | "struct"
            | "public"
            | "private"
            | "protected"
            | "const"
            | "auto"
            | "using"
            | "namespace"
            | "new"
            | "delete"
            | "nullptr"
            | "true"
            | "false"
            | "static"
            | "virtual"
            | "override"
            | "explicit"
            | "signals"
            | "slots"
    )
}

fn qml_keyword(word: &str) -> bool {
    matches!(
        word,
        "import"
            | "as"
            | "id"
            | "width"
            | "height"
            | "visible"
            | "title"
            | "color"
            | "anchors"
            | "fill"
            | "margins"
            | "parent"
            | "fix"
            | "latitude"
            | "longitude"
            | "satellites"
            | "hdop"
            | "true"
            | "false"
    )
}

fn push(job: &mut egui::text::LayoutJob, text: &str, color: Color32) {
    if !text.is_empty() {
        job.append(text, 0.0, fmt(color));
    }
}

fn tokenize_line(
    job: &mut egui::text::LayoutJob,
    line: &str,
    lang: Lang,
    in_block: &mut bool,
    base: Color32,
) {
    let mut i = 0usize;
    let bytes = line.as_bytes();

    let mut after_import = false;

    while i < bytes.len() {
        if *in_block {
            if let Some(end) = line[i..].find("*/") {
                let stop = i + end + 2;
                push(job, &line[i..stop], DIM);
                *in_block = false;
                i = stop;
            } else {
                push(job, &line[i..], DIM);
                i = bytes.len();
            }
            continue;
        }

        if line[i..].starts_with("//") {
            push(job, &line[i..], DIM);
            break;
        }
        if line[i..].starts_with("/*") {
            *in_block = true;
            push(job, "/*", DIM);
            i += 2;
            continue;
        }

        let c = line[i..].chars().next().unwrap_or(' ');
        let clen = c.len_utf8();

        if c == '"' || c == '\'' {
            let quote = c;
            let mut j = i + clen;
            let mut escaped = false;
            while j < bytes.len() {
                let ch = line[j..].chars().next().unwrap_or(' ');
                j += ch.len_utf8();
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == quote {
                    break;
                }
            }
            push(job, &line[i..j.min(bytes.len())], GREEN);
            i = j.min(bytes.len());
            continue;
        }

        if c == '#' {
            let mut j = i;
            while j < bytes.len() {
                let ch = line[j..].chars().next().unwrap_or(' ');
                if is_word(ch) || ch == '#' {
                    j += ch.len_utf8();
                } else {
                    break;
                }
            }
            push(job, &line[i..j], VIOLET);
            i = j;
            continue;
        }

        if c.is_ascii_digit() {
            let mut j = i;
            while j < bytes.len() {
                let ch = line[j..].chars().next().unwrap_or(' ');
                if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' {
                    j += ch.len_utf8();
                } else {
                    break;
                }
            }
            push(job, &line[i..j], TEAL);
            i = j;
            continue;
        }

        if is_word(c) {
            let mut j = i;
            while j < bytes.len() {
                let ch = line[j..].chars().next().unwrap_or(' ');
                if is_word(ch) {
                    j += ch.len_utf8();
                } else {
                    break;
                }
            }
            let word = &line[i..j];
            let is_import = word == "import";
            let after_dot = i > 0 && bytes[i - 1] == b'.';
            let color = match lang {
                Lang::Cpp if cpp_keyword(word) => AMBER,
                Lang::Qml if qml_keyword(word) => AMBER,
                Lang::Qml if after_import || after_dot => base,
                _ if word.chars().next().is_some_and(|ch| ch.is_uppercase()) => {
                    if lang == Lang::Qml {
                        AMBER
                    } else {
                        TEAL
                    }
                }
                _ => base,
            };
            push(job, word, color);
            after_import = is_import;
            i = j;
            continue;
        }

        push(job, &line[i..i + clen], base);
        i += clen;
    }
}

pub fn highlight(text: &str, lang: Lang) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let base = match lang {
        Lang::Cpp | Lang::Qml => TEXT,
        Lang::Other => TEXT,
    };
    let mut in_block = false;
    let mut first = true;
    for line in text.split('\n') {
        if !first {
            push(&mut job, "\n", base);
        }
        first = false;
        tokenize_line(&mut job, line, lang, &mut in_block, base);
    }
    job
}

pub fn code_editor(
    ui: &mut egui::Ui,
    text: &mut String,
    lang: Lang,
    caret_line: &mut usize,
    diagnostics: &[Diagnostic],
    breakpoints: &[usize],
    goto: Option<(usize, usize)>,
    find_matches: &[(usize, usize)],
    find_current: Option<usize>,
    focus_goto: bool,
) -> EditorOutput {
    let line_count = text.split('\n').count().max(1);
    let content_h = line_count as f32 * LINE_HEIGHT;

    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let width = ui.available_width().max(480.0);
            let height = content_h.max(ui.available_height());
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());

            let gutter = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top()),
                egui::vec2(GUTTER, height),
            );
            let gutter_response = ui.interact(
                gutter,
                ui.make_persistent_id("editor-gutter"),
                egui::Sense::click(),
            );
            let gutter_line = if gutter_response.clicked() {
                ui.input(|i| i.pointer.interact_pos())
                    .map(|p| line_at(rect.top(), p.y))
                    .filter(|line| (1..=line_count).contains(line))
            } else {
                None
            };

            let active = (*caret_line).clamp(1, line_count);
            let top = rect.top() + (active - 1) as f32 * LINE_HEIGHT;
            let p = ui.painter();
            p.rect_filled(
                Rect::from_min_size(Pos2::new(rect.left(), top), egui::vec2(width, LINE_HEIGHT)),
                0,
                FIELD,
            );
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(rect.left() + 4.0, top + 4.0),
                    egui::vec2(2.0, 14.0),
                ),
                0,
                AMBER,
            );
            for i in 1..=line_count {
                let y = rect.top() + (i - 1) as f32 * LINE_HEIGHT + LINE_HEIGHT / 2.0;
                let color = if i == active { AMBER } else { DIM };
                p.text(
                    Pos2::new(rect.left() + GUTTER - 12.0, y),
                    Align2::RIGHT_CENTER,
                    i.to_string(),
                    theme::mono(11.0),
                    color,
                );
            }

            for line in breakpoints {
                if (1..=line_count).contains(line) {
                    let y = rect.top() + (*line - 1) as f32 * LINE_HEIGHT + LINE_HEIGHT / 2.0;
                    p.circle_filled(Pos2::new(rect.left() + 16.0, y), 4.0, theme::ERROR);
                }
            }

            let edit_rect = Rect::from_min_size(
                Pos2::new(rect.left() + TEXT_LEFT, rect.top()),
                egui::vec2(width - TEXT_LEFT, height),
            );
            let visible_rows = (height / LINE_HEIGHT).ceil().max(1.0) as usize + 1;
            let (changed, caret, caret_index) = ui
                .scope_builder(UiBuilder::new().max_rect(edit_rect), |ui| {
                    ui.style_mut().spacing.item_spacing = egui::vec2(0.0, 0.0);
                    let font: FontId = theme::mono(13.0);
                    let mut layouter =
                        |ui: &egui::Ui, buf: &dyn TextBuffer, wrap: f32| -> std::sync::Arc<egui::Galley> {
                            let mut job = highlight(buf.as_str(), lang);
                            job.wrap.max_width = wrap;
                            ui.ctx().fonts_mut(|f| f.layout_job(job))
                        };
                    let out = TextEdit::multiline(text)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::ZERO)
                        .desired_width(f32::INFINITY)
                        .desired_rows(visible_rows)
                        .font(font)
                        .text_color(TEXT)
                        .layouter(&mut layouter)
                        .show(ui);
                    let mut out = out;
                    let mut caret = (*caret_line, 1);
                    let mut caret_index = None;
                    if let Some(range) = out.cursor_range {
                        if goto.is_none() {
                            let idx = range.primary.index.0;
                            let (line, column) = line_column(text, idx);
                            *caret_line = line;
                            caret = (line, column);
                            caret_index = Some(idx);
                        }
                    }
                    if let Some((line, column)) = goto {
                        let start: usize = text
                            .split('\n')
                            .take(line.saturating_sub(1))
                            .map(|part| part.chars().count() + 1)
                            .sum();
                        let line_len = text
                            .split('\n')
                            .nth(line.saturating_sub(1))
                            .map(|part| part.chars().count())
                            .unwrap_or(0);
                        let index = start + column.saturating_sub(1);
                        let index = index
                            .min(start + line_len)
                            .min(text.chars().count());
                        out.state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::one(
                                egui::text::CCursor::new(index),
                            )));
                        out.state.store(ui.ctx(), out.response.id);
                        // Without focus (find jumps) egui will not scroll to
                        // the caret, so bring the target line into view.
                        if !focus_goto {
                            let target = Rect::from_min_size(
                                Pos2::new(
                                    edit_rect.left(),
                                    rect.top() + (line - 1) as f32 * LINE_HEIGHT,
                                ),
                                egui::vec2(edit_rect.width(), LINE_HEIGHT),
                            );
                            ui.scroll_to_rect(target, Some(egui::Align::Center));
                        }
                        // The find bar keeps the keyboard while open, so
                        // find jumps move the caret without stealing focus.
                        if focus_goto {
                            out.response.request_focus();
                        }
                        *caret_line = line;
                        caret = (line, column);
                        caret_index = Some(index);
                    }
                    if !diagnostics.is_empty() {
                        draw_diagnostics(ui, edit_rect, text, diagnostics);
                    }
                    if !find_matches.is_empty() {
                        draw_find_matches(ui, edit_rect, text, find_matches, find_current);
                    }
                    (out.response.changed(), caret, caret_index)
                })
                .inner;
            let char_width = ui
                .painter()
                .layout_no_wrap("M".to_owned(), theme::mono(13.0), TEXT)
                .size()
                .x
                .max(1.0);
            // Hit-test against the visible viewport, not the full scroll
            // content rect, so hover never fires over adjacent panels.
            let visible = edit_rect.intersect(ui.clip_rect());
            let pointer = ui
                .input(|i| i.pointer.hover_pos())
                .filter(|pos| visible.contains(*pos) && !ui.input(|i| i.pointer.any_down()))
                .map(|pos| {
                    let line = line_at(rect.top(), pos.y).min(line_count);
                    let line_len = text
                        .split('\n')
                        .nth(line.saturating_sub(1))
                        .map(|part| part.chars().count())
                        .unwrap_or(0);
                    let column = (((pos.x - edit_rect.left()) / char_width).floor() as usize + 1)
                        .clamp(1, line_len + 1);
                    (line, column, pos)
                });
            let caret_screen = Some(Pos2::new(
                edit_rect.left() + (caret.1 - 1) as f32 * char_width,
                rect.top() + (caret.0 - 1) as f32 * LINE_HEIGHT + LINE_HEIGHT,
            ));
            EditorOutput {
                changed,
                gutter_line,
                caret,
                caret_index,
                caret_screen,
                pointer,
            }
        })
        .inner
}

fn draw_find_matches(
    ui: &egui::Ui,
    rect: Rect,
    text: &str,
    matches: &[(usize, usize)],
    current: Option<usize>,
) {
    let char_width = ui
        .painter()
        .layout_no_wrap("M".to_owned(), theme::mono(13.0), TEXT)
        .size()
        .x
        .max(1.0);
    let lines: Vec<&str> = text.split('\n').collect();
    // Byte offset of every line start; each hit is then O(log lines).
    let mut line_starts = vec![0usize];
    for (i, b) in text.as_bytes().iter().enumerate() {
        if *b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    let painter = ui.painter();
    let color = Color32::from_rgba_unmultiplied(233, 183, 123, 45);
    let current_color = Color32::from_rgba_unmultiplied(233, 183, 123, 110);
    for (idx, (start, end)) in matches.iter().enumerate() {
        if *end > text.len()
            || !text.is_char_boundary(*start)
            || !text.is_char_boundary(*end)
        {
            continue;
        }
        let line_idx = line_starts.partition_point(|&ls| ls <= *start) - 1;
        if line_idx >= lines.len() {
            continue;
        }
        let column = text[line_starts[line_idx]..*start].chars().count() + 1;
        let end_idx = line_starts.partition_point(|&ls| ls <= *end) - 1;
        let end_column = text[line_starts[end_idx]..*end].chars().count() + 1;
        let chars = lines[line_idx].chars().count();
        let first = column.saturating_sub(1).min(chars);
        let last = if end_idx == line_idx {
            end_column.saturating_sub(1)
        } else {
            chars
        }
        .clamp(first, chars.max(first + 1));
        let y = rect.top() + line_idx as f32 * LINE_HEIGHT;
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left() + first as f32 * char_width, y),
                egui::vec2((last - first) as f32 * char_width, LINE_HEIGHT),
            ),
            0.0,
            if Some(idx) == current {
                current_color
            } else {
                color
            },
        );
    }
}

fn draw_diagnostics(
    ui: &egui::Ui,
    rect: Rect,
    text: &str,
    diagnostics: &[Diagnostic],
) {
    let char_width = ui
        .painter()
        .layout_no_wrap("M".to_owned(), theme::mono(13.0), TEXT)
        .size()
        .x;
    let lines: Vec<&str> = text.split('\n').collect();
    let painter = ui.painter();
    for diagnostic in diagnostics {
        if diagnostic.line == 0 || diagnostic.line > lines.len() {
            continue;
        }
        let line_text = lines[diagnostic.line - 1];
        let chars = line_text.chars().count();
        let start = diagnostic.column.saturating_sub(1).min(chars);
        let end = if diagnostic.end_line == diagnostic.line {
            diagnostic.end_column.saturating_sub(1)
        } else {
            chars
        }
        .clamp(start, chars.max(start + 1));
        let y = rect.top() + (diagnostic.line - 1) as f32 * LINE_HEIGHT + LINE_HEIGHT - 4.0;
        let color = match diagnostic.severity {
            Severity::Error => theme::ERROR,
            Severity::Warning => AMBER,
            Severity::Info | Severity::Hint => TEAL,
        };
        painter.line_segment(
            [
                Pos2::new(rect.left() + start as f32 * char_width, y),
                Pos2::new(rect.left() + end as f32 * char_width, y),
            ],
            Stroke::new(2.0, color),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpp_preprocessor_and_string() {
        let job = highlight("#include \"x.h\"", Lang::Cpp);
        assert!(job.sections.len() >= 2);
        assert_eq!(job.text, "#include \"x.h\"");
    }

    #[test]
    fn highlight_keeps_text_intact() {
        let src = "int main() {\n    return 0;\n}\n";
        let job = highlight(src, Lang::Cpp);
        assert_eq!(job.text, src);
    }

    #[test]
    fn empty_input_is_safe() {
        let job = highlight("", Lang::Cpp);
        assert!(job.text.is_empty());
    }

    #[test]
    fn gutter_line_from_pointer() {
        assert_eq!(line_at(100.0, 100.0), 1);
        assert_eq!(line_at(100.0, 121.0), 1);
        assert_eq!(line_at(100.0, 122.0), 2);
        assert_eq!(line_at(100.0, 99.0), 0);
    }

    #[test]
    fn line_column_from_index() {
        assert_eq!(line_column("ab\ncd", 4), (2, 2));
        assert_eq!(line_column("ab\ncd", 0), (1, 1));
    }
}
