use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Panel {
    Health,
    History,
    Manage,
    Browse,
    Restore,
    Undo,
    Restart,
    Change(usize, bool),
}

fn screen_size(space: Vec2, aspect: f32) -> Vec2 {
    let h = space.y.min(space.x / aspect);
    Vec2::new(h * aspect, h)
}

// 0 failed, 1 working, 2 no result yet, 3 not installed
fn app_group(found: bool, result: &Value) -> usize {
    match result["status"].as_str() {
        Some("error") => 0,
        _ if result["problem"].is_string() => 0,
        _ if !found => 3,
        Some("ok") => 1,
        _ => 2,
    }
}

impl Picker {
    pub(super) fn jump(&mut self, name: &str) {
        self.search.clear();
        self.stars = false;
        self.select(
            self.list
                .iter()
                .position(|t| t["name"] == name)
                .unwrap_or(0),
        );
        self.first = true;
    }
    pub(super) fn load_apps(&mut self, keys: &Value) {
        if let Some(keys) = keys.as_array() {
            for (d, _, on) in &mut self.defs {
                *on = keys.contains(&d["key"]);
            }
        }
    }
    pub(super) fn samples(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let t = match &self.edit {
            Some(edit) => &edit.draft.theme,
            None => &self.list[self.idx],
        };
        let monitor = ui
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(16., 9.));
        // The wallpaper gets up to half the width, without empty space around it in odd shapes.
        let shape = monitor.x / monitor.y;
        let half = width * 0.5 - 6.;
        let height = height.min((half / shape).max(200.));
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
        let size = screen_size(Vec2::new(half, height), shape);
        let screen = egui::Rect::from_min_size(rect.min, size);
        let paint = ui.painter_at(screen);
        paint.rect_filled(screen, 0., color(t, "background"));
        if let Some(tex) = &self.texture {
            let size = tex.resolution_vec2();
            let fill = size * (screen.width() / size.x).max(screen.height() / size.y);
            paint.image(
                tex.id(),
                egui::Rect::from_center_size(screen.center(), fill),
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                Color32::WHITE,
            );
        } else {
            paint.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                if self.wall == 1 {
                    "Keep wallpaper"
                } else if self.pending.is_some() || self.preview_due {
                    "Loading…"
                } else {
                    "No wallpaper preview"
                },
                egui::FontId::proportional(13.),
                color(t, "foreground"),
            );
        }
        let right =
            egui::Rect::from_min_max(egui::pos2(screen.right() + 12., rect.top()), rect.max);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(right));
        let (selected, _) = previews::APPS[self.app_preview];
        egui::ComboBox::from_id_salt("preview")
            .selected_text(selected)
            .show_ui(&mut ui, |ui| {
                for (i, (name, _)) in previews::APPS.iter().enumerate() {
                    ui.selectable_value(&mut self.app_preview, i, *name);
                }
            });
        let r = ui.available_rect_before_wrap();
        let (_, draw) = previews::APPS[self.app_preview];
        draw(&previews::Window {
            paint: ui.painter_at(r),
            area: r,
            theme: t,
        });
        ui.interact(r, ui.scope_id().with("sample"), egui::Sense::hover())
            .on_hover_text(
                "Palette preview. Editor extensions and fonts can change the final appearance.",
            );
    }
    pub(super) fn open_panel(&mut self, panel: Panel) {
        if panel == Panel::Health {
            // Without this the list still opens, as it was after the last look.
            let _ = check::now();
        }
        match history::saved() {
            Ok(p) => self.state = p,
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        }
        if panel == Panel::Health {
            for (d, found, _) in &mut self.defs {
                *found = detected(d);
            }
        }
        self.restarts = reopen::waiting(&self.state);
        self.panel = Some(panel);
    }
    pub(super) fn show_progress(&self, ui: &egui::Ui) {
        let done = self.steps / 2;
        let (part, count) = match self.update_part {
            Some(part) => (part, format!("{:.0}%", part * 100.)),
            None => (
                done as f32 / self.total.max(1) as f32,
                format!("{} of {}", (done + 1).min(self.total), self.total),
            ),
        };
        egui::Modal::new(egui::Id::unique("progress")).show(ui.ctx(), |ui| {
            ui.set_width(360.);
            ui.horizontal(|ui| {
                ui.heading(&self.doing);
                ui.spinner();
            });
            ui.add_space(6.);
            ui.add(egui::ProgressBar::new(part).desired_height(6.).fill(BLUE));
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(count);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(&self.status).truncate());
                    });
                });
            });
        });
    }
    pub(super) fn show_panel(&mut self, ui: &mut egui::Ui) {
        let Some(panel) = self.panel else { return };
        let height = ui.ctx().content_rect().height() * 0.61;
        let modal = egui::Modal::new(egui::Id::unique("library")).show(ui.ctx(), |ui| {
            ui.set_width(620_f32.min(ui.ctx().content_rect().width() - 60.));
            ui.horizontal(|ui| {
                ui.heading(match panel {
                    Panel::Health => "App status",
                    Panel::History => "Recent themes",
                    Panel::Manage => "Theme manager",
                    Panel::Browse => "Get themes",
                    Panel::Restore => "Restore originals?",
                    Panel::Undo => "Undo last change?",
                    Panel::Restart => "Restart these apps?",
                    Panel::Change(_, true) => "Remove theme?",
                    Panel::Change(_, false) => "Update or reinstall theme?",
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        ui.close();
                    }
                });
            });
            ui.separator();
            match panel {
                Panel::Health => {
                    ui.label("Did your last theme change work in each app? This list only reports. It changes nothing.");
                    ui.horizontal_wrapped(|ui| {
                        if !self.restarts.is_empty() && ui.button("Restart apps").clicked() {
                            self.panel = Some(Panel::Restart);
                        }
                        if ui.button("Report a problem").clicked() {
                            match check::report() {
                                Ok(report) => {
                                    ui.ctx().open_url(egui::OpenUrl::new_tab(check::report_url(&report)));
                                    ui.ctx().copy_text(report);
                                }
                                Err(e) => self.status = e.to_string(),
                            }
                        }
                        ui.weak("Opens a filled-in form on GitHub and copies the details. Nothing is posted until you submit it there.");
                    });
                    let mut groups: [Vec<&Value>; 4] = Default::default();
                    for (d, found, _) in &self.defs {
                        groups[app_group(*found, &self.state["health"][d["key"].as_str().unwrap()])].push(d);
                    }
                    egui::ScrollArea::vertical().id_salt("health").max_height(height).show(ui, |ui| {
                        for (i, (title, color, help)) in [
                            ("Needs attention", Color32::LIGHT_RED, "The last change did not work here. This is what is wrong."),
                            ("Working", Color32::LIGHT_GREEN, "The last change finished here."),
                            ("Not themed yet", Color32::LIGHT_YELLOW, "Installed, but Samarchy has no result yet. Tick the app and apply a theme."),
                            ("Not installed", Color32::GRAY, "Samarchy did not find these on this PC. You can ignore them."),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            if groups[i].is_empty() {
                                continue;
                            }
                            ui.add_space(8.);
                            ui.colored_label(color, RichText::new(format!("{title} ({})", groups[i].len())).strong());
                            ui.weak(help);
                            if i > 1 {
                                ui.label(groups[i].iter().map(|d| d["label"].as_str().unwrap()).collect::<Vec<_>>().join(", "));
                                continue;
                            }
                            for d in &groups[i] {
                                let result = &self.state["health"][d["key"].as_str().unwrap()];
                                let message = result["problem"].as_str().or(result["message"].as_str()).unwrap_or_default();
                                let theme = self.list.iter().find(|t| t["name"] == message).map_or(message, |t| t["displayName"].as_str().unwrap());
                                ui.horizontal_wrapped(|ui| {
                                    ui.strong(d["label"].as_str().unwrap());
                                    ui.label(theme);
                                    if let Some(note) = d["note"].as_str() {
                                        ui.weak(note);
                                    }
                                });
                            }
                        }
                    });
                }
                Panel::History => {
                    ui.label("Load a theme, its wallpaper and the apps that succeeded. Apply when ready.");
                    let rows = self.state["history"].as_array().cloned().unwrap_or_default();
                    if rows.is_empty() {
                        ui.weak("Your next theme change will appear here.");
                    }
                    egui::ScrollArea::vertical().id_salt("recent").max_height(height).show(ui, |ui| {
                        for row in rows {
                            let name = row["theme"].as_str().unwrap_or_default();
                            ui.horizontal(|ui| {
                                let installed = self.list.iter().any(|t| t["name"] == name);
                                if ui.add_enabled(installed, egui::Button::new(if installed { "Load" } else { "Unavailable" })).clicked() {
                                    self.jump(name);
                                    self.load_apps(&row["apps"]);
                                    self.choose_wall(row["wallpaper"].as_str().unwrap_or_default());
                                    ui.close();
                                }
                                ui.strong(name);
                                ui.weak(format!(
                                    "{}  {}    ·    {} apps",
                                    row["date"].as_str().unwrap_or_default(),
                                    row["time"].as_str().unwrap_or_default(),
                                    row["apps"].as_array().map_or(0, Vec::len)
                                ));
                            });
                        }
                    });
                }
                Panel::Manage => {
                    if ui.checkbox(&mut self.auto_update, "Update Samarchy automatically").changed()
                        && let Err(e) = updates::set_auto(self.auto_update)
                    {
                        self.auto_update = !self.auto_update;
                        self.status = e.to_string();
                    }
                    let mut only=self.favorites["$random"]==true;
                    if ui.checkbox(&mut only,"Tray and daily random themes use favorites only").changed(){
                        self.favorites["$random"]=json!(only);
                        if let Err(e)=write(data_dir().join("favorites.json"),self.favorites.to_string()){
                            self.favorites["$random"]=json!(!only);self.status=e.to_string();
                        }
                    }
                    ui.label("Themes installed with this version can be updated or removed. Bundled themes and older installs are protected.");
                    egui::ScrollArea::vertical().id_salt("manage").max_height(height).show(ui, |ui| {
                        let mut count = 0;
                        for (i, t) in self.list.iter().enumerate().filter(|(_, t)| t["managed"] == true) {
                            count += 1;
                            ui.horizontal(|ui| {
                                ui.strong(t["displayName"].as_str().unwrap());
                                if ui.button("Update / reinstall").clicked() {
                                    self.panel = Some(Panel::Change(i, false));
                                }
                                if ui.button("Remove").clicked() {
                                    self.panel = Some(Panel::Change(i, true));
                                }
                            });
                            ui.weak(t["source"].as_str().unwrap_or_default());
                            ui.separator();
                        }
                        if count == 0 {
                            ui.weak("No managed themes yet. Use Get themes to add one from GitHub.");
                        }
                    });
                }
                Panel::Browse => self.browse(ui, height),
                Panel::Change(i, remove) => {
                    let t = &self.list[i];
                    let name = t["name"].as_str().unwrap().to_string();
                    let mine = custom::is_mine(t);
                    ui.strong(t["displayName"].as_str().unwrap());
                    ui.label(t["source"].as_str().unwrap_or_default());
                    ui.label("The current folder will be saved in theme-backups. Active themes and themes needed for undo are protected.");
                    if !remove {
                        ui.label("Only the colors and wallpapers are used. Nothing in the theme can run on your PC.");
                    }
                    if ui.button(if remove { "Remove theme" } else { "Download and replace" }).clicked() {
                        let root = self.root.clone();
                        self.reload = true;
                        self.logs.clear();
                        self.status = "Updating library…".into();
                        self.job = Some(thread::spawn(move || if mine { custom::remove(&root, &name) } else if remove { community::remove(&root, &name) } else { community::refresh(&root, &name) }));
                        ui.close();
                    }
                }
                Panel::Restart => {
                    ui.label("They only show the new theme after a restart. Samarchy closes them and opens them again.");
                    ui.strong(labels(&self.restarts));
                    ui.label("Your windows and tabs come back. Private windows, downloads that are still running and text you have not sent do not.");
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            ui.close();
                        }
                        if ui.button("Restart now").clicked() {
                            self.restart_apps();
                            ui.close();
                        }
                    });
                }
                Panel::Restore | Panel::Undo => {
                    let undo = panel == Panel::Undo;
                    let names = self
                        .defs
                        .iter()
                        .filter(|(d, _, on)| {
                            if undo {
                                self.state["undo"]["targets"].get(d["key"].as_str().unwrap()).is_some()
                            } else {
                                *on
                            }
                        })
                        .map(|(d, _, _)| d["label"].as_str().unwrap())
                        .collect::<Vec<_>>();
                    if names.is_empty() {
                        ui.label("No recorded change to undo yet.");
                        return;
                    }
                    ui.label(if undo {
                        "Return these apps to their previous themes. Apps without a recorded theme use their original settings."
                    } else {
                        "Replace the selected apps’ current settings with their saved originals."
                    });
                    ui.strong(names.join(", "));
                    ui.label("Some apps may close or restart. Save your work first.");
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            ui.close();
                        }
                        if ui.button(if undo { "Undo change" } else { "Restore selected apps" }).clicked() {
                            self.apply(!undo, undo);
                            ui.close();
                        }
                    });
                }
            }
        });
        if modal.should_close() {
            self.panel = None;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tabs_and_favorites_filter_selection() {
        let a = json!({"name":"nord","displayName":"Nord","section":"samarchy"});
        let b = json!({"name":"aura","displayName":"Aura","section":"community"});
        let f = json!({"aura":true});
        assert!(!visible(&a, "", "community", false, &f));
        assert!(visible(&b, "", "community", false, &f));
        assert!(visible(&a, "nor", "community", false, &f));
        assert!(!visible(&a, "nor", "community", true, &f));
        assert!(visible(&b, "", "samarchy", true, &f));
        let day = json!({"name":"a","displayName":"A","windows":{"personalizeAppsLight":1}});
        assert!(
            visible(&day, "light", "samarchy", false, &f)
                && !visible(&day, "dark", "samarchy", false, &f)
        );
    }
    #[test]
    fn status_groups_show_failures_and_ignore_skipped_apps() {
        let (ok, error) = (json!({"status":"ok"}), json!({"status":"error"}));
        assert_eq!(app_group(false, &error), 0);
        assert_eq!(app_group(true, &ok), 1);
        assert_eq!(app_group(true, &Value::Null), 2);
        assert_eq!(app_group(false, &ok), 3);
        let late = json!({"status":"ok","problem":"It put its settings back"});
        assert_eq!(app_group(true, &late), 0);
    }
    #[test]
    fn preview_matches_monitor() {
        for aspect in [1.6, 16. / 9., 0.5625, 3.5] {
            let size = screen_size(Vec2::new(510., 200.), aspect);
            assert!((size.x / size.y - aspect).abs() < 0.001);
            assert!(size.x <= 510.01 && size.y <= 200.01);
        }
    }
}
