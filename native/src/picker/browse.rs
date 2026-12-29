//! Get themes: what other people shared, and themes from a GitHub link.
use super::*;
use crate::market::{self, Shared};

#[derive(Default)]
pub(super) enum Market {
    #[default]
    Closed,
    Loading(mpsc::Receiver<Result<Vec<Shared>>>),
    Ready(std::result::Result<Vec<Shared>, String>),
}

impl Picker {
    pub(super) fn load_market(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let (root, ctx) = (self.root.clone(), ctx.clone());
        thread::spawn(move || {
            let _ = tx.send(market::list(&root));
            ctx.request_repaint();
        });
        self.market = Market::Loading(rx);
    }

    pub(super) fn browse(&mut self, ui: &mut egui::Ui, height: f32) {
        if let Market::Loading(rx) = &self.market
            && let Ok(list) = rx.try_recv()
        {
            self.market = Market::Ready(list.map_err(|e| e.to_string()));
        }
        ui.label("Themes made by other people. They hold only colors and use a wallpaper that comes with Samarchy.");
        let mut install = None;
        match &self.market {
            Market::Closed | Market::Loading(_) => {
                ui.spinner();
            }
            Market::Ready(Err(why)) => {
                ui.colored_label(Color32::LIGHT_RED, why);
                if ui.button("Try again").clicked() {
                    self.load_market(&ui.ctx().clone());
                }
            }
            Market::Ready(Ok(list)) if list.is_empty() => {
                ui.weak("Nobody has shared a theme yet. Pick one in My themes and click Share to be the first.");
            }
            Market::Ready(Ok(list)) => {
                ui.add(
                    egui::TextEdit::singleline(&mut self.find)
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text("Search by name or person")
                        .desired_width(220.),
                );
                let q = self.find.trim().to_lowercase();
                let named = |s: &str| s.to_lowercase().contains(&q);
                let found: Vec<_> = list
                    .iter()
                    .filter(|t| named(&t.title) || named(&t.by))
                    .collect();
                if found.is_empty() {
                    ui.weak("No matching themes");
                }
                egui::ScrollArea::vertical()
                    .id_salt("shared themes")
                    .max_height((height - 130.).max(70.))
                    .show_rows(ui, 30., found.len(), |ui, rows| {
                        for shared in &found[rows] {
                            ui.horizontal(|ui| {
                                let size = Vec2::new(14., 24.);
                                let space = Vec2::new(size.x * 6., 30.);
                                let (area, _) = ui.allocate_exact_size(space, egui::Sense::hover());
                                let at = area.left_top() + Vec2::new(0., 3.);
                                saves::strip(&ui.painter_at(area), &shared.theme, at, size);
                                let right = egui::Layout::right_to_left(egui::Align::Center);
                                ui.with_layout(right, |ui| {
                                    let have = shared.is_installed(&self.list);
                                    let label = if have { "Installed" } else { "Install" };
                                    let button = egui::Button::new(label);
                                    if ui.add_enabled(!have, button).clicked() {
                                        install = Some((*shared).clone());
                                    }
                                    if ui
                                        .button("View")
                                        .on_hover_text("See or report it on GitHub")
                                        .clicked()
                                    {
                                        let page = shared.page();
                                        ui.ctx().open_url(egui::OpenUrl::new_tab(page));
                                    }
                                    let left = egui::Layout::left_to_right(egui::Align::Center);
                                    ui.with_layout(left, |ui| {
                                        ui.strong(&shared.title);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("by {}", shared.by)).weak(),
                                            )
                                            .truncate(),
                                        );
                                    });
                                });
                            });
                        }
                    });
            }
        }
        if let Some(shared) = install {
            self.start_install(move |root| Ok(format!("Installed {}", shared.install(root)?)));
            ui.close();
        }
        ui.separator();
        ui.collapsing("Install from a GitHub link", |ui| {
            ui.label(
                "Only the colors and wallpapers are used. Nothing in the link can run on your PC.",
            );
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.url)
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text("https://github.com/owner/theme")
                        .desired_width(300_f32.min(ui.available_width() - 90.)),
                );
                let ready = !self.url.trim().is_empty();
                if ui
                    .add_enabled(ready, egui::Button::new("Install link"))
                    .clicked()
                {
                    let url = self.url.clone();
                    self.start_install(move |root| community::install(root, &url));
                    ui.close();
                }
            });
        });
    }

    fn start_install(&mut self, work: impl FnOnce(&Path) -> Result<String> + Send + 'static) {
        let root = self.root.clone();
        self.logs.clear();
        self.reload = true;
        self.status = "Installing theme…".into();
        self.job = Some(thread::spawn(move || work(&root)));
    }
}
