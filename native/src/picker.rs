use super::*;
use eframe::egui::{self, Color32, RichText, Vec2};
use rand::seq::SliceRandom;
use std::{sync::mpsc, thread, time::Duration};

fn detected(d: &Value) -> bool {
    if let Some(key) = d["registry"].as_str() {
        return winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(key)
            .is_ok();
    }
    if let Some(name) = d["command"].as_str() {
        return env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .filter(|d| d.is_absolute())
            .any(|dir| {
                ["exe", "cmd", "bat"]
                    .iter()
                    .any(|ext| dir.join(format!("{name}.{ext}")).is_file())
            });
    }
    d["paths"].as_array().is_none_or(|paths| {
        paths.iter().any(|p| {
            let path = p.as_str().unwrap();
            let path = Path::new(path);
            if path.is_absolute() {
                return path.exists();
            }
            let mut parts = path.components();
            env::var_os(parts.next().unwrap().as_os_str())
                .is_some_and(|base| PathBuf::from(base).join(parts.as_path()).exists())
        })
    })
}
fn color(t: &Value, k: &str) -> Color32 {
    Color32::from_hex(t[k].as_str().unwrap()).unwrap()
}
fn matches(t: &Value, q: &str) -> bool {
    ["displayName", "name"]
        .iter()
        .any(|k| t[*k].as_str().unwrap().to_lowercase().contains(q))
}
fn wallpapers(dir: PathBuf) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            matches!(
                p.extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase()
                    .as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp"
            )
        })
        .collect();
    files.sort_by_cached_key(|p| p.to_string_lossy().to_lowercase());
    files
}
mod panels;
use panels::Panel;
fn visible(t: &Value, q: &str, fan: bool, stars: bool, favs: &Value) -> bool {
    matches(t, q)
        && if stars {
            favs[t["name"].as_str().unwrap()] == true
        } else {
            !q.is_empty() || (t["section"] == "community") == fan
        }
}
struct Picker {
    state: Value,
    favorites: Value,
    stars: bool,
    panel: Option<Panel>,
    reload: bool,
    example: bool,
    theme_walls: usize,
    root: PathBuf,
    list: Vec<Value>,
    idx: usize,
    search: String,
    fan: bool,
    defs: Vec<(Value, bool, bool)>,
    daily: bool,
    status: String,
    logs: String,
    url: String,
    custom: String,
    walls: Vec<PathBuf>,
    wall: usize,
    texture: Option<egui::TextureHandle>,
    preview_due: Option<std::time::Instant>,
    pending: Option<mpsc::Receiver<Result<egui::ColorImage>>>,
    job: Option<thread::JoinHandle<Result<String>>>,
    progress: Option<mpsc::Receiver<String>>,
    doing: String,
    steps: usize,
    total: usize,
    splash: Option<splash::Splash>,
    smoke: bool,
    first: bool,
}
impl Picker {
    fn select(&mut self, i: usize) {
        self.idx = i;
        self.fan = self.list[i]["section"] == "community";
        self.wall = 0;
        self.custom.clear();
        let dir = self
            .root
            .join("themes")
            .join(self.list[i]["name"].as_str().unwrap());
        self.walls = wallpapers(dir.join("backgrounds"));
        if self.walls.is_empty() && dir.join("preview.png").exists() {
            self.walls.push(dir.join("preview.png"))
        }
        self.theme_walls = self.walls.len();
        if let Ok(dir) = known_folder(windows_sys::Win32::UI::Shell::CSIDL_MYPICTURES) {
            self.walls.extend(wallpapers(dir));
        }
        self.choose_wall(&history::wallpaper(
            &self.state,
            self.list[i]["name"].as_str().unwrap(),
        ));
    }
    fn choose_wall(&mut self, w: &str) {
        self.custom.clear();
        self.wall = if w.eq_ignore_ascii_case("keep") {
            1
        } else if !w.is_empty() && Path::new(w).is_file() {
            if let Some(i) = self.walls.iter().position(|p| p == Path::new(w)) {
                i + 2
            } else {
                self.custom = w.into();
                0
            }
        } else {
            0
        };
        self.preview()
    }
    fn preview(&mut self) {
        self.texture = None;
        self.preview_due = Some(std::time::Instant::now() + Duration::from_millis(70));
    }
    fn decode(&mut self) {
        self.preview_due = None;
        if self.wall == 1 || (self.wall == 0 && self.custom.is_empty() && self.theme_walls == 0) {
            return;
        }
        let path = if !self.custom.is_empty() {
            PathBuf::from(&self.custom)
        } else if let Some(p) = self.walls.get(self.wall.saturating_sub(2)) {
            p.clone()
        } else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        thread::spawn(move || {
            let _ = tx.send((|| {
                let im = image::open(path)?.thumbnail(1200, 650).to_rgba8();
                Ok(egui::ColorImage::from_rgba_unmultiplied(
                    [im.width() as usize, im.height() as usize],
                    &im,
                ))
            })());
        });
    }
    fn apply(&mut self, restore: bool, undo: bool) {
        let keys: Vec<_> = self
            .defs
            .iter()
            .filter(|(_, _, on)| *on)
            .map(|(d, _, _)| d["key"].as_str().unwrap().to_owned())
            .collect();
        let reopen: Vec<_> = self
            .defs
            .iter()
            .filter(|(d, found, on)| *on && *found && d["restart"] == true)
            .map(|(d, _, _)| d["label"].as_str().unwrap().to_owned())
            .collect();
        let root = self.root.clone();
        let name = self.list[self.idx]["name"].as_str().unwrap().to_owned();
        let wall = match self.wall {
            1 => "keep".into(),
            0 => self.custom.clone(),
            i => self.walls[i - 2].display().to_string(),
        };
        let (tx, rx) = mpsc::channel();
        self.progress = Some(rx);
        self.steps = 0;
        self.total = keys.len();
        self.doing = if undo {
            self.total = self.state["undo"]["targets"]
                .as_object()
                .map_or(0, |t| t.len());
            "Undoing the last change".into()
        } else if restore {
            "Restoring originals".into()
        } else {
            let label = self.list[self.idx]["displayName"].as_str().unwrap();
            format!("Applying {label}")
        };
        let expected = undo.then(|| self.state["undo"].clone());
        self.logs.clear();
        self.job = Some(thread::spawn(move || {
            let report = |s: &str| {
                let _ = tx.send(s.to_owned());
            };
            if undo {
                return history::undo(&root, expected, report);
            }
            change(
                &root,
                &name,
                Some(&keys),
                Some(&wall),
                restore,
                false,
                report,
            )?;
            let done = if restore {
                "Restore finished".into()
            } else {
                format!("Applied {name}")
            };
            Ok(if reopen.is_empty() {
                done
            } else {
                format!("{done}. Reopen {} to finish", reopen.join(", "))
            })
        }));
    }
    fn save_daily(&self) -> Result<()> {
        let path = data_dir().join("app.json");
        let mut p = prefs(&path)?;
        p["changeDaily"] = json!(self.daily);
        if self.daily {
            tray::startup(true)?;
            p["lastDailyDate"] = json!(chrono::Local::now().format("%Y-%m-%d").to_string())
        }
        write(path, p.to_string())
    }
    fn poll(&mut self, ui: &egui::Ui) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                result => {
                    self.pending = None;
                    if self.preview_due.is_none() {
                        match result
                            .unwrap_or_else(|_| Err(anyhow::anyhow!("Image decoder stopped")))
                        {
                            Ok(im) => {
                                self.texture =
                                    Some(ui.ctx().load_texture("wallpaper", im, Default::default()))
                            }
                            Err(e) => self.status = format!("Preview unavailable · {e}"),
                        }
                    }
                }
            }
        }
        if self.pending.is_none()
            && self
                .preview_due
                .is_some_and(|time| time <= std::time::Instant::now())
        {
            self.decode();
        }
        if let Some(rx) = &self.progress {
            for s in rx.try_iter() {
                // Each app reports twice: when it starts, then its result.
                if self.steps.is_multiple_of(2) {
                    self.status = s.clone();
                }
                self.steps += 1;
                self.logs.push_str(&format!("{s}\n"))
            }
        }
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            let result = self
                .job
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Worker stopped")));
            if let Some(rx) = self.progress.take() {
                for s in rx.try_iter() {
                    self.logs.push_str(&format!("{s}\n"));
                }
            }
            self.status = match result.and_then(|msg| {
                self.state = prefs(data_dir().join("picker.json"))?;
                if self.reload {
                    let name = msg
                        .strip_prefix("Installed ")
                        .unwrap_or_else(|| self.list[self.idx]["name"].as_str().unwrap())
                        .to_owned();
                    self.list = themes(&self.root)?;
                    self.jump(&name);
                } else if msg.starts_with("Undid") {
                    self.jump(&selected(&self.state).to_owned());
                    self.load_apps(&self.state["apps"].clone());
                }
                Ok(msg)
            }) {
                Ok(msg) => {
                    // The space matters: updating a theme says "Updated <name>".
                    if msg.starts_with("Updated to ")
                        && std::process::Command::new(self.root.join(updates::EXE))
                            .arg("--restart")
                            .spawn()
                            .is_ok()
                    {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    msg
                }
                Err(e) => {
                    self.logs.push_str(&format!("{e:#}"));
                    format!("{e:#}")
                        .lines()
                        .next()
                        .unwrap_or("See details")
                        .into()
                }
            };
        }
        if self.job.is_none() {
            self.reload = false;
        }
        if self.job.is_some() || self.pending.is_some() || self.preview_due.is_some() || self.smoke
        {
            ui.ctx().request_repaint_after(Duration::from_millis(50))
        }
    }
}
impl eframe::App for Picker {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.poll(ui);
        // The window appears once the first frame is drawn.
        if ui.ctx().cumulative_frame_nr() > 0 {
            self.splash = None;
        }
        if self.job.is_some() && ui.input(|i| i.viewport().close_requested()) {
            ui.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if self.smoke
            && !self.first
            && self.pending.is_none()
            && self.preview_due.is_none()
            && ui.ctx().cumulative_frame_nr() > 3
        {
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
        egui::CentralPanel::default()
            .frame(frame())
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10., 9.);
                ui.spacing_mut().interact_size.y = 28.;
                ui.horizontal(|ui| {
                    ui.weak(env!("CARGO_PKG_VERSION"));
                    ui.separator();
                    if ui.checkbox(&mut self.daily, "New random theme every day").changed() {
                        self.status = match self.save_daily() {
                            Ok(()) => if self.daily { "Daily changes start tomorrow" } else { "Daily changes off" }.into(),
                            Err(e) => {
                                self.daily = !self.daily;
                                e.to_string()
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(self.job.is_none(), egui::Button::new("Update")).clicked() {
                            let root = self.root.clone();
                            self.logs.clear();
                            self.status = "Checking GitHub…".into();
                            self.job = Some(thread::spawn(move || updates::update(&root)))
                        }
                        for (label, panel) in [("Manage", Panel::Manage), ("History", Panel::History), ("App status", Panel::Health)] {
                            if ui.add_enabled(self.job.is_none(), egui::Button::new(label)).clicked() {
                                self.open_panel(panel)
                            }
                        }
                        let install = ui.button("Install theme");
                        let menu = egui::Popup::menu(&install).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                        menu.show(|ui| {
                            ui.label("Use trusted themes only. They can run Lua and install editor extensions.");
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
                            if ui.add_enabled(ready, egui::Button::new("Install")).clicked() {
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
                });
                ui.separator();
                let height = ui.available_height() - 58.;
                let mut next = None;
                let initial = self.first;
                let mut enter = false;
                let prior = self.wall;
                let mut custom_changed = false;
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(225., height), egui::Layout::top_down(egui::Align::Min), |ui| {
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut self.search)
                                .align(egui::Align2::LEFT_CENTER)
                                .hint_text("Search themes")
                                .desired_width(220.),
                        );
                        enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if self.first {
                            field.request_focus();
                            self.first = false
                        }

                        ui.horizontal(|ui| {
                            for (fan, label) in [(false, "Samarchy"), (true, "Community")] {
                                let n = self.list.iter().filter(|t| (t["section"] == "community") == fan).count();
                                if ui.selectable_label(!self.stars && self.fan == fan, format!("{label} {n}")).clicked() {
                                    self.fan = fan;
                                    self.stars = false;
                                    self.search.clear();
                                }
                            }
                        });
                        let count = self.list.iter().filter(|t| self.favorites[t["name"].as_str().unwrap()] == true).count();
                        if ui.selectable_label(self.stars, format!("★ Favorites  {count}")).clicked() {
                            self.stars = true;
                            self.search.clear();
                        }
                        let q = self.search.trim().to_lowercase();
                        let mut ids: Vec<usize> = self
                            .list
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| visible(t, &q, self.fan, self.stars, &self.favorites))
                            .map(|(i, _)| i)
                            .collect();
                        ids.sort_by_key(|i| self.list[*i]["section"] == "community");
                        if !ids.contains(&self.idx) {
                            next = ids.first().copied()
                        }
                        if ids.is_empty() {
                            ui.label(if self.stars && count == 0 { "Star a theme to save it here." } else { "No matching themes" });
                        } else if self.panel.is_none() && self.progress.is_none() && (field.has_focus() || ui.memory(|m| m.focused().is_none())) {
                            let pos = ids.iter().position(|i| *i == self.idx).unwrap_or(0);
                            if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                                next = Some(ids[(pos + 1) % ids.len()])
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                                next = Some(ids[(pos + ids.len() - 1) % ids.len()])
                            }
                        }
                        egui::ScrollArea::vertical().id_salt(("themes", self.fan, self.stars)).max_height(height - 117.).show(ui, |ui| {
                            let mut last = None;
                            for i in ids {
                                let t = &self.list[i];
                                let fan = t["section"] == "community";
                                if !q.is_empty() && last != Some(fan) {
                                    ui.strong(if fan { "Community" } else { "Samarchy" });
                                    last = Some(fan)
                                }
                                ui.horizontal(|ui| {
                                    let (rect, _) = ui.allocate_exact_size(Vec2::new(32., 16.), egui::Sense::hover());
                                    for (j, k) in ["background", "accent", "green", "red"].iter().enumerate() {
                                        ui.painter()
                                            .rect_filled(egui::Rect::from_min_size(rect.min + Vec2::new(j as f32 * 8., 0.), Vec2::new(8., 16.)), 1., color(t, k));
                                    }
                                    let r = ui.selectable_label(i == self.idx, t["displayName"].as_str().unwrap());
                                    if r.clicked() {
                                        next = Some(i)
                                    }
                                    if next == Some(i) || initial && self.idx == i {
                                        r.scroll_to_me(None)
                                    }
                                });
                            }
                        });
                    });
                    if let Some(i) = next.take() {
                        self.select(i)
                    }

                    let width = ui.available_width();
                    ui.allocate_ui_with_layout(Vec2::new(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            let t = &self.list[self.idx];
                            let name = t["name"].as_str().unwrap();
                            let fav = self.favorites[name] == true;
                            if ui.selectable_label(fav, if fav { "★ Starred" } else { "☆ Favorite" }).clicked() {
                                self.favorites[name] = json!(!fav);
                                if let Err(e) = write(data_dir().join("favorites.json"), self.favorites.to_string()) {
                                    self.favorites[name] = json!(fav);
                                    self.status = e.to_string();
                                }
                            }
                            let q = self.search.trim().to_lowercase();
                            if ui.button("Random").on_hover_text("Choose from the visible themes").clicked() {
                                next = (0..self.list.len())
                                    .filter(|i| *i != self.idx && visible(&self.list[*i], &q, self.fan, self.stars, &self.favorites))
                                    .collect::<Vec<_>>()
                                    .choose(&mut rand::thread_rng())
                                    .copied();
                                if next.is_none() {
                                    self.status = "No other matching theme".into();
                                }
                            }
                            ui.add(egui::Label::new(RichText::new(t["displayName"].as_str().unwrap()).heading()).truncate());
                        });
                        self.samples(ui, width, height * 0.39);
                        let before = self.wall;
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("wallpaper")
                                .width(200.)
                                .selected_text(match self.wall {
                                    0 => "Theme wallpaper".into(),
                                    1 => "Keep wallpaper".into(),
                                    i => self.walls[i - 2].file_name().unwrap().to_string_lossy().into_owned(),
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.wall, 0, "Theme wallpaper");
                                    ui.selectable_value(&mut self.wall, 1, "Keep wallpaper");
                                    for (i, p) in self.walls.iter().enumerate() {
                                        ui.selectable_value(&mut self.wall, i + 2, p.file_name().unwrap().to_string_lossy());
                                    }
                                });
                            custom_changed = ui
                                .add(egui::TextEdit::singleline(&mut self.custom).align(egui::Align2::LEFT_CENTER).hint_text("Custom image path"))
                                .changed();
                        });
                        if self.wall != before {
                            self.custom.clear()
                        }
                        ui.horizontal(|ui| {
                            let count = self.defs.iter().filter(|a| a.2).count();
                            ui.strong(format!("{count} app{} selected", if count == 1 { "" } else { "s" }));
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
                        egui::ScrollArea::vertical().id_salt("apps").max_height(height * 0.61 - 129.).show(ui, |ui| {
                            let cols = (width / 190.).floor().max(1.) as usize;
                            for row in self.defs.chunks_mut(cols) {
                                ui.columns(cols, |uis| {
                                    for (ui, (d, found, on)) in uis.iter_mut().zip(row) {
                                        let label = d["label"].as_str().unwrap();
                                        ui.checkbox(on, if *found { label.into() } else { RichText::new(label).weak() }).on_hover_text(format!(
                                            "{} {}",
                                            if *found { "Detected." } else { "Not detected." },
                                            d["note"].as_str().unwrap_or("")
                                        ));
                                    }
                                })
                            }
                        });
                    });
                });
                if let Some(i) = next
                    && i != self.idx
                {
                    self.select(i)
                }
                if custom_changed {
                    self.wall = 0
                }
                if prior != self.wall || custom_changed {
                    self.preview()
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let busy = self.job.is_some();
                    if busy {
                        ui.spinner();
                    }
                    let ready = !busy && self.defs.iter().any(|a| a.2);
                    let valid = visible(&self.list[self.idx], &self.search.trim().to_lowercase(), self.fan, self.stars, &self.favorites) && self.panel.is_none();
                    if ui
                        .add_enabled(
                            ready && valid,
                            egui::Button::new(RichText::new("Apply theme").color(Color32::BLACK)).fill(Color32::from_rgb(149, 202, 247)),
                        )
                        .clicked()
                        || ready && valid && enter
                    {
                        self.apply(false, false)
                    }
                    if ui.add_enabled(ready, egui::Button::new("Restore originals")).clicked() {
                        self.open_panel(Panel::Restore)
                    }
                    if ui.add_enabled(!busy, egui::Button::new("Undo last change")).clicked() {
                        self.open_panel(Panel::Undo)
                    }
                    if !self.logs.is_empty() {
                        ui.menu_button("Details", |ui| {
                            egui::ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                                ui.label(&self.logs);
                            });
                        });
                    }
                    ui.add(egui::Label::new(&self.status).truncate()).on_hover_text(&self.status);
                });
                if self.progress.is_some() {
                    self.show_progress(ui);
                } else if self.panel.is_some() {
                    self.show_panel(ui);
                } else if !egui::Popup::is_any_open(ui.ctx()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    if !self.search.is_empty() {
                        self.search.clear()
                    } else if self.job.is_none() {
                        ui.send_viewport_cmd(egui::ViewportCommand::Close)
                    }
                }
            });
    }
}
pub fn frame() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgb(22, 25, 33))
        .inner_margin(18)
}
pub fn icon() -> Result<egui::IconData> {
    let icon = image::load_from_memory(include_bytes!("../../app/app.ico"))?.into_rgba8();
    Ok(egui::IconData {
        width: icon.width(),
        height: icon.height(),
        rgba: icon.into_raw(),
    })
}
pub fn style(ctx: &egui::Context) {
    if let Some(windows) = env::var_os("SystemRoot")
        && let Ok(bytes) = fs::read(PathBuf::from(windows).join("Fonts/arial.ttf"))
    {
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("Arial".into(), egui::FontData::from_owned(bytes).into());
        for family in fonts.families.values_mut() {
            family.insert(0, "Arial".into());
        }
        ctx.set_fonts(fonts);
    }
    // The window is always dark, even when a light theme changes Windows.
    ctx.set_theme(egui::Theme::Dark);
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark));
    let mut visuals = egui::Visuals::dark();
    visuals.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(231, 235, 245);
    visuals.weak_text_color = Some(Color32::from_rgb(163, 174, 194));
    visuals.selection.bg_fill = Color32::from_rgb(42, 73, 105);
    ctx.set_visuals(visuals);
}
pub fn open(root: &Path, smoke: bool) -> Result<()> {
    fs::create_dir_all(data_dir())?;
    let instance = fs::File::create(data_dir().join("picker.lock"))?;
    if !smoke && instance.try_lock().is_err() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let hwnd = FindWindowW(
                std::ptr::null(),
                windows_sys::core::w!("Samarchy"),
            );
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
        }
        return Ok(());
    }
    let splash = splash::Splash::new("Opening Samarchy…");
    let list = themes(root)?;
    let p = prefs(data_dir().join("picker.json"))?;
    let idx = list
        .iter()
        .position(|t| t["name"] == selected(&p))
        .unwrap_or(0);
    let daily = prefs(data_dir().join("app.json"))?["changeDaily"] == true;
    let defs = apps()
        .into_iter()
        .map(|d| {
            let found = detected(&d);
            let on = if p.get("apps").is_none() {
                found
            } else {
                p["apps"].as_array().is_some_and(|a| a.contains(&d["key"]))
            };
            (d, found, on)
        })
        .collect();
    let mut app = Picker {
        state: p,
        favorites: prefs(data_dir().join("favorites.json"))?,
        stars: false,
        panel: if smoke {
            match env::var("SAMARCHY_PANEL").as_deref() {
                Ok("health") => Some(Panel::Health),
                Ok("manage") => Some(Panel::Manage),
                Ok("history") => Some(Panel::History),
                Ok("undo") => Some(Panel::Undo),
                Ok("restore") => Some(Panel::Restore),
                _ => None,
            }
        } else {
            None
        },
        reload: false,
        example: false,
        theme_walls: 0,
        root: root.into(),
        list,
        idx,
        defs,
        daily,
        search: String::new(),
        fan: false,
        status: "".into(),
        logs: String::new(),
        url: String::new(),
        custom: String::new(),
        walls: vec![],
        wall: 0,
        texture: None,
        preview_due: None,
        pending: None,
        job: None,
        progress: None,
        doing: String::new(),
        steps: 0,
        total: 0,
        splash: Some(splash),
        smoke,
        first: true,
    };
    app.select(idx);
    if smoke && env::var("SAMARCHY_PANEL").as_deref() == Ok("progress") {
        app.progress = Some(mpsc::channel().1);
        app.doing = "Applying Tokyo Night".into();
        app.status = "VS Code".into();
        (app.steps, app.total) = (9, 12);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon()?)
            .with_inner_size(if smoke && env::var_os("SAMARCHY_SMALL").is_some() {
                [820., 560.]
            } else {
                [1020., 740.]
            })
            .with_min_inner_size([820., 560.]),
        // Open where the loading card was.
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Samarchy",
        options,
        Box::new(move |cc| {
            style(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
