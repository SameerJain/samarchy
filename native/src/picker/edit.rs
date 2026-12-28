//! The theme editor. It takes the place of the wallpaper and app choices while it's open.
use super::*;
use crate::custom::{self, COLORS, Draft};

/// The first colors in the list are for the window, the rest are for terminals and code.
const MAIN: usize = 6;

pub(super) struct Editor {
    pub(super) draft: Draft,
    from: String,
    /// The color code being typed, before it's complete.
    typing: Option<(usize, String)>,
}

/// Reads a color code like #1a2b3c, with or without the #.
fn hex(text: &str) -> Option<String> {
    let code = text.trim().trim_start_matches('#');
    (code.len() == 6 && code.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("#{}", code.to_ascii_lowercase()))
}

impl Picker {
    pub(super) fn start_edit(&mut self, copy: bool) {
        let t = &self.list[self.idx];
        let draft = if copy {
            Draft::copy(t, &self.list)
        } else {
            Draft::edit(t)
        };
        let from = t["name"].as_str().unwrap().to_owned();
        self.load_walls(&from);
        self.preview();
        self.status = "Click a theme on the left to take colors or a wallpaper from it".into();
        self.edit = Some(Editor {
            draft,
            from,
            typing: None,
        });
    }

    fn close_edit(&mut self, name: &str) {
        self.edit = None;
        self.jump(name);
    }

    pub(super) fn edit_header(&mut self, ui: &mut egui::Ui) {
        let Some(edit) = &mut self.edit else { return };
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Theme name");
            ui.add(
                egui::TextEdit::singleline(&mut edit.draft.title)
                    .align(egui::Align2::LEFT_CENTER)
                    .char_limit(40)
                    .desired_width(230.),
            )
            .labelled_by(label.id);
            if !palette::readable(&edit.draft.theme) {
                ui.colored_label(
                    Color32::LIGHT_YELLOW,
                    "Text is hard to read on this background",
                );
            }
        });
    }

    pub(super) fn edit_colors(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        left: impl Fn(&egui::Ui) -> f32,
    ) {
        let Some(edit) = &mut self.edit else { return };
        let from = &self.list[self.idx];
        let mut walls = false;
        ui.horizontal_wrapped(|ui| {
            let title = from["displayName"].as_str().unwrap();
            ui.label(format!("Take from {title}:"))
                .on_hover_text("Click any theme on the left to take parts from it");
            if ui.button("Main colors").clicked() {
                edit.draft.mix(from, &COLORS[..MAIN]);
            }
            if ui.button("Terminal colors").clicked() {
                edit.draft.mix(from, &COLORS[MAIN..]);
            }
            walls = ui.button("Wallpaper").clicked();
        });
        egui::ScrollArea::vertical()
            .id_salt("colors")
            .max_height(left(ui))
            .show(ui, |ui| {
                let cols = (width / 230.).floor().max(1.) as usize;
                for (part, label) in [(0..MAIN, "Main"), (MAIN..COLORS.len(), "Terminal and code")]
                {
                    ui.weak(label);
                    for row in part.collect::<Vec<_>>().chunks(cols) {
                        ui.columns(cols, |uis| {
                            for (ui, i) in uis.iter_mut().zip(row) {
                                edit.color(ui, *i);
                            }
                        });
                    }
                }
            });
        if walls {
            let name = from["name"].as_str().unwrap().to_owned();
            edit.draft.walls = name.clone();
            self.load_walls(&name);
            self.preview();
        }
    }

    pub(super) fn edit_actions(&mut self, ui: &mut egui::Ui, narrow: bool) {
        ui.horizontal(|ui| {
            let save = egui::Button::new(RichText::new("Save theme").color(Color32::BLACK));
            let save = ui.add(save.fill(BLUE)).clicked();
            let cancel = ui.button("Cancel").clicked();
            if !narrow {
                self.show_status(ui);
            }
            let Some(edit) = &self.edit else { return };
            if cancel {
                let from = edit.from.clone();
                self.status.clear();
                self.close_edit(&from);
            } else if save {
                let title = edit.draft.title.trim().to_owned();
                let saved = custom::save(&self.root, &edit.draft)
                    .and_then(|name| Ok((name, themes(&self.root)?)));
                self.status = match saved {
                    Ok((name, list)) => {
                        self.list = list;
                        self.thumbs.remove(&name);
                        self.close_edit(&name);
                        format!("Saved {title}. Click Apply theme to use it")
                    }
                    Err(e) => format!("{e:#}"),
                };
            }
        });
    }
}

impl Editor {
    fn color(&mut self, ui: &mut egui::Ui, i: usize) {
        let (key, _, label) = COLORS[i];
        let theme = &mut self.draft.theme;
        let now = theme[key].as_str().unwrap().to_owned();
        let mut picked = None;
        ui.horizontal(|ui| {
            let mut rgb = palette::rgb(&now);
            if ui
                .color_edit_button_srgb(&mut rgb)
                .on_hover_text(label)
                .changed()
            {
                let [r, g, b] = rgb;
                picked = Some(format!("#{r:02x}{g:02x}{b:02x}"));
            }
            let mut text = match &self.typing {
                Some((at, text)) if *at == i => text.clone(),
                _ => now.clone(),
            };
            let field = ui.add(
                egui::TextEdit::singleline(&mut text)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(76.),
            );
            ui.add(egui::Label::new(label).truncate());
            if field.changed() {
                picked = hex(&text);
                self.typing = Some((i, text));
            }
            if field.lost_focus() {
                self.typing = None;
            }
        });
        if let Some(color) = picked.filter(|c| *c != now) {
            theme[key] = json!(color);
            palette::shades(theme);
        }
    }
}

#[test]
fn reads_color_codes() {
    assert_eq!(hex(" 1A2b3c ").as_deref(), Some("#1a2b3c"));
    assert_eq!(hex("#1a2b3c").as_deref(), Some("#1a2b3c"));
    for bad in ["", "#12345", "#12345g", "1234567", "ééé"] {
        assert_eq!(hex(bad), None);
    }
}
