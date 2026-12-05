use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, TextBuffer, TextEdit, UiBuilder,
};

use crate::model::Lang;
use crate::theme::{self, AMBER, DIM, FIELD, GREEN, TEAL, TEXT, VIOLET};

const LINE_HEIGHT: f32 = 22.0;
const GUTTER: f32 = 48.0;
const TEXT_LEFT: f32 = 60.0;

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

pub fn code_editor(ui: &mut egui::Ui, text: &mut String, lang: Lang, caret_line: &mut usize) -> bool {
    let line_count = text.split('\n').count().max(1);
    let content_h = line_count as f32 * LINE_HEIGHT;

    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let width = ui.available_width().max(480.0);
            let height = content_h.max(ui.available_height());
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());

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

            let edit_rect = Rect::from_min_size(
                Pos2::new(rect.left() + TEXT_LEFT, rect.top()),
                egui::vec2(width - TEXT_LEFT, height),
            );
            let visible_rows = (height / LINE_HEIGHT).ceil().max(1.0) as usize + 1;
            ui.scope_builder(UiBuilder::new().max_rect(edit_rect), |ui| {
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
                if let Some(range) = out.cursor_range {
                    let idx = range.primary.index.0;
                    *caret_line =
                        text.chars().take(idx).filter(|c| *c == '\n').count() + 1;
                }
                out.response.changed()
            })
            .inner
        })
        .inner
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
}
