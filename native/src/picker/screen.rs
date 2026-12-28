//! The parts of the main window.
use super::*;

impl Picker {
    pub(super) fn finish_smoke(&mut self, ui: &egui::Ui) {
        if let Some(path) = env::var_os("SAMARCHY_SCREENSHOT") {
            self.smoke = false;
            let ctx = ui.ctx().clone();
            ui.ctx().request_screenshot(move |image| {
                let bytes: Vec<_> = image.pixels().iter().flat_map(|p| p.to_array()).collect();
                image::save_buffer(
                    path,
                    &bytes,
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        } else {
            ui.send_viewport_cmd(egui::ViewportCommand::Close)
        }
    }

    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        let mut needed = 730.;
        if self.daily {
            needed += 100.;
        }
        if self.update.get().is_some() {
            needed += 45.;
        }
        let one_row = ui.available_width() >= needed;
        ui.horizontal(|ui| {
            ui.weak(env!("CARGO_PKG_VERSION"));
            ui.separator();
            self.daily_change(ui);
            if one_row {
                self.toolbar_buttons(ui);
            }
        });
        if !one_row {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                self.toolbar_buttons(ui)
            });
        }
    }

    fn toolbar_buttons(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            self.update_button(ui);
            if ui.button("GitHub").clicked() {
                let url = "https://github.com/SameerJain/samarchy";
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            for (label, panel) in [
                ("Manage", Panel::Manage),
                ("History", Panel::History),
                ("App status", Panel::Health),
            ] {
                if ui
                    .add_enabled(self.job.is_none(), egui::Button::new(label))
                    .clicked()
                {
                    self.open_panel(panel)
                }
            }
            let install = ui.button("Install theme");
            let menu = egui::Popup::menu(&install)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            menu.show(|ui| {
                ui.label(
                    "Use trusted themes only. They can run Lua and install editor extensions.",
                );
                let url = ui.add(
                    egui::TextEdit::singleline(&mut self.url)
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text("https://github.com/owner/theme")
                        .desired_width(300.),
                );
                if install.clicked() {
                    url.request_focus();
                }
                let ready = self.job.is_none() && !self.url.trim().is_empty();
                if ui
                    .add_enabled(ready, egui::Button::new("Install"))
                    .clicked()
                {
                    let root = self.root.clone();
                    let url = self.url.clone();
                    self.logs.clear();
                    self.reload = true;
                    self.status = "Downloading theme…".into();
                    self.job = Some(thread::spawn(move || community::install(&root, &url)));
                    ui.close()
                }
            });
        });
    }

    fn update_button(&mut self, ui: &mut egui::Ui) {
        let found = self.update.get().cloned();
        let button = match &found {
            Some(_) => {
                egui::Button::new(RichText::new("Update found").color(Color32::BLACK)).fill(BLUE)
            }
            None => egui::Button::new("Update"),
        };
        let help = match &found {
            Some(release) => format!("Install {} and restart Samarchy", release.tag),
            None => "Look for a newer version".into(),
        };
        if !ui
            .add_enabled(self.job.is_none(), button)
            .on_hover_text(help)
            .clicked()
        {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.progress = Some(rx);
        self.update_part = Some(0.);
        self.doing = "Updating Samarchy".into();
        self.logs.clear();
        let root = self.root.clone();
        self.job = Some(thread::spawn(move || {
            updates::update(&root, found, |text, part| {
                let _ = tx.send(Progress::Update(text, part));
            })
        }));
    }

    fn daily_change(&mut self, ui: &mut egui::Ui) {
        let before = self.daily;
        let mut changed = ui
            .checkbox(&mut self.daily, "New random theme every day")
            .changed();
        if self.daily {
            let time = egui::DragValue::new(&mut self.daily_time)
                .range(0..=24 * 60 - 1)
                .custom_formatter(|minute, _| daily::clock(minute as u32))
                .custom_parser(|text| daily::parse(text).map(f64::from))
                .update_while_editing(false);
            ui.label("at");
            let time = ui
                .add(time)
                .on_hover_text("Click to type a time, like 7:30 am or 19:30");
            changed |= time.drag_stopped() || time.changed() && !time.dragged();
        }
        if changed {
            self.status = self.save_daily().unwrap_or_else(|e| {
                self.daily = before;
                e.to_string()
            });
        }
    }

    /// Returns whether Enter was pressed in the search box.
    pub(super) fn theme_list(&mut self, ui: &mut egui::Ui, height: f32) -> bool {
        let mut next = None;
        let initial = self.first;
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .align(egui::Align2::LEFT_CENTER)
                .hint_text("Search, or type light or dark")
                .desired_width(220.),
        );
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if self.first {
            field.request_focus();
            self.first = false
        }

        ui.horizontal(|ui| {
            self.section_tab(ui, 0);
            self.section_tab(ui, 1);
        });
        let count = self
            .list
            .iter()
            .filter(|t| self.favorites[t["name"].as_str().unwrap()] == true)
            .count();
        ui.horizontal(|ui| {
            self.section_tab(ui, 2);
            if ui
                .selectable_label(self.stars, format!("★ Favorites {count}"))
                .clicked()
            {
                self.stars = true;
                self.search.clear();
            }
        });
        let q = self.search.trim().to_lowercase();
        let mut ids: Vec<usize> = self
            .list
            .iter()
            .enumerate()
            .filter(|(_, t)| visible(t, &q, self.section, self.stars, &self.favorites))
            .map(|(i, _)| i)
            .collect();
        ids.sort_by_key(|i| section(&self.list[*i]));
        let saves = self.saves_shown();
        let mut start = None;
        if saves {
            // Newest first, like save files.
            ids.sort_by_key(|i| std::cmp::Reverse(self.list[*i]["saved"].as_i64()));
            if self.edit.is_none() {
                start = self.new_save(ui);
            }
        }
        if !ids.contains(&self.idx) {
            next = ids.first().copied()
        }
        if ids.is_empty() {
            ui.label(if self.stars && count == 0 {
                "Star a theme to save it here."
            } else if self.section == "mine" && q.is_empty() {
                "Nothing saved yet. Start from any theme, change what you like and save it here."
            } else {
                "No matching themes"
            });
        } else if self.panel.is_none()
            && self.progress.is_none()
            && (field.has_focus() || ui.memory(|m| m.focused().is_none()))
        {
            let pos = ids.iter().position(|i| *i == self.idx).unwrap_or(0);
            if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                next = Some(ids[(pos + 1) % ids.len()])
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                next = Some(ids[(pos + ids.len() - 1) % ids.len()])
            }
        }
        egui::ScrollArea::vertical()
            .id_salt(("themes", self.section, self.stars))
            .max_height(if saves { height - 155. } else { height - 117. })
            .show(ui, |ui| {
                let mut last = None;
                for i in ids {
                    if saves {
                        let card = self.save_card(ui, i);
                        if card.clicked() {
                            next = Some(i)
                        }
                        if next == Some(i) || initial && self.idx == i {
                            card.scroll_to_me(None)
                        }
                        continue;
                    }
                    let t = &self.list[i];
                    let group = section(t);
                    if !q.is_empty() && last != Some(group) {
                        ui.strong(palette::SECTIONS[group].1);
                        last = Some(group)
                    }
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(32., 16.), egui::Sense::hover());
                        for (j, k) in ["background", "accent", "green", "red"].iter().enumerate() {
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    rect.min + Vec2::new(j as f32 * 8., 0.),
                                    Vec2::new(8., 16.),
                                ),
                                1.,
                                color(t, k),
                            );
                        }
                        let r =
                            ui.selectable_label(i == self.idx, t["displayName"].as_str().unwrap());
                        if r.clicked() {
                            next = Some(i)
                        }
                        if initial && self.idx == i {
                            r.scroll_to_me_animation(None, egui::style::ScrollAnimation::none())
                        } else if next == Some(i) {
                            r.scroll_to_me(None)
                        }
                    });
                }
            });
        if let Some(i) = start.or(next) {
            self.select(i)
        }
        if start.is_some() {
            self.start_edit(true);
        }
        enter
    }

    pub(super) fn theme_details(&mut self, ui: &mut egui::Ui, height: f32) {
        let width = ui.available_width();
        // Too short for everything, so all of it scrolls together.
        if height < 340. {
            egui::ScrollArea::vertical()
                .id_salt("details")
                .max_height(height)
                .show(ui, |ui| {
                    self.theme_parts(ui, width - 14., 150., f32::INFINITY)
                });
        } else {
            self.theme_parts(ui, width, height * 0.39, height);
        }
    }

    fn theme_parts(&mut self, ui: &mut egui::Ui, width: f32, samples: f32, height: f32) {
        ui.set_max_width(width);
        let top = ui.cursor().top();
        let left = |ui: &egui::Ui| (height - (ui.cursor().top() - top)).max(60.);
        if self.edit.is_some() {
            self.edit_header(ui);
            self.samples(ui, width, samples);
            self.edit_colors(ui, width, left);
            return;
        }
        self.theme_header(ui);
        self.samples(ui, width, samples);
        self.wallpaper_choice(ui);
        self.app_choice(ui, width, left);
    }

    fn theme_header(&mut self, ui: &mut egui::Ui) {
        let mut next = None;
        let mut edit = None;
        let mut delete = false;
        let title = |t: &Value| {
            egui::Label::new(RichText::new(t["displayName"].as_str().unwrap()).heading()).truncate()
        };
        let narrow = ui.available_width() < 420.;
        if narrow {
            ui.add(title(&self.list[self.idx]));
        }
        ui.horizontal_wrapped(|ui| {
            let t = &self.list[self.idx];
            let name = t["name"].as_str().unwrap();
            let fav = self.favorites[name] == true;
            if ui
                .selectable_label(fav, if fav { "★ Starred" } else { "☆ Favorite" })
                .clicked()
            {
                self.favorites[name] = json!(!fav);
                if let Err(e) = write(
                    data_dir().join("favorites.json"),
                    self.favorites.to_string(),
                ) {
                    self.favorites[name] = json!(fav);
                    self.status = e.to_string();
                }
            }
            let q = self.search.trim().to_lowercase();
            if ui
                .button("Random")
                .on_hover_text("Choose from the visible themes")
                .clicked()
            {
                next = (0..self.list.len())
                    .filter(|i| {
                        *i != self.idx
                            && visible(
                                &self.list[*i],
                                &q,
                                self.section,
                                self.stars,
                                &self.favorites,
                            )
                    })
                    .collect::<Vec<_>>()
                    .choose(&mut rand::thread_rng())
                    .copied();
                if next.is_none() {
                    self.status = "No other matching theme".into();
                }
            }
            if self.job.is_none() {
                if custom::is_mine(t) {
                    edit = ui.button("Edit").clicked().then_some(false);
                    if ui.button("Duplicate").clicked() {
                        edit = Some(true);
                    }
                    delete = ui.button("Delete").clicked();
                } else if ui
                    .button("Customize")
                    .on_hover_text("Make your own version of this theme")
                    .clicked()
                {
                    edit = Some(true);
                }
            }
            if !narrow {
                ui.add(title(t));
            }
        });
        if let Some(i) = next {
            self.select(i)
        }
        if let Some(copy) = edit {
            self.start_edit(copy)
        }
        if delete {
            self.open_panel(Panel::Change(self.idx, true))
        }
    }

    fn section_tab(&mut self, ui: &mut egui::Ui, i: usize) {
        let (key, label) = palette::SECTIONS[i];
        let n = self.list.iter().filter(|t| t["section"] == key).count();
        if ui
            .selectable_label(!self.stars && self.section == key, format!("{label} {n}"))
            .clicked()
        {
            self.section = key;
            self.stars = false;
            self.search.clear();
        }
    }

    fn wallpaper_choice(&mut self, ui: &mut egui::Ui) {
        let mut custom_changed = false;
        let before = self.wall;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("wallpaper")
                .width(200_f32.min(ui.available_width() * 0.5))
                .selected_text(match self.wall {
                    0 => "Theme wallpaper".into(),
                    1 => "Keep wallpaper".into(),
                    i => self.walls[i - 2]
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.wall, 0, "Theme wallpaper");
                    ui.selectable_value(&mut self.wall, 1, "Keep wallpaper");
                    for (i, p) in self.walls.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.wall,
                            i + 2,
                            p.file_name().unwrap().to_string_lossy(),
                        );
                    }
                });
            custom_changed = ui
                .add(
                    egui::TextEdit::singleline(&mut self.custom)
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text("Custom image path"),
                )
                .changed();
        });
        if self.wall != before {
            self.custom.clear()
        }
        if custom_changed {
            self.wall = 0
        }
        if self.wall != before || custom_changed {
            self.preview()
        }
    }

    fn app_choice(&mut self, ui: &mut egui::Ui, width: f32, left: impl Fn(&egui::Ui) -> f32) {
        ui.horizontal_wrapped(|ui| {
            let count = self.defs.iter().filter(|a| a.2).count();
            ui.strong(format!(
                "{count} app{} selected",
                if count == 1 { "" } else { "s" }
            ));
            if ui.button("Select detected").clicked() {
                for (_, found, on) in &mut self.defs {
                    *on = *found
                }
            }
            if ui.button("Clear").clicked() {
                for a in &mut self.defs {
                    a.2 = false
                }
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("apps")
            .max_height(left(ui))
            .show(ui, |ui| {
                let cols = (width / 190.).floor().max(1.) as usize;
                for row in self.defs.chunks_mut(cols) {
                    ui.columns(cols, |uis| {
                        for (ui, (d, found, on)) in uis.iter_mut().zip(row) {
                            let label = d["label"].as_str().unwrap();
                            ui.checkbox(
                                on,
                                if *found {
                                    label.into()
                                } else {
                                    RichText::new(label).weak()
                                },
                            )
                            .on_hover_text(format!(
                                "{} {}",
                                if *found { "Detected." } else { "Not detected." },
                                d["note"].as_str().unwrap_or("")
                            ));
                        }
                    })
                }
            });
    }

    pub(super) fn actions(&mut self, ui: &mut egui::Ui, enter: bool, narrow: bool) {
        ui.horizontal(|ui| {
            let busy = self.job.is_some();
            if busy {
                ui.spinner();
            }
            let ready = !busy && self.defs.iter().any(|a| a.2);
            let valid = visible(
                &self.list[self.idx],
                &self.search.trim().to_lowercase(),
                self.section,
                self.stars,
                &self.favorites,
            ) && self.panel.is_none();
            if ui
                .add_enabled(
                    ready && valid,
                    egui::Button::new(RichText::new("Apply theme").color(Color32::BLACK))
                        .fill(BLUE),
                )
                .clicked()
                || ready && valid && enter
            {
                self.apply(false, false)
            }
            if ui
                .add_enabled(ready, egui::Button::new("Restore originals"))
                .clicked()
            {
                self.open_panel(Panel::Restore)
            }
            if ui
                .add_enabled(!busy, egui::Button::new("Undo last change"))
                .clicked()
            {
                self.open_panel(Panel::Undo)
            }
            if !self.logs.is_empty() {
                ui.menu_button("Details", |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(240.)
                        .show(ui, |ui| {
                            ui.label(&self.logs);
                        });
                });
            }
            if !narrow {
                self.show_status(ui);
            }
        });
    }

    pub(super) fn show_status(&self, ui: &mut egui::Ui) {
        ui.add(egui::Label::new(&self.status).truncate())
            .on_hover_text(&self.status);
    }
}
