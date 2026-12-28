//! The user's own themes: a palette and a wallpaper mixed from any others.
use super::*;

/// The colors people can edit, and the key each one has in colors.toml.
pub const COLORS: [(&str, &str, &str); 22] = [
    ("background", "background", "Background"),
    ("foreground", "foreground", "Text"),
    ("accent", "accent", "Accent"),
    ("cursor", "cursor", "Cursor"),
    ("selectionBackground", "selection_background", "Selection"),
    (
        "selectionForeground",
        "selection_foreground",
        "Selected text",
    ),
    ("black", "color0", "Black"),
    ("red", "color1", "Red"),
    ("green", "color2", "Green"),
    ("yellow", "color3", "Yellow"),
    ("blue", "color4", "Blue"),
    ("magenta", "color5", "Magenta"),
    ("cyan", "color6", "Cyan"),
    ("white", "color7", "White"),
    ("brightBlack", "color8", "Bright black"),
    ("brightRed", "color9", "Bright red"),
    ("brightGreen", "color10", "Bright green"),
    ("brightYellow", "color11", "Bright yellow"),
    ("brightBlue", "color12", "Bright blue"),
    ("brightMagenta", "color13", "Bright magenta"),
    ("brightCyan", "color14", "Bright cyan"),
    ("brightWhite", "color15", "Bright white"),
];

/// A theme being edited. `name` is its folder, or empty until it's first saved.
pub struct Draft {
    pub name: String,
    pub title: String,
    pub theme: Value,
    /// The theme to copy the wallpapers from. The saved ones stay when this is the theme itself.
    pub walls: String,
    /// The title of the theme this one started from.
    base: String,
    /// The GitHub name of the person who shared it, for a theme from Get themes.
    author: String,
}

pub fn is_mine(t: &Value) -> bool {
    t["section"] == "mine"
}

impl Draft {
    pub fn edit(t: &Value) -> Self {
        let mut theme = t.clone();
        palette::shades(&mut theme);
        let name = t["name"].as_str().unwrap().to_owned();
        Self {
            title: t["displayName"].as_str().unwrap().to_owned(),
            theme,
            walls: name.clone(),
            base: t["base"].as_str().unwrap_or_default().to_owned(),
            author: t["author"].as_str().unwrap_or_default().to_owned(),
            name,
        }
    }

    pub fn copy(t: &Value, all: &[Value]) -> Self {
        let mut draft = Self::edit(t);
        draft.base = draft.title.clone();
        let base = draft.title.trim_start_matches("My ").to_owned();
        draft.name.clear();
        draft.author.clear();
        draft.title = free_title(all, &format!("My {base}"));
        draft
    }

    /// A theme someone else shared. Its values are already checked.
    pub fn shared(title: &str, by: &str, theme: &Value, walls: &str, all: &[Value]) -> Self {
        Self {
            name: String::new(),
            title: free_title(all, title),
            theme: theme.clone(),
            walls: walls.to_owned(),
            base: title.to_owned(),
            author: by.to_owned(),
        }
    }

    /// Takes some of the colors from another theme.
    pub fn mix(&mut self, from: &Value, colors: &[(&str, &str, &str)]) {
        for (key, _, _) in colors {
            self.theme[*key] = from[*key].clone();
        }
        palette::shades(&mut self.theme);
    }
}

fn free_title(all: &[Value], title: &str) -> String {
    (1..)
        .map(|i| match i {
            1 => title.to_owned(),
            i => format!("{title} {i}"),
        })
        .find(|title| !taken(all, title, ""))
        .unwrap()
}

fn taken(all: &[Value], title: &str, except: &str) -> bool {
    all.iter().any(|t| {
        t["name"] != except
            && t["displayName"].as_str().unwrap().to_lowercase() == title.to_lowercase()
    })
}

fn folder(root: &Path, title: &str) -> Result<String> {
    let mut slug = String::from("my");
    for word in title
        .trim_start_matches("My ")
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        slug += &format!("-{word}");
    }
    if slug == "my" {
        slug += "-theme";
    }
    let mut name = slug.clone();
    let mut n = 2;
    while root.join("themes").join(&name).try_exists()? {
        name = format!("{slug}-{n}");
        n += 1;
    }
    Ok(name)
}

fn copy_walls(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    let mut files = picker::wallpapers(from.join("backgrounds"));
    if files.is_empty() && from.join("preview.png").is_file() {
        files.push(from.join("preview.png"));
    }
    for file in files {
        fs::copy(&file, to.join(file.file_name().unwrap()))?;
    }
    Ok(())
}

pub fn save(root: &Path, draft: &Draft) -> Result<String> {
    let title = draft.title.trim();
    ensure!(!title.is_empty(), "Give your theme a name");
    ensure!(title.chars().count() <= 40, "Use a shorter name");
    // The name ends up in the settings files of many apps, so keep it to safe characters.
    ensure!(
        title
            .chars()
            .all(|c| c.is_alphanumeric() || "-_ .".contains(c)),
        "Use only letters, numbers, spaces, dots and dashes in the name"
    );
    let _lock = apply_lock()?;
    let all = themes(root)?;
    ensure!(
        !taken(&all, title, &draft.name),
        "There is already a theme called {title}"
    );
    let mut meta = json!({});
    let name = if draft.name.is_empty() {
        folder(root, title)?
    } else {
        let saved = all.iter().find(|t| t["name"] == draft.name);
        ensure!(
            saved.is_some_and(is_mine),
            "Only your own themes can be changed"
        );
        meta = prefs(root.join("themes").join(&draft.name).join("windows.json"))?;
        draft.name.clone()
    };
    let walls = all
        .iter()
        .find(|t| t["name"] == draft.walls)
        .context("The theme with that wallpaper is gone")?;
    let dest = root.join("themes").join(&name);
    let mut toml = String::new();
    for (key, saved, _) in COLORS {
        let color = draft.theme[key].as_str().filter(|c| palette::is_color(c));
        let color = color.context("A color is missing or damaged")?;
        toml += &format!("{saved} = \"{color}\"\n");
    }
    if palette::is_light(&draft.theme) {
        toml += "mode = \"light\"\n";
    }
    meta["section"] = json!("mine");
    meta["displayName"] = json!(title);
    meta["base"] = json!(draft.base);
    if draft.name.is_empty() && !draft.author.is_empty() {
        meta["author"] = json!(draft.author);
        meta["sharedAs"] = json!(draft.base);
    }
    let now = chrono::Local::now();
    meta["saved"] = json!(now.timestamp());
    meta["edited"] = json!(now.format("%b %-d, %-I:%M %p").to_string());
    if draft.walls != name {
        // Folder icons are drawn ahead of time, so borrow the ones that go with the wallpaper.
        let icons = walls["icons"].as_str().unwrap_or(&draft.walls);
        meta["icons"] = json!(icons);
    }
    // Build it to the side, so a full disk can't leave half a theme.
    let tmp = tempfile::tempdir_in(root)?;
    let ready = tmp.path().join(&name);
    write(ready.join("colors.toml"), &toml)?;
    write(ready.join("windows.json"), meta.to_string())?;
    palette::load(&ready)?;
    if draft.walls != name {
        let from = root.join("themes").join(&draft.walls);
        copy_walls(&from, &ready.join("backgrounds"))?;
    }
    if draft.name.is_empty() {
        fs::rename(&ready, &dest)?;
        return Ok(name);
    }
    if draft.walls != name {
        let old = dest.join("backgrounds");
        if old.is_dir() {
            fs::rename(&old, community::backup_dir(root)?.join(&name))?;
        }
        fs::rename(ready.join("backgrounds"), old)?;
    }
    write(dest.join("windows.json"), meta.to_string())?;
    write(dest.join("colors.toml"), toml)?;
    Ok(name)
}

pub fn remove(root: &Path, name: &str) -> Result<String> {
    let _lock = apply_lock()?;
    let all = themes(root)?;
    let t = all.iter().find(|t| t["name"] == name);
    let t = t.filter(|t| is_mine(t));
    let title = t.context("Only your own themes can be deleted")?["displayName"].clone();
    let backup = community::set_aside(root, name)?;
    Ok(format!(
        "Deleted {}. Saved in {}",
        title.as_str().unwrap(),
        backup.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn make_mix_edit_and_delete_a_theme() -> Result<()> {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        for name in ["nord", "catppuccin-latte"] {
            let dir = root.join("themes").join(name);
            write(
                dir.join("colors.toml"),
                read(repo.join("themes").join(name).join("colors.toml"))?,
            )?;
            write(dir.join("backgrounds").join(format!("{name}.png")), name)?;
        }
        let all = themes(root)?;
        let find = |all: &[Value], name: &str| -> Value {
            all.iter().find(|t| t["name"] == name).unwrap().clone()
        };
        let (nord, latte) = (find(&all, "nord"), find(&all, "catppuccin-latte"));

        let mut draft = Draft::copy(&nord, &all);
        assert_eq!(draft.title, "My Nord");
        // Deleting checks the real history, so use a name nobody has.
        draft.title = "Unit test 71c".into();
        draft.mix(&latte, &COLORS[..6]);
        draft.theme["red"] = json!("#ff0000");
        let name = save(root, &draft)?;
        assert_eq!(name, "my-unit-test-71c");
        let all = themes(root)?;
        let saved = find(&all, &name);
        assert!(is_mine(&saved));
        for (key, _, _) in COLORS {
            assert_eq!(saved[key], draft.theme[key], "{key}");
        }
        for key in ["background", "muted", "backgroundDark"] {
            assert_eq!(saved[key], draft.theme[key], "{key} in the preview");
        }
        assert_eq!(saved["green"], nord["green"]);
        assert_eq!(saved["windows"]["personalizeAppsLight"], 1);
        assert_eq!(saved["icons"], "nord");
        assert_eq!(saved["base"], "Nord");
        assert!(saved["saved"].is_i64() && saved["edited"].is_string());
        let walls = root.join("themes/my-unit-test-71c/backgrounds");
        assert!(walls.join("nord.png").is_file());

        // The same name twice is refused.
        let mut again = Draft::copy(&nord, &all);
        again.title = "unit TEST 71c".into();
        assert!(save(root, &again).is_err());
        for bad in ["", "  ", "a\"b", "a\nb", "it's", &"x".repeat(41)] {
            again.title = bad.into();
            assert!(save(root, &again).is_err(), "{bad:?}");
        }

        // Editing keeps the folder, so history still finds it.
        let mut edit = Draft::edit(&saved);
        edit.title = "Beach".into();
        edit.theme["accent"] = json!("#123456");
        assert_eq!(save(root, &edit)?, "my-unit-test-71c");
        assert!(walls.join("nord.png").is_file());
        edit.walls = "catppuccin-latte".into();
        save(root, &edit)?;
        assert!(walls.join("catppuccin-latte.png").is_file() && !walls.join("nord.png").exists());
        let saved = find(&themes(root)?, "my-unit-test-71c");
        assert_eq!(saved["displayName"], "Beach");
        assert_eq!(saved["accent"], "#123456");
        assert_eq!(saved["base"], "Nord");
        assert_eq!(saved["icons"], "catppuccin-latte");

        // Themes that come with Samarchy stay as they are.
        assert!(save(root, &Draft::edit(&nord)).is_err());
        assert!(remove(root, "nord").is_err());
        let mut named = nord.clone();
        named["displayName"] = json!("My Nord");
        assert_eq!(Draft::copy(&nord, &[named]).title, "My Nord 2");
        remove(root, "my-unit-test-71c")?;
        assert!(!root.join("themes/my-unit-test-71c").exists());
        assert_eq!(themes(root)?.len(), 2);
        assert_eq!(fs::read_dir(root.join("theme-backups"))?.count(), 2);
        Ok(())
    }
}
