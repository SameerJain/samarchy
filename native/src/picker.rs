use super::*;
use eframe::egui::{self, Color32, RichText, Vec2};
use rand::seq::SliceRandom;
use std::{
    sync::{Arc, OnceLock, mpsc},
    thread,
    time::Duration,
};

/// An app that was installed after the last time apps were chosen.
fn is_new(p: &Value, key: &Value) -> bool {
    match p["known"].as_array() {
        Some(known) => !known.contains(key),
        // Before 3.1.2 this wasn't saved, and terminals were easy to miss.
        None => {
            let key = key.as_str().unwrap();
            matches!(key, "alacritty" | "wezterm" | "noctty") && p["health"][key].is_null()
        }
    }
}
pub fn detected(d: &Value) -> bool {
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
    let light = t["windows"]["personalizeAppsLight"] == 1;
    let mode = if light { "light" } else { "dark" };
    let named = |key: &str| t[key].as_str().unwrap().to_lowercase().contains(q);
    q == mode || named("displayName") || named("name")
}
pub fn wallpapers(dir: PathBuf) -> Vec<PathBuf> {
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
/// The wallpaper at preview size. A 5K one takes half a second to shrink, so the result is kept.
fn small(path: &Path, cache: &Path) -> Result<image::RgbImage> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let file = fs::metadata(path)?;
    let mut key = DefaultHasher::new();
    (path, file.len(), file.modified()?).hash(&mut key);
    let saved = cache.join(format!("{:016x}.jpg", key.finish()));
    if let Ok(im) = image::open(&saved) {
        return Ok(im.into_rgb8());
    }
    let im = image::open(path)?.thumbnail(1200, 650).into_rgb8();
    let mut jpg = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 90).encode_image(&im)?;
    // Only a shortcut, so a full disk must not hide the preview.
    let _ = write(saved, jpg);
    Ok(im)
}
mod browse;
mod edit;
mod panels;
mod previews;
mod saves;
mod screen;
use panels::Panel;
fn visible(t: &Value, q: &str, section: &str, stars: bool, favs: &Value) -> bool {
    matches(t, q)
        && if stars {
            favs[t["name"].as_str().unwrap()] == true
        } else {
            !q.is_empty() || t["section"] == section
        }
}
/// Where a theme's collection is in the list of them.
fn section(t: &Value) -> usize {
    let found = palette::SECTIONS
        .iter()
        .position(|(key, _)| t["section"] == *key);
    found.unwrap_or_default()
}
const SMALLEST: [f32; 2] = [500., 400.];
const BLUE: Color32 = Color32::from_rgb(149, 202, 247);

/// What a running job tells the progress window.
enum Progress {
    App(String),
    Update(String, f32),
}

struct Picker {
    state: Value,
    favorites: Value,
    stars: bool,
    panel: Option<Panel>,
    reload: bool,
    app_preview: usize,
    theme_walls: usize,
    root: PathBuf,
    list: Vec<Value>,
    idx: usize,
    search: String,
    section: &'static str,
    edit: Option<edit::Editor>,
    defs: Vec<(Value, bool, bool)>,
    daily: bool,
    daily_time: u32,
    auto_update: bool,
    status: String,
    logs: String,
    url: String,
    custom: String,
    walls: Vec<PathBuf>,
    wall: usize,
    texture: Option<egui::TextureHandle>,
    thumbs: std::collections::HashMap<String, saves::Thumb>,
    market: browse::Market,
    find: String,
    preview_due: bool,
    pending: Option<mpsc::Receiver<Result<egui::ColorImage>>>,
    job: Option<thread::JoinHandle<Result<String>>>,
    looked: Option<mpsc::Receiver<Vec<String>>>,
    /// Open apps that show the theme once they restart, by key and name.
    restarts: Vec<(String, String)>,
    progress: Option<mpsc::Receiver<Progress>>,
    update: Arc<OnceLock<updates::Release>>,
    update_part: Option<f32>,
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
        self.section = palette::SECTIONS[section(&self.list[i])].0;
        // While a theme is being edited, the list only picks what to mix in.
        if self.edit.is_some() {
            return;
        }
        let name = self.list[i]["name"].as_str().unwrap().to_owned();
        self.load_walls(&name);
        if let Ok(dir) = known_folder(windows_sys::Win32::UI::Shell::CSIDL_MYPICTURES) {
            self.walls.extend(wallpapers(dir));
        }
        self.choose_wall(&history::wallpaper(&self.state, &name));
    }
    fn load_walls(&mut self, name: &str) {
        self.wall = 0;
        self.custom.clear();
        let dir = self.root.join("themes").join(name);
        self.walls = wallpapers(dir.join("backgrounds"));
        if self.walls.is_empty() && dir.join("preview.png").exists() {
            self.walls.push(dir.join("preview.png"))
        }
        self.theme_walls = self.walls.len();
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
        self.preview_due = true;
        // One at a time, so holding an arrow key does not start a pile of them.
        if self.pending.is_none() {
            self.decode();
        }
    }
    fn decode(&mut self) {
        self.preview_due = false;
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
                let im = small(&path, &data_dir().join("previews"))?;
                Ok(egui::ColorImage::from_rgb(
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
            .filter(|(d, found, on)| {
                *on && *found && d["restart"] == true && !reopen::can(d["key"].as_str().unwrap())
            })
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
        self.update_part = None;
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
        let (looked, rx) = mpsc::channel();
        self.looked = Some(rx);
        self.job = Some(thread::spawn(move || {
            let report = |s: &str| {
                let _ = tx.send(Progress::App(s.to_owned()));
            };
            if undo {
                return history::undo(&root, expected, report);
            }
            let changed = change(
                &root,
                &name,
                Some(&keys),
                Some(&wall),
                restore,
                false,
                report,
            );
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(6));
                let _ = looked.send(check::timed());
            });
            changed?;
            let mut done = if restore {
                "Restore finished".into()
            } else {
                format!("Applied {name}")
            };
            let restarts = reopen::waiting(&history::saved()?);
            if !restarts.is_empty() {
                done += &format!(". Press Restart apps to finish {}", labels(&restarts));
            }
            if !reopen.is_empty() {
                done += &format!(". Reopen {} to finish", reopen.join(", "));
            }
            Ok(done)
        }));
    }
    fn restart_apps(&mut self) {
        let apps = std::mem::take(&mut self.restarts);
        self.status = format!("Restarting {}…", labels(&apps));
        self.logs.clear();
        self.job = Some(thread::spawn(move || {
            let mut failed = vec![];
            for (key, label) in &apps {
                if let Err(e) = reopen::restart(key, label) {
                    check::log(&format!("{e:#}"));
                    failed.push(e.to_string());
                }
            }
            // Clears what the double-check said about them.
            let _ = check::now();
            ensure!(failed.is_empty(), "{}", failed.join(" "));
            Ok(format!("Restarted {}", labels(&apps)))
        }));
    }
    fn save_daily(&self) -> Result<String> {
        let path = data_dir().join("app.json");
        let mut p = prefs(&path)?;
        p[daily::ON] = json!(self.daily);
        p[daily::TIME] = json!(self.daily_time);
        let now = chrono::Local::now().naive_local();
        if self.daily {
            tray::startup(true)?;
            p[daily::LAST] = json!(daily::day(&p, now));
        }
        write(path, p.to_string())?;
        if !self.daily {
            return Ok("Daily changes off".into());
        }
        let today = now.date().to_string();
        let next = if p[daily::LAST] == today {
            "tomorrow"
        } else {
            "today"
        };
        Ok(format!(
            "Next random theme {next} at {}",
            daily::clock(self.daily_time)
        ))
    }
    fn poll(&mut self, ui: &egui::Ui) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                result => {
                    self.pending = None;
                    if !self.preview_due {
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
        if self.pending.is_none() && self.preview_due {
            self.decode();
        }
        if let Some(rx) = &self.progress {
            for step in rx.try_iter() {
                let s = match step {
                    Progress::App(s) => s,
                    Progress::Update(text, part) => {
                        self.status = text;
                        self.update_part = Some(part);
                        continue;
                    }
                };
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
                for step in rx.try_iter() {
                    if let Progress::App(s) = step {
                        self.logs.push_str(&format!("{s}\n"));
                    }
                }
            }
            self.status = match result.and_then(|msg| {
                self.state = history::saved()?;
                if self.reload {
                    let name = msg
                        .strip_prefix("Installed ")
                        .unwrap_or_else(|| self.list[self.idx]["name"].as_str().unwrap())
                        .to_owned();
                    self.list = themes(&self.root)?;
                    let section = self.section;
                    self.jump(&name);
                    if self.list[self.idx]["name"] != name {
                        // It was deleted, so stay in the list it was in.
                        self.section = section;
                    }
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
            self.restarts = reopen::waiting(&self.state);
        }
        if self.job.is_none() {
            self.reload = false;
        }
        if let Some(rx) = &self.looked {
            match rx.try_recv() {
                Ok(problems) => {
                    self.looked = None;
                    if let Some(problem) = problems.into_iter().next() {
                        self.status = problem;
                    } else if self.status.starts_with("Applied") {
                        self.status.push_str(". Double-checked");
                    }
                    self.state = history::saved().unwrap_or(self.state.take());
                    self.restarts = reopen::waiting(&self.state);
                }
                Err(mpsc::TryRecvError::Disconnected) => self.looked = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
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
            && !self.preview_due
            && ui.ctx().cumulative_frame_nr() > 3
        {
            self.finish_smoke(ui);
        }
        egui::CentralPanel::default().frame(frame()).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10., 9.);
            ui.spacing_mut().interact_size.y = 28.;
            ui.add_enabled_ui(self.edit.is_none(), |ui| self.toolbar(ui));
            ui.separator();
            let column = |width, height| {
                (
                    Vec2::new(width, height),
                    egui::Layout::top_down(egui::Align::Min),
                )
            };
            // Tiled windows can be any size. A narrow one shows the status on its own line.
            let narrow = ui.available_width() < 640.;
            let footer = if narrow { 88. } else { 58. };
            let height = (ui.available_height() - footer).max(0.);
            let mut enter = false;
            ui.horizontal_top(|ui| {
                let (size, layout) = column(225., height);
                enter = ui
                    .allocate_ui_with_layout(size, layout, |ui| self.theme_list(ui, height))
                    .inner;
                let (size, layout) = column(ui.available_width(), height);
                ui.allocate_ui_with_layout(size, layout, |ui| self.theme_details(ui, height));
            });
            ui.separator();
            if self.edit.is_some() {
                self.edit_actions(ui, narrow);
            } else {
                self.actions(ui, enter, narrow);
            }
            if narrow {
                self.show_status(ui);
            }
            if self.progress.is_some() {
                self.show_progress(ui);
            } else if self.panel.is_some() {
                self.show_panel(ui);
            } else if self.edit.is_none()
                && !egui::Popup::is_any_open(ui.ctx())
                && ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                if !self.search.is_empty() {
                    self.search.clear()
                } else if self.job.is_none() {
                    ui.send_viewport_cmd(egui::ViewportCommand::Close)
                }
            }
        });
        if self.pending.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(8))
        } else if self.job.is_some() || self.smoke {
            ui.ctx().request_repaint_after(Duration::from_millis(50))
        } else if self.looked.is_some() {
            ui.ctx().request_repaint_after(Duration::from_secs(1))
        }
    }
}
fn labels(apps: &[(String, String)]) -> String {
    let labels: Vec<_> = apps.iter().map(|app| app.1.as_str()).collect();
    labels.join(", ")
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
fn look_for_update(update: Arc<OnceLock<updates::Release>>, ctx: egui::Context) {
    thread::spawn(move || {
        if let Ok(Some(release)) = updates::available() {
            let _ = update.set(release);
            ctx.request_repaint();
        }
    });
}

pub fn is_open() -> bool {
    fs::File::open(data_dir().join("picker.lock")).is_ok_and(|lock| lock.try_lock().is_err())
}

/// The loading card, unless a picker is already open and only needs to come forward.
pub fn opening_card() -> Option<splash::Splash> {
    (!is_open()).then(|| splash::Splash::new("Opening Samarchy…"))
}

/// Room for everything, but never under the taskbar, where Apply would be out of reach.
fn size() -> [f32; 2] {
    use windows_sys::Win32::{
        Foundation::RECT,
        UI::{HiDpi::GetDpiForSystem, WindowsAndMessaging::*},
    };
    let mut work = RECT::default();
    let (width, screen, dpi) = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
        (
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
            GetDpiForSystem(),
        )
    };
    let width = width as f32 * 96. / dpi as f32 - 40.;
    [
        width.clamp(SMALLEST[0], 1020.),
        fitting_height(screen, work.bottom - work.top, dpi),
    ]
}

// The window is centered without its title bar, so that and the taskbar count on both sides.
fn fitting_height(screen: i32, work: i32, dpi: u32) -> f32 {
    let title_bar = 40.;
    ((2 * work - screen) as f32 * 96. / dpi as f32 - 2. * title_bar).clamp(SMALLEST[1], 740.)
}

pub fn open(root: &Path, smoke: bool, splash: Option<splash::Splash>) -> Result<()> {
    fs::create_dir_all(data_dir())?;
    let instance = fs::File::create(data_dir().join("picker.lock"))?;
    if !smoke && instance.try_lock().is_err() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let hwnd = FindWindowW(std::ptr::null(), windows_sys::core::w!("Samarchy"));
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
        }
        return Ok(());
    }
    // Themes load while the window and graphics start, because both take a while.
    let themes_root = root.to_owned();
    let app = thread::spawn(move || load(themes_root, smoke, splash));
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon()?)
            .with_inner_size(match env::var("SAMARCHY_SIZE") {
                Ok(size) if smoke => {
                    let (w, h) = size.split_once('x').context("Use a size like 820x560")?;
                    [w.parse()?, h.parse()?]
                }
                _ => size(),
            })
            .with_min_inner_size(SMALLEST),
        // Open where the loading card was.
        centered: true,
        ..Default::default()
    };
    // The default wakes up a laptop's gaming graphics card, which is slow and never needed here.
    let vulkan = !smoke && env::var_os("WGPU_BACKEND").is_none() && has_vulkan();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.power_preference = eframe::wgpu::PowerPreference::LowPower;
        // Vulkan is the first choice anyway, so skip starting DirectX and OpenGL as well.
        if vulkan {
            setup.instance_descriptor.backends = eframe::wgpu::Backends::VULKAN;
        }
    }
    let result = eframe::run_native(
        "Samarchy",
        options,
        Box::new(move |cc| {
            style(&cc.egui_ctx);
            let app = app
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Cannot load the themes")))?;
            if !smoke {
                look_for_update(app.update.clone(), cc.egui_ctx.clone());
            }
            Ok(Box::new(app))
        }),
    );
    // Vulkan is installed but does not work here. A window can only be started once per
    // process, so try again in a new one with everything Windows has.
    if vulkan && matches!(result, Err(eframe::Error::Wgpu(_))) {
        drop(instance);
        std::process::Command::new(env::current_exe()?)
            .arg("--picker")
            .env("WGPU_BACKEND", "vulkan,dx12,gl")
            .spawn()?;
        return Ok(());
    }
    result.map_err(|e| anyhow::anyhow!("{e}"))
}

fn has_vulkan() -> bool {
    env::var_os("SystemRoot")
        .is_some_and(|dir| Path::new(&dir).join("System32/vulkan-1.dll").is_file())
}

fn load(root: PathBuf, smoke: bool, splash: Option<splash::Splash>) -> Result<Picker> {
    let list = themes(&root)?;
    let p = history::saved()?;
    let idx = list
        .iter()
        .position(|t| t["name"] == selected(&p))
        .unwrap_or(0);
    let settings = prefs(data_dir().join("app.json"))?;
    let defs = apps()
        .into_iter()
        .map(|d| {
            let found = detected(&d);
            let on = if p.get("apps").is_none() {
                found
            } else {
                p["apps"].as_array().is_some_and(|a| a.contains(&d["key"]))
                    || found && is_new(&p, &d["key"])
            };
            (d, found, on)
        })
        .collect();
    let mut app = Picker {
        restarts: if smoke { vec![] } else { reopen::waiting(&p) },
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
        app_preview: env::var("SAMARCHY_PREVIEW")
            .ok()
            .and_then(|i| i.parse().ok())
            .unwrap_or_default(),
        theme_walls: 0,
        root,
        list,
        idx,
        defs,
        daily: settings[daily::ON] == true,
        daily_time: daily::time(&settings),
        auto_update: updates::auto(&settings),
        search: String::new(),
        section: palette::SECTIONS[0].0,
        edit: None,
        status: "".into(),
        logs: String::new(),
        url: String::new(),
        custom: String::new(),
        walls: vec![],
        wall: 0,
        texture: None,
        thumbs: Default::default(),
        market: Default::default(),
        find: String::new(),
        preview_due: false,
        pending: None,
        job: None,
        looked: None,
        progress: None,
        update: Arc::default(),
        update_part: None,
        doing: String::new(),
        steps: 0,
        total: 0,
        splash,
        smoke,
        first: true,
    };
    app.select(idx);
    if smoke && env::var("SAMARCHY_PANEL").as_deref() == Ok("browse") {
        let list = read(env::var("SAMARCHY_LIST")?)?;
        app.market = browse::Market::Ready(Ok(crate::market::parse(&list, &app.list)?));
        app.panel = Some(Panel::Browse);
    }
    if smoke && env::var("SAMARCHY_PANEL").as_deref() == Ok("restart") {
        app.restarts = [("chrome", "Chrome"), ("zen", "Zen Browser")]
            .map(|(key, label)| (key.into(), label.into()))
            .into();
        app.status = "Applied Nord. Press Restart apps to finish Chrome, Zen Browser".into();
        app.panel = env::var_os("SAMARCHY_ASK").map(|_| Panel::Restart);
    }
    if smoke && env::var("SAMARCHY_PANEL").as_deref() == Ok("mine") {
        app.section = "mine";
    }
    if smoke && env::var("SAMARCHY_PANEL").as_deref() == Ok("edit") {
        app.start_edit(true);
    }
    if smoke && env::var("SAMARCHY_PANEL").as_deref() == Ok("progress") {
        app.progress = Some(mpsc::channel().1);
        app.doing = "Applying Tokyo Night".into();
        app.status = "VS Code".into();
        (app.steps, app.total) = (9, 12);
    }
    if smoke && env::var("SAMARCHY_PANEL").as_deref() == Ok("update") {
        app.progress = Some(mpsc::channel().1);
        app.doing = "Updating Samarchy".into();
        app.status = "v9.9.9 found. Downloading…".into();
        app.update_part = Some(0.45);
        let _ = app.update.set(updates::Release {
            tag: "v9.9.9".into(),
            size: 1,
        });
    }
    Ok(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_apps_nobody_saw_yet_are_new() {
        let old = json!({"apps":["vscode"],"health":{"wezterm":{}}});
        assert!(is_new(&old, &json!("alacritty")));
        assert!(!is_new(&old, &json!("wezterm")) && !is_new(&old, &json!("edge")));
        let p = json!({"apps":["vscode"],"known":["vscode","alacritty"]});
        assert!(is_new(&p, &json!("edge")) && !is_new(&p, &json!("alacritty")));
    }

    #[test]
    fn small_preview_is_kept_until_the_wallpaper_changes() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (wall, cache) = (tmp.path().join("wall.png"), tmp.path().join("previews"));
        let files = || fs::read_dir(&cache).unwrap().flatten().collect::<Vec<_>>();
        image::RgbImage::from_pixel(2400, 1300, image::Rgb([200, 0, 0])).save(&wall)?;
        assert_eq!(small(&wall, &cache)?.dimensions(), (1200, 650));
        assert_eq!(files().len(), 1);
        // The kept copy is the one that gets used.
        let blue = image::RgbImage::from_pixel(12, 6, image::Rgb([0, 0, 200]));
        blue.save(files()[0].path())?;
        assert_eq!(small(&wall, &cache)?.dimensions(), (12, 6));
        // A broken copy is replaced.
        fs::write(files()[0].path(), "broken")?;
        assert_eq!(small(&wall, &cache)?.dimensions(), (1200, 650));
        // A new wallpaper with the same name gets a new copy.
        image::RgbImage::from_pixel(600, 300, image::Rgb([0, 200, 0])).save(&wall)?;
        small(&wall, &cache)?;
        assert_eq!(files().len(), 2);
        Ok(())
    }

    #[test]
    fn window_stays_above_the_taskbar() {
        assert_eq!(fitting_height(1080, 1032, 96), 740.);
        assert_eq!(fitting_height(768, 720, 96), 592.);
        assert_eq!(fitting_height(1080, 1020, 120), 688.);
        assert_eq!(fitting_height(1080, 1008, 144), 544.);
    }
}
