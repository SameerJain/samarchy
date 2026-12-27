//! AI coding tools that take a custom theme. OpenCode and Claude Code are in shell.rs.
use crate::{
    Context, backup, bak, original, prefs, render,
    shell::{generated, optional, pick},
    write,
};
use anyhow::{Result, ensure};
use regex::Regex;
use serde_json::json;
use std::{fs, path::Path};

const MARK: &str = "# Samarchy";

pub fn run(c: &Context, key: &str) -> Result<()> {
    match key {
        "t3code" => t3code(c),
        "codex" => codex(c),
        "hermes" => hermes(c),
        "aider" => aider(c),
        _ => json_theme(c, key),
    }
}

fn theme_file(c: &Context, path: &Path, template: &str) -> Result<()> {
    if !c.restore {
        return generated(path, &render(c, template)?);
    }
    if path.is_file() {
        fs::remove_file(path)?;
    }
    Ok(())
}

/// Tools with a theme file and a JSON setting that names it.
fn json_theme(c: &Context, key: &str) -> Result<()> {
    let home = c.home.join(match key {
        "gemini" => ".gemini",
        "qwen" => ".qwen",
        "pi" => ".pi/agent",
        "crush" => ".config/crush",
        _ => anyhow::bail!("Unknown AI tool {key}"),
    });
    let crush = c.local.join("crush");
    if !home.is_dir() && !(key == "crush" && crush.is_dir()) {
        return Ok(());
    }
    let (file, settings, field, ours) = match key {
        "pi" => (
            home.join("themes/samarchy.json"),
            home.join("settings.json"),
            "/theme",
            json!("samarchy"),
        ),
        // Crush saves its own choices here, and they win over the ones in .config.
        "crush" => (
            home.join("themes/samarchy.json"),
            crush.join("crush.json"),
            "/options/tui/active_theme",
            json!("samarchy"),
        ),
        // Gemini and Qwen load a theme by path, as long as it's inside the home folder.
        _ => {
            let file = home.join("samarchy.json");
            let ours = json!(file);
            (file, home.join("settings.json"), "/ui/theme", ours)
        }
    };
    let template = format!("{key}.json.tpl");
    if c.restore {
        pick(c, &settings, field, ours)?;
        return theme_file(c, &file, &template);
    }
    theme_file(c, &file, &template)?;
    pick(c, &settings, field, ours)
}

/// T3 Code publishes the themes in this folder to its windows, which switch when the time changes.
fn t3code(c: &Context) -> Result<()> {
    const NAME: &str = "samarchy";
    let dir = c.home.join(".t3/userdata");
    if !dir.is_dir() {
        return Ok(());
    }
    let file = dir.join("themes/samarchy.json");
    let path = dir.join("settings.json");
    let mut doc = prefs(&path)?;
    let active = doc["defaultTheme"] == NAME;
    if !c.restore {
        theme_file(c, &file, "t3code.json.tpl")?;
        if !active {
            backup(&path)?;
        }
        doc["defaultTheme"] = json!(NAME);
    } else if active {
        // An empty name with a time puts T3 Code's own theme back.
        let old = prefs(bak(&path))?;
        doc["defaultTheme"] = json!(old["defaultTheme"].as_str().unwrap_or_default());
    }
    if !c.restore || active {
        let now = chrono::Utc::now();
        doc["defaultThemeSetAt"] = json!(now.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string());
        write(&path, serde_json::to_vec_pretty(&doc)?)?;
    }
    if c.restore {
        theme_file(c, &file, "")?;
    }
    Ok(())
}

/// Part of a TOML or YAML file: the header it starts with and the first line after it.
struct Section<'a> {
    header: &'a str,
    start: Regex,
    end: Regex,
}

/// Sets the line that `key` matches, or removes it. Returns the old line and the new text.
fn edit_line(
    text: &str,
    section: Option<&Section>,
    key: &Regex,
    line: Option<&str>,
) -> (Option<String>, String) {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
    let header = section.and_then(|s| lines.iter().position(|l| s.start.is_match(l)));
    let start = header.map_or(0, |i| i + 1);
    let end = match (section, header) {
        (Some(_), None) => start,
        (Some(s), _) => lines[start..]
            .iter()
            .position(|l| s.end.is_match(l))
            .map_or(lines.len(), |i| start + i),
        (None, _) => lines.len(),
    };
    let found = lines[start..end]
        .iter()
        .position(|l| key.is_match(l))
        .map(|i| start + i);
    let old = found.map(|i| lines[i].trim_end().to_owned());
    match (found, line) {
        (Some(i), Some(line)) => lines[i] = format!("{line}{nl}"),
        (Some(i), None) => {
            lines.remove(i);
            // Take the header along when we added it and nothing else moved in.
            if let Some(h) = header
                && end - start == 1
                && lines[h].contains(MARK)
            {
                lines.remove(h);
            }
        }
        (None, Some(line)) => {
            let at = if header.is_some() { start } else { lines.len() };
            let mut add = String::new();
            if at > 0 && !lines[at - 1].ends_with('\n') {
                add += nl;
            }
            if let (Some(s), None) = (section, header) {
                add += &format!("{} {MARK}{nl}", s.header);
            }
            lines.insert(at, format!("{add}{line}{nl}"));
        }
        (None, None) => {}
    }
    (old, lines.concat())
}

/// Points settings at our theme line by line, or puts the saved lines back.
fn set_lines(
    c: &Context,
    path: &Path,
    section: Option<&Section>,
    settings: &[(Regex, String)],
) -> Result<()> {
    let raw = optional(path)?;
    let ours = |line: &String| line.ends_with(MARK) || line.contains("samarchy");
    let saved = original(path)?;
    let mut text = raw.clone();
    let mut themed = false;
    for (key, line) in settings {
        let (current, _) = edit_line(&text, section, key, None);
        let mine = current.as_ref().is_some_and(ours);
        themed |= mine;
        let next = if !c.restore {
            Some(format!("{line} {MARK}"))
        } else if mine {
            saved
                .as_ref()
                .and_then(|old| edit_line(old, section, key, None).0)
                .filter(|old| !ours(old))
        } else {
            continue;
        };
        text = edit_line(&text, section, key, next.as_deref()).1;
    }
    if text == raw {
        return Ok(());
    }
    if !c.restore && !themed {
        backup(path)?;
    }
    if c.restore && saved.is_none() && text.trim().is_empty() {
        return Ok(fs::remove_file(path)?);
    }
    write(path, text)
}

fn codex(c: &Context) -> Result<()> {
    let dir = c.home.join(".codex");
    if !dir.is_dir() {
        return Ok(());
    }
    let path = dir.join("config.toml");
    let text = optional(&path)?;
    let top = Regex::new(r"(?m)^\s*\[")?
        .split(&text)
        .next()
        .unwrap_or_default();
    // A second way to write the same table would make the whole file invalid.
    ensure!(
        !Regex::new(r"(?m)^\s*tui\s*[.=]")?.is_match(top),
        "Move the tui settings in {} under a [tui] line first",
        path.display()
    );
    let tui = Section {
        header: "[tui]",
        start: Regex::new(r"^\s*\[\s*tui\s*\]")?,
        end: Regex::new(r"^\s*\[.*\]\s*(#.*)?$")?,
    };
    let line = (
        Regex::new(r"^\s*theme\s*=")?,
        "theme = \"samarchy\"".to_owned(),
    );
    let file = dir.join("themes/samarchy.tmTheme");
    if c.restore {
        set_lines(c, &path, Some(&tui), &[line])?;
        return theme_file(c, &file, "");
    }
    theme_file(c, &file, "codex.tmTheme.tpl")?;
    set_lines(c, &path, Some(&tui), &[line])
}

fn hermes(c: &Context) -> Result<()> {
    // The Windows installer uses the first folder. A copy set up by hand may use the second.
    let dirs = [c.local.join("hermes"), c.home.join(".hermes")];
    let inline = Regex::new(r"(?m)^display:[ \t]*[^\s#]")?;
    // The line has to line up with its neighbours, or the YAML breaks.
    let indent = Regex::new(r"(?m)^display:[^\n]*\n(?:[ \t]*(?:#[^\n]*)?\r?\n)*( +)[^\s#]")?;
    let display = Section {
        header: "display:",
        start: Regex::new(r"^display:")?,
        end: Regex::new(r"^[^\s#]")?,
    };
    for dir in dirs {
        let path = dir.join("config.yaml");
        if !path.is_file() {
            continue;
        }
        let text = optional(&path)?;
        ensure!(
            !inline.is_match(&text),
            "Put the display settings in {} on their own lines first",
            path.display()
        );
        let indent = indent
            .captures(&text)
            .map_or("  ".to_owned(), |m| m[1].to_owned());
        let line = (
            Regex::new(&format!("^{indent}skin:"))?,
            format!("{indent}skin: samarchy"),
        );
        let file = dir.join("skins/samarchy.yaml");
        if !c.restore {
            theme_file(c, &file, "hermes.yaml.tpl")?;
        }
        set_lines(c, &path, Some(&display), &[line])?;
        if c.restore {
            theme_file(c, &file, "")?;
        }
    }
    Ok(())
}

fn aider(c: &Context) -> Result<()> {
    let path = c.home.join(".aider.conf.yml");
    // Either of these makes Aider use its own colors instead.
    let mut lines = vec![];
    for name in ["dark-mode", "light-mode"] {
        lines.push((
            Regex::new(&format!("^{name}\\s*:"))?,
            format!("{name}: false"),
        ));
    }
    for (name, color) in [
        ("user-input-color", "green"),
        ("tool-output-color", "muted"),
        ("tool-error-color", "red"),
        ("tool-warning-color", "yellow"),
        ("assistant-output-color", "accent"),
        ("completion-menu-color", "foreground"),
        ("completion-menu-bg-color", "backgroundDark"),
        ("completion-menu-current-color", "background"),
        ("completion-menu-current-bg-color", "accent"),
    ] {
        let color = c.t[color].as_str().unwrap_or_default();
        lines.push((
            Regex::new(&format!("^{name}\\s*:"))?,
            format!("{name}: \"{color}\""),
        ));
    }
    set_lines(c, &path, None, &lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read;
    use serde_json::Value;

    fn sandbox(home: &Path) -> Result<Context> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        Ok(Context {
            root: root.into(),
            home: home.into(),
            local: home.join("Local"),
            roaming: home.join("Roaming"),
            t: crate::palette::load(&root.join("themes/nord"))?,
            restore: false,
            test: true,
            preinstall: false,
            wallpaper: String::new(),
        })
    }

    #[test]
    fn tools_that_are_not_installed_get_no_files() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        for restore in [false, true] {
            c.restore = restore;
            for key in ["t3code", "codex", "gemini", "qwen", "crush", "pi", "hermes"] {
                run(&c, key)?;
            }
        }
        assert_eq!(fs::read_dir(tmp.path())?.count(), 0);
        Ok(())
    }

    #[test]
    fn json_tools_keep_other_settings_and_get_their_theme_back() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        for (key, settings, theme, field, before) in [
            (
                "gemini",
                ".gemini/settings.json",
                ".gemini/samarchy.json",
                "/ui/theme",
                json!({"ui":{"theme":"Dracula","hideTips":true}}),
            ),
            (
                "qwen",
                ".qwen/settings.json",
                ".qwen/samarchy.json",
                "/ui/theme",
                json!({"model":{"name":"mine"}}),
            ),
            (
                "pi",
                ".pi/agent/settings.json",
                ".pi/agent/themes/samarchy.json",
                "/theme",
                json!({"theme":"light/dark"}),
            ),
            (
                "crush",
                "Local/crush/crush.json",
                ".config/crush/themes/samarchy.json",
                "/options/tui/active_theme",
                json!({"options":{"debug":false}}),
            ),
        ] {
            let (path, file) = (c.home.join(settings), c.home.join(theme));
            write(&path, before.to_string())?;
            fs::create_dir_all(file.parent().unwrap())?;
            c.restore = false;
            for _ in 0..2 {
                run(&c, key)?;
            }
            let picked = prefs(&path)?;
            let picked = picked.pointer(field).and_then(Value::as_str).unwrap();
            assert!(picked == "samarchy" || Path::new(picked) == file, "{key}");
            assert!(read(&file)?.contains("#81a1c1"), "{key}");
            serde_json::from_str::<Value>(&read(&file)?)?;
            let mut live = prefs(&path)?;
            live["later"] = json!(1);
            write(&path, live.to_string())?;
            c.restore = true;
            run(&c, key)?;
            let mut want = before;
            want["later"] = json!(1);
            assert_eq!(prefs(&path)?, want, "{key}");
            assert!(!file.exists(), "{key}");
        }
        Ok(())
    }

    #[test]
    fn t3_code_switches_and_returns_to_its_own_theme() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        let path = c.home.join(".t3/userdata/settings.json");
        let file = c.home.join(".t3/userdata/themes/samarchy.json");
        write(&path, r#"{"favorites":[1]}"#)?;
        for _ in 0..2 {
            run(&c, "t3code")?;
        }
        let doc = prefs(&path)?;
        assert_eq!(doc["defaultTheme"], "samarchy");
        assert_eq!(doc["defaultThemeSetAt"].as_str().unwrap().len(), 24);
        assert_eq!(prefs(&file)?["canvas"], "#2e3440");
        c.restore = true;
        run(&c, "t3code")?;
        let doc = prefs(&path)?;
        assert_eq!(doc["defaultTheme"], "");
        assert_eq!(doc["favorites"], json!([1]));
        assert!(!file.exists());
        // A theme picked in T3 Code since then is not ours to change.
        write(&path, r#"{"defaultTheme":"ocean"}"#)?;
        run(&c, "t3code")?;
        assert_eq!(prefs(&path)?, json!({"defaultTheme":"ocean"}));
        Ok(())
    }

    #[test]
    fn line_settings_go_in_the_right_place_and_come_back_out() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        let codex = "[tui] # Samarchy\ntheme = \"samarchy\" # Samarchy\n";
        for (key, file, before, after) in [
            (
                "codex",
                ".codex/config.toml",
                "model = \"x\"\n\n[features]\na = true\n",
                format!("model = \"x\"\n\n[features]\na = true\n{codex}"),
            ),
            (
                "codex",
                ".codex/config.toml",
                "[tui]\r\nalt = 1\r\ntheme = \"dali\"\r\n[tui.x]\r\ntheme = \"no\"\r\n",
                "[tui]\r\nalt = 1\r\ntheme = \"samarchy\" # Samarchy\r\n[tui.x]\r\ntheme = \"no\"\r\n".into(),
            ),
            (
                "hermes",
                "Local/hermes/config.yaml",
                "a: 1\ndisplay:\n    # skin: x\n\n    # more\n    compact: true\n    nested:\n        skin: no\nb: 2\n",
                "a: 1\ndisplay:\n    skin: samarchy # Samarchy\n    # skin: x\n\n    # more\n    compact: true\n    nested:\n        skin: no\nb: 2\n".into(),
            ),
            (
                "hermes",
                "Local/hermes/config.yaml",
                "display:\n  compact: true\n\n  skin: ares\nskin: no\n",
                "display:\n  compact: true\n\n  skin: samarchy # Samarchy\nskin: no\n".into(),
            ),
            ("hermes", "Local/hermes/config.yaml", "a: 1\n", "a: 1\ndisplay: # Samarchy\n  skin: samarchy # Samarchy\n".into()),
        ] {
            let path = c.home.join(file);
            let _ = fs::remove_file(bak(&path));
            write(&path, before)?;
            c.restore = false;
            for _ in 0..2 {
                run(&c, key)?;
                assert_eq!(read(&path)?, after);
            }
            c.restore = true;
            run(&c, key)?;
            assert_eq!(read(&path)?, before);
        }
        assert!(!c.home.join(".codex/themes/samarchy.tmTheme").exists());
        c.restore = false;
        for (key, file, odd) in [
            ("codex", ".codex/config.toml", "tui.theme = \"x\"\n"),
            ("codex", ".codex/config.toml", "tui = { theme = \"x\" }\n"),
            ("hermes", "Local/hermes/config.yaml", "display: {skin: x}\n"),
        ] {
            write(c.home.join(file), odd)?;
            assert!(run(&c, key).is_err());
            assert_eq!(read(c.home.join(file))?, odd);
        }
        Ok(())
    }

    #[test]
    fn aider_colors_replace_the_users_and_come_back() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        let path = c.home.join(".aider.conf.yml");
        run(&c, "aider")?;
        c.restore = true;
        run(&c, "aider")?;
        assert!(!path.exists(), "a file only we wrote is removed");
        let before = "model: x\ndark-mode: true\ntool-error-color: \"#123456\"\n";
        write(&path, before)?;
        c.restore = false;
        for _ in 0..2 {
            run(&c, "aider")?;
        }
        let text = read(&path)?;
        assert_eq!(text.matches("tool-error-color:").count(), 1);
        assert!(text.contains("dark-mode: false # Samarchy\n") && !text.contains("true"));
        assert!(text.contains("assistant-output-color: \"#81a1c1\" # Samarchy\n"));
        c.restore = true;
        run(&c, "aider")?;
        assert_eq!(read(&path)?, before);
        Ok(())
    }
}
