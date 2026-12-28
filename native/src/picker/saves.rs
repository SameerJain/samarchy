//! My themes, shown like save files: a card for each one, newest first.
use super::*;

/// A card's picture. Loaded in the background the first time it is shown.
pub(super) enum Thumb {
    Loading(mpsc::Receiver<Result<egui::ColorImage>>),
    Ready(Option<egui::TextureHandle>),
}

const CARD: Vec2 = Vec2::new(205., 66.);

/// A theme's main colors, side by side.
pub(super) fn strip(paint: &egui::Painter, t: &Value, at: egui::Pos2, each: Vec2) {
    let keys = ["background", "foreground", "accent", "red", "green", "blue"];
    for (n, key) in keys.iter().enumerate() {
        let at = at + Vec2::new(n as f32 * each.x, 0.);
        paint.rect_filled(egui::Rect::from_min_size(at, each), 0., color(t, key));
    }
}

impl Picker {
    pub(super) fn saves_shown(&self) -> bool {
        self.section == "mine" && !self.stars && self.search.trim().is_empty()
    }

    /// Returns the theme picked as the start of a new one.
    pub(super) fn new_save(&self, ui: &mut egui::Ui) -> Option<usize> {
        let button = egui::Button::new(RichText::new("+ New theme").color(Color32::BLACK));
        let button = ui.add_enabled(
            self.job.is_none(),
            button.fill(BLUE).min_size(Vec2::new(CARD.x, 0.)),
        );
        let mut start = None;
        egui::Popup::menu(&button).show(|ui| {
            ui.weak("Which theme do you want to start from?");
            egui::ScrollArea::vertical()
                .id_salt("start from")
                .max_height(260.)
                .show(ui, |ui| {
                    for (key, label) in palette::SECTIONS {
                        let of = |t: &&(usize, &Value)| t.1["section"] == key;
                        let list: Vec<_> = self.list.iter().enumerate().collect();
                        for (n, (i, t)) in list.iter().filter(of).enumerate() {
                            if n == 0 {
                                ui.strong(label);
                            }
                            if ui.button(t["displayName"].as_str().unwrap()).clicked() {
                                start = Some(*i);
                            }
                        }
                    }
                });
        });
        start
    }

    pub(super) fn save_card(&mut self, ui: &mut egui::Ui, i: usize) -> egui::Response {
        let name = self.list[i]["name"].as_str().unwrap().to_owned();
        let picture = self.thumb(ui.ctx(), &name);
        let t = &self.list[i];
        let title = t["displayName"].as_str().unwrap();
        let (rect, card) = ui.allocate_exact_size(CARD, egui::Sense::click());
        let chosen = i == self.idx;
        card.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, chosen, title));
        let look = ui.style().interact_selectable(&card, chosen);
        let paint = ui.painter_at(rect);
        let fill = if chosen {
            look.bg_fill
        } else {
            Color32::from_rgb(32, 36, 47)
        };
        paint.rect_filled(rect, 6., fill);
        if card.hovered() || card.has_focus() {
            paint.rect_stroke(rect, 6., (1., BLUE), egui::StrokeKind::Inside);
        }
        let image = egui::Rect::from_min_size(rect.min + Vec2::splat(6.), Vec2::new(72., 42.));
        paint.rect_filled(image, 3., color(t, "background"));
        if let Some(texture) = picture {
            let all = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.));
            paint.image(texture, image, all, Color32::WHITE);
        }
        strip(
            &paint,
            t,
            image.left_bottom() + Vec2::new(0., 4.),
            Vec2::new(12., 8.),
        );
        let from = t["base"].as_str().unwrap_or_default();
        let author = t["author"].as_str().unwrap_or_default();
        let from = match (author, from) {
            ("", "") => String::new(),
            ("", from) => format!("From {from}"),
            (author, _) => format!("By {author}"),
        };
        let lines = [
            (title, 14., look.text_color()),
            (from.as_str(), 11., ui.visuals().weak_text_color()),
            (
                t["edited"].as_str().unwrap_or_default(),
                11.,
                ui.visuals().weak_text_color(),
            ),
        ];
        for (n, (text, size, color)) in lines.into_iter().enumerate() {
            let mut job = egui::text::LayoutJob::simple_singleline(
                text.to_owned(),
                egui::FontId::proportional(size),
                color,
            );
            job.wrap =
                egui::text::TextWrapping::truncate_at_width(rect.right() - image.right() - 14.);
            let y = [6., 28., 44.][n];
            let at = egui::pos2(image.right() + 8., rect.top() + y);
            paint.galley(at, ui.fonts_mut(|f| f.layout_job(job)), color);
        }
        card.on_hover_text(title)
    }

    fn thumb(&mut self, ctx: &egui::Context, name: &str) -> Option<egui::TextureId> {
        let dir = self.root.join("themes").join(name).join("backgrounds");
        let thumb = self.thumbs.entry(name.to_owned()).or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            thread::spawn(move || {
                let _ = tx.send((|| {
                    let files = wallpapers(dir);
                    let wall = files.first().context("No wallpaper")?;
                    let im = small(wall, &data_dir().join("previews"))?;
                    let im = image::imageops::thumbnail(&im, 144, 84);
                    Ok(egui::ColorImage::from_rgb([144, 84], &im))
                })());
                ctx.request_repaint();
            });
            Thumb::Loading(rx)
        });
        if let Thumb::Loading(rx) = thumb
            && let Ok(result) = rx.try_recv()
        {
            let load = |im| ctx.load_texture(name, im, Default::default());
            *thumb = Thumb::Ready(result.ok().map(load));
        }
        match thumb {
            Thumb::Ready(Some(texture)) => Some(texture.id()),
            _ => None,
        }
    }
}
