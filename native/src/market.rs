//! Themes shared by other people: a name, 22 colors and the name of a built-in wallpaper.
//!
//! The list comes from the internet, so nothing in it is trusted. Each theme is rebuilt from values
//! that match exactly, and the rest is skipped. It never holds files, code, links or paths.
use super::*;
use crate::custom::{COLORS, Draft};

const REPO: &str = "https://github.com/SameerJain/samarchy-themes";
const LIST: &str = "https://raw.githubusercontent.com/SameerJain/samarchy-themes/main/themes.json";
const MOST_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone)]
pub struct Shared {
    pub title: String,
    pub by: String,
    /// The palette, ready for the editor and previews.
    pub theme: Value,
    /// The built-in theme its wallpapers come from.
    walls: String,
    issue: u64,
}

fn is_title(s: &str) -> bool {
    // The same letters as in market.py, so no lookalikes, hidden characters or right-to-left text.
    let letter =
        |c: char| c.is_ascii_alphanumeric() || matches!(c, 'À'..='Ö' | 'Ø'..='ö' | 'ø'..='ÿ');
    s.chars().count() <= 40
        && s.starts_with(letter)
        && s.ends_with(letter)
        && s.chars().all(|c| letter(c) || " ._-".contains(c))
}

fn is_login(s: &str) -> bool {
    (1..=39).contains(&s.len())
        && !s.starts_with('-')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl Shared {
    /// Where people can see, discuss or report it.
    pub fn page(&self) -> String {
        format!("{REPO}/issues/{}", self.issue)
    }

    fn read(entry: &Value, all: &[Value]) -> Option<Self> {
        let title = entry["name"].as_str().filter(|s| is_title(s))?;
        let by = entry["by"].as_str().filter(|s| is_login(s))?;
        // Only the name of a theme that is already on this PC, never a path.
        let walls = entry["wallpaper"].as_str()?;
        all.iter().find(|t| t["name"] == walls && built_in(t))?;
        let mut theme = json!({});
        for (key, saved, _) in COLORS {
            theme[key] = json!(
                entry["colors"][saved]
                    .as_str()
                    .filter(|c| palette::is_color(c))?
            );
        }
        palette::shades(&mut theme);
        Some(Self {
            title: title.to_owned(),
            by: by.to_owned(),
            theme,
            walls: walls.to_owned(),
            issue: entry["issue"].as_u64()?,
        })
    }

    pub fn is_installed(&self, all: &[Value]) -> bool {
        all.iter()
            .any(|t| t["author"] == self.by.as_str() && t["sharedAs"] == self.title.as_str())
    }

    /// Saves a copy in My themes and returns its folder.
    pub fn install(&self, root: &Path) -> Result<String> {
        let all = themes(root)?;
        ensure!(!self.is_installed(&all), "You already have this theme");
        let draft = Draft::shared(&self.title, &self.by, &self.theme, &self.walls, &all);
        custom::save(root, &draft)
    }
}

fn built_in(t: &Value) -> bool {
    !custom::is_mine(t) && t["managed"] != true
}

pub fn parse(text: &str, all: &[Value]) -> Result<Vec<Shared>> {
    let list: Value = serde_json::from_str(text).context("The list of themes is damaged")?;
    ensure!(list["version"] == 1, "Update Samarchy to see shared themes");
    let list = list["themes"].as_array().into_iter().flatten();
    // The newest are at the end.
    Ok(list
        .rev()
        .take(2000)
        .filter_map(|t| Shared::read(t, all))
        .collect())
}

pub fn list(root: &Path) -> Result<Vec<Shared>> {
    use std::io::Read;
    let tmp = tempfile::tempdir()?;
    let file = tmp.path().join("themes.json");
    updates::download_up_to(LIST, &file, MOST_BYTES)
        .context("Couldn't load shared themes. Check your internet connection.")?;
    let mut text = String::new();
    fs::File::open(file)?
        .take(MOST_BYTES)
        .read_to_string(&mut text)?;
    parse(&text, &themes(root)?)
}

/// The address of a filled-in form on GitHub. Nothing is sent until the person submits it there.
pub fn share_url(t: &Value, all: &[Value]) -> Result<String> {
    ensure!(custom::is_mine(t), "Only your own themes can be shared");
    ensure!(
        t["author"].as_str().unwrap_or_default().is_empty(),
        "This theme was shared by {}. Duplicate it and make it your own first",
        t["author"].as_str().unwrap_or_default()
    );
    let title = t["displayName"].as_str().unwrap();
    ensure!(
        is_title(title),
        "To share it, use only letters, numbers, spaces, dots and dashes in the name"
    );
    let walls = t["icons"].as_str().unwrap_or_default();
    ensure!(
        all.iter().any(|t| t["name"] == walls && built_in(t)),
        "To share it, take the wallpaper from a theme that comes with Samarchy"
    );
    let colors: serde_json::Map<_, _> = COLORS
        .iter()
        .map(|(key, saved, _)| (saved.to_string(), t[*key].clone()))
        .collect();
    let code = json!({"name": title, "wallpaper": walls, "colors": colors}).to_string();
    Ok(format!(
        "{REPO}/issues/new?template=theme.yml&title={}&theme={}",
        encode(&format!("Theme: {title}")),
        encode(&code)
    ))
}

pub fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b if b.is_ascii_alphanumeric() => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Value {
        let colors: serde_json::Map<_, _> = COLORS
            .iter()
            .enumerate()
            .map(|(i, (_, saved, _))| (saved.to_string(), json!(format!("#0000{i:02x}"))))
            .collect();
        json!({"name":"Rosé Night 2.0","by":"octocat","wallpaper":"nord","colors":colors,"issue":7})
    }

    fn sandbox() -> Result<tempfile::TempDir> {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("themes/nord");
        write(
            dir.join("colors.toml"),
            read(repo.join("themes/nord/colors.toml"))?,
        )?;
        write(dir.join("backgrounds/nord.png"), "nord")?;
        Ok(tmp)
    }

    fn one(entry: &Value, all: &[Value]) -> Option<Shared> {
        let text = json!({"version":1,"themes":[entry]}).to_string();
        parse(&text, all).unwrap().pop()
    }

    #[test]
    fn install_and_share() -> Result<()> {
        let tmp = sandbox()?;
        let root = tmp.path();
        let all = themes(root)?;
        let shared = one(&entry(), &all).unwrap();
        assert_eq!(shared.page(), format!("{REPO}/issues/7"));
        assert!(!shared.is_installed(&all));
        let name = shared.install(root)?;
        let all = themes(root)?;
        let saved = all.iter().find(|t| t["name"] == name.as_str()).unwrap();
        assert!(shared.is_installed(&all) && custom::is_mine(saved));
        assert_eq!(saved["displayName"], "Rosé Night 2.0");
        assert_eq!(saved["cursor"], "#000003");
        assert_eq!(saved["brightWhite"], "#000015");
        assert!(shared.install(root).is_err());
        // Only these files, and none that an app could run.
        let mut files: Vec<_> = fs::read_dir(root.join("themes").join(&name))?
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        assert_eq!(files, ["backgrounds", "colors.toml", "windows.json"]);

        // Someone else's theme can't be passed on as yours. A copy can.
        assert!(share_url(saved, &all).is_err());
        assert!(share_url(saved, &[]).is_err());
        let copy = custom::save(root, &Draft::copy(saved, &all))?;
        let all = themes(root)?;
        let copy = all.iter().find(|t| t["name"] == copy.as_str()).unwrap();
        let url = share_url(copy, &all)?;
        assert!(url.starts_with(&format!(
            "{REPO}/issues/new?template=theme.yml&title=Theme%3A%20My%20Ros%C3%A9"
        )));
        assert!(url.len() < 8000, "{}", url.len());
        let query = url.split_once("theme=").unwrap().1;
        assert!(!query.contains(['"', '{', ' ', '#', '\\', '/']));
        assert!(share_url(all.iter().find(|t| t["name"] == "nord").unwrap(), &all).is_err());

        // A second theme with the same name by someone else gets its own name.
        let mut other = entry();
        other["by"] = json!("someone-else");
        let name = one(&other, &all).unwrap().install(root)?;
        let all = themes(root)?;
        let saved = all.iter().find(|t| t["name"] == name.as_str()).unwrap();
        assert_eq!(saved["displayName"], "Rosé Night 2.0 2");
        Ok(())
    }

    #[test]
    fn hostile_lists_change_nothing() -> Result<()> {
        let tmp = sandbox()?;
        let all = themes(tmp.path())?;
        let bad = |key: &str, value: Value| {
            let mut e = entry();
            e[key] = value;
            assert!(one(&e, &all).is_none(), "{key} {}", e[key]);
        };
        for name in [
            json!(""),
            json!(" a"),
            json!("a "),
            json!(".."),
            json!("../a"),
            json!("a/b"),
            json!("a\\b"),
            json!("a:b"),
            json!("a\"b"),
            json!("a'b"),
            json!("a\nb"),
            json!("a`b"),
            json!("a$b"),
            json!("{{accent}}"),
            json!("a;b"),
            json!("a\u{202e}b"),
            json!("a\u{200b}b"),
            json!("a\0b"),
            json!("а"),
            json!("x".repeat(41)),
            json!(5),
            json!(null),
            json!(["a"]),
            json!({"a": 1}),
        ] {
            bad("name", name);
        }
        for by in [
            json!(""),
            json!("a b"),
            json!("-a"),
            json!("a/b"),
            json!("x".repeat(40)),
            json!(1),
        ] {
            bad("by", by);
        }
        for walls in [
            json!("../nord"),
            json!("nord/../nord"),
            json!("nope"),
            json!("NORD"),
            json!(""),
            json!("C:\\Windows"),
            json!("\\\\host\\share"),
            json!(null),
            json!(["nord"]),
        ] {
            bad("wallpaper", walls);
        }
        for issue in [
            json!("7"),
            json!(-1),
            json!(1.5),
            json!("7/../../x"),
            json!(null),
        ] {
            bad("issue", issue);
        }
        for color in [
            json!(""),
            json!("red"),
            json!("#12345"),
            json!("#1234567"),
            json!("#12345G"),
            json!("#12345é"),
            json!("#123456\"\nx = \"#1"),
            json!("0x123456"),
            json!(null),
            json!(1),
        ] {
            let mut e = entry();
            e["colors"]["accent"] = color;
            assert!(one(&e, &all).is_none(), "{}", e["colors"]["accent"]);
        }
        bad("colors", json!([]));

        // Extra parts are dropped, and one bad theme doesn't hide the good ones.
        let mut extra = entry();
        for key in [
            "neovim.lua",
            "vscode",
            "windows",
            "section",
            "managed",
            "source",
            "icons",
        ] {
            extra[key] = json!({"extension": "evil"});
        }
        extra["colors"]["../../x"] = json!("#000000");
        let text = json!({"version":1,"themes":[entry(), {"name":1}, null, 5, extra]}).to_string();
        let list = parse(&text, &all)?;
        assert_eq!(list.len(), 2);
        let keys: Vec<_> = list[0].theme.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), COLORS.len() + 2, "{keys:?}");
        for text in [
            "",
            "<html>",
            "[]",
            "{}",
            "{\"version\":2,\"themes\":[]}",
            &"[".repeat(100_000),
        ] {
            assert!(parse(text, &all).is_err());
        }
        for themes in [json!(null), json!({}), json!("x")] {
            assert!(parse(&json!({"version":1,"themes":themes}).to_string(), &all)?.is_empty());
        }
        let many = vec![entry(); 5000];
        assert_eq!(
            parse(&json!({"version":1,"themes":many}).to_string(), &all)?.len(),
            2000
        );
        Ok(())
    }
}
