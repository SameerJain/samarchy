use super::color;
use eframe::egui::{Align2, FontId, Painter, Rect, Vec2};
use serde_json::Value;

type Draw = fn(&Window);

pub(super) const APPS: [(&str, Draw); 6] = [
    ("Terminal", terminal),
    ("VS Code", code),
    ("Browser", browser),
    ("Discord", discord),
    ("Obsidian", obsidian),
    ("Spotify", spotify),
];

/// A sketch of an app. Positions run from 0 to 1 and colors are palette names.
pub(super) struct Window<'a> {
    pub(super) paint: Painter,
    pub(super) area: Rect,
    pub(super) theme: &'a Value,
}

impl Window<'_> {
    fn fill(&self, left: f32, top: f32, right: f32, bottom: f32, key: &str) {
        let corner = |x, y| self.area.lerp_inside(Vec2::new(x, y));
        let rect = Rect::from_min_max(corner(left, top), corner(right, bottom));
        self.paint.rect_filled(rect, 3., color(self.theme, key));
    }

    // Shrinks in a narrow window, so the text never overlaps.
    fn text_size(&self) -> f32 {
        (self.area.width() / 26.).min(12.)
    }

    fn text(&self, x: f32, y: f32, text: &str, key: &str) {
        self.paint.text(
            self.area.lerp_inside(Vec2::new(x, y)),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(self.text_size()),
            color(self.theme, key),
        );
    }

    fn dot(&self, x: f32, y: f32, key: &str) {
        let center = self.area.lerp_inside(Vec2::new(x, y));
        self.paint
            .circle_filled(center, self.text_size() * 0.6, color(self.theme, key));
    }
}

fn terminal(w: &Window) {
    w.fill(0., 0., 1., 1., "background");
    w.text(0.04, 0.12, "PS ~> git status", "accent");
    w.text(0.04, 0.27, "On branch main", "foreground");
    w.text(0.04, 0.42, "Changes to commit", "yellow");
    w.text(0.04, 0.57, "  added: theme.toml", "green");
    w.text(0.04, 0.72, "  deleted: old.toml", "red");
    w.text(0.04, 0.87, "PS ~>", "accent");
}

fn code(w: &Window) {
    w.fill(0., 0., 1., 1., "background");
    w.fill(0., 0., 0.26, 1., "backgroundDark");
    w.text(0.03, 0.12, "src", "muted");
    w.text(0.05, 0.27, "main.rs", "accent");
    w.text(0.05, 0.42, "theme.rs", "foreground");
    let accent = format!("    \"{}\";", w.theme["accent"].as_str().unwrap());
    let lines = [
        ("// one palette", "muted"),
        ("fn main() {", "blue"),
        ("  let accent =", "magenta"),
        (accent.as_str(), "green"),
        ("  apply(accent);", "foreground"),
        ("}", "foreground"),
    ];
    for (i, (line, key)) in lines.into_iter().enumerate() {
        let y = 0.12 + i as f32 * 0.15;
        w.text(0.3, y, &(i + 1).to_string(), "muted");
        w.text(0.37, y, line, key);
    }
}

fn browser(w: &Window) {
    w.fill(0., 0., 1., 1., "backgroundDark");
    w.fill(0.02, 0.04, 0.32, 0.22, "background");
    w.text(0.05, 0.13, "New tab", "accent");
    w.text(0.37, 0.13, "Mail", "foreground");
    w.fill(0., 0.2, 1., 0.42, "background");
    w.fill(0.04, 0.24, 0.96, 0.38, "backgroundDark");
    w.text(0.07, 0.31, "omarchy.org", "foreground");
    w.fill(0., 0.42, 1., 1., "background");
    w.text(0.07, 0.56, "One theme everywhere", "foreground");
    w.text(0.07, 0.71, "Your whole desktop, matched.", "muted");
    w.text(0.07, 0.86, "Read more", "accent");
}

fn discord(w: &Window) {
    w.fill(0., 0., 1., 1., "background");
    w.fill(0., 0., 0.37, 1., "backgroundDark");
    for (y, key) in [(0.15, "accent"), (0.38, "magenta"), (0.61, "green")] {
        w.dot(0.05, y, key);
    }
    w.fill(0.11, 0.2, 0.36, 0.35, "selectionBackground");
    w.text(0.12, 0.12, "TEXT", "muted");
    w.text(0.12, 0.275, "# general", "selectionForeground");
    w.text(0.12, 0.43, "# themes", "muted");
    w.dot(0.43, 0.15, "blue");
    w.text(0.48, 0.12, "Sam", "accent");
    w.text(0.48, 0.26, "New theme is up", "foreground");
    w.dot(0.43, 0.46, "yellow");
    w.text(0.48, 0.43, "Alex", "accent");
    w.text(0.48, 0.57, "Looks great!", "foreground");
    w.fill(0.4, 0.78, 0.97, 0.94, "backgroundDark");
    w.text(0.43, 0.86, "Message #general", "muted");
}

fn obsidian(w: &Window) {
    w.fill(0., 0., 1., 1., "background");
    w.fill(0., 0., 0.3, 1., "backgroundDark");
    w.text(0.03, 0.12, "Notes", "muted");
    w.text(0.05, 0.27, "Today", "accent");
    w.text(0.05, 0.42, "Ideas", "foreground");
    w.text(0.35, 0.12, "# Today", "red");
    w.text(0.35, 0.27, "## To do", "green");
    w.text(0.35, 0.42, "Pick a wallpaper", "foreground");
    w.text(0.35, 0.57, "[[Theme ideas]]", "blue");
    w.text(0.35, 0.72, "`colors.toml`", "cyan");
    w.text(0.35, 0.87, "#desktop", "cyan");
}

fn spotify(w: &Window) {
    w.fill(0., 0., 1., 1., "background");
    w.fill(0., 0., 0.3, 1., "backgroundDark");
    w.text(0.03, 0.12, "Library", "foreground");
    w.text(0.03, 0.27, "Focus", "accent");
    w.text(0.03, 0.42, "Road trip", "muted");
    for (left, key) in [(0.35, "blue"), (0.57, "magenta"), (0.79, "yellow")] {
        w.fill(left, 0.1, left + 0.17, 0.44, key);
    }
    w.text(0.35, 0.56, "Made for you", "foreground");
    w.fill(0., 0.7, 1., 1., "backgroundDark");
    w.text(0.04, 0.8, "Night Drive", "foreground");
    w.text(0.04, 0.92, "Neon Coast", "muted");
    w.dot(0.65, 0.79, "accent");
    w.fill(0.38, 0.91, 0.94, 0.94, "selectionBackground");
    w.fill(0.38, 0.91, 0.6, 0.94, "accent");
}
