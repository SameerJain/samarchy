use crate::{Context, backup, original, palette::blend, read, render, write};
use anyhow::{Context as _, Result, ensure};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const LOCAL: &str = "samarchy-local.palette-themes";
const THEME: &str = "workbench.colorTheme";

pub fn run(c: &Context, key: &str) -> Result<()> {
    match key {
        "vscode" | "cursor" | "vscodium" | "insiders" | "windsurf" => editor(c, key),
        "sublime" | "zed" | "jetbrains" | "nvim" if c.preinstall => Ok(()),
        "sublime" => sublime(c),
        "zed" => zed(c),
        "terminal" => terminal(c),
        "jetbrains" => jetbrains(c),
        "nvim" => nvim(c),
        _ => anyhow::bail!("Unknown editor {key}"),
    }
}

fn baseline(c: &Context) -> Result<Value> {
    let file = c.root.join("factory/baseline.json");
    if !c.test && file.try_exists()? {
        let mut base: Value = serde_json::from_str(&read(file)?)?;
        return Ok(base
            .get_mut("observedOriginals")
            .map(Value::take)
            .unwrap_or_default());
    }
    Ok(Value::Null)
}

// Tokenize strings before comments so URLs and quoted settings stay intact.
// Values are raw JSON, so an object setting survives a round trip untouched.
fn edit_setting(raw: &str, key: &str, wanted: Option<&str>) -> Result<(Option<String>, String)> {
    let quoted = serde_json::to_string(key)?;
    let lexer = Regex::new(r#"(?s)//[^\r\n]*|/\*.*?\*/|"(?:\\.|[^"\\])*"|[^\s]"#)?;
    let tokens: Vec<_> = lexer
        .find_iter(raw)
        .filter(|m| !m.as_str().starts_with('/'))
        .collect();
    let mut out = raw.to_owned();
    if tokens.is_empty() {
        if wanted.is_some() {
            return edit_setting(&format!("{raw}\n{{}}"), key, wanted);
        }
        return Ok((None, out));
    }
    ensure!(
        tokens[0].as_str() == "{" && tokens.last().unwrap().as_str() == "}",
        "Expected settings object"
    );
    let mut depth = 0;
    let mut found = None;
    for (i, tok) in tokens.iter().enumerate() {
        match tok.as_str() {
            "{" | "[" => depth += 1,
            "}" | "]" => depth -= 1,
            s if s == quoted && depth == 1 && tokens[i + 1].as_str() == ":" => found = Some(i),
            _ => {}
        }
    }
    ensure!(depth == 0, "Unbalanced settings");
    if let Some(i) = found {
        let mut last = i + 2;
        let mut depth = 0;
        loop {
            match tokens.get(last).context("Missing value")?.as_str() {
                "{" | "[" => depth += 1,
                "}" | "]" => depth -= 1,
                _ => {}
            }
            if depth == 0 && matches!(tokens[last + 1].as_str(), "," | "}") {
                break;
            }
            last += 1;
        }
        let value = tokens[i + 2].start()..tokens[last].end();
        let old = raw[value.clone()].to_owned();
        if let Some(new) = wanted {
            out.replace_range(value, new);
        } else {
            let mut start = tokens[i].start();
            let mut end = value.end;
            if let Some(comma) = tokens.get(last + 1).filter(|m| m.as_str() == ",") {
                end = comma.end();
            } else if tokens[i - 1].as_str() == "," {
                out.replace_range(tokens[i - 1].range(), "");
                start -= 1;
                end -= 1;
            }
            let prefix = &out[tokens[0].end()..start];
            if prefix == "\n  " || prefix == "\r\n  " {
                start = tokens[0].end();
            }
            out.replace_range(start..end, "");
        }
        return Ok((Some(old), out));
    }
    if let Some(new) = wanted {
        let nl = if raw.contains("\r\n") { "\r\n" } else { "\n" };
        let comma = if tokens.len() > 2 { "," } else { "" };
        out.insert_str(tokens[0].end(), &format!("{nl}  {quoted}: {new}{comma}"));
    }
    Ok((None, out))
}

// Points a setting at our theme, or on restore puts the saved value back.
fn setting(c: &Context, path: &Path, key: &str, ours: &str) -> Result<()> {
    let raw = if path.try_exists()? {
        read(path)?
    } else if c.restore {
        return Ok(());
    } else {
        String::new()
    };
    if !c.restore {
        let (current, out) = edit_setting(&raw, key, Some(ours))?;
        // A file that already has our value isn't the user's original.
        if current.as_deref() == Some(ours) {
            crate::check::kept(path);
            return Ok(());
        }
        backup(path)?;
        return write(path, out);
    }
    let saved = original(path)?;
    let old = match &saved {
        // 3.0.6 and older could back up our own file.
        Some(text) => edit_setting(text, key, None)?.0.filter(|v| v != ours),
        None => None,
    };
    let (current, out) = edit_setting(&raw, key, old.as_deref())?;
    if current.as_deref() != Some(ours) {
        return Ok(());
    }
    // We made this file, and nothing else was added to it.
    if saved.is_none() && out.trim() == "{}" {
        return Ok(fs::remove_file(path)?);
    }
    write(path, out)
}

fn theme_file(c: &Context, path: &Path, template: &str) -> Result<()> {
    if !c.restore {
        write(path, render(c, template)?)
    } else if path.is_file() {
        Ok(fs::remove_file(path)?)
    } else {
        Ok(())
    }
}

fn sublime(c: &Context) -> Result<()> {
    for app in ["Sublime Text", "Sublime Text 3"] {
        let root = c.roaming.join(app);
        if !root.is_dir() {
            continue;
        }
        let user = root.join("Packages/User");
        const FILE: &str = "Samarchy.sublime-color-scheme";
        let ours = format!("\"{FILE}\"");
        setting(
            c,
            &user.join("Preferences.sublime-settings"),
            "color_scheme",
            &ours,
        )?;
        theme_file(c, &user.join(FILE), "sublime.color-scheme.tpl")?;
    }
    Ok(())
}

fn zed(c: &Context) -> Result<()> {
    let root = c.roaming.join("Zed");
    if !root.is_dir() {
        return Ok(());
    }
    // Zed's own version of the theme, when Zed has it. Otherwise the same colors from us.
    let theirs = |t: &Value| -> Option<String> {
        let ext = &t["zed"]["extension"];
        let there = match ext.as_str() {
            Some(id) => c.local.join("Zed/extensions/installed").join(id).is_dir(),
            None => ext.is_null(),
        };
        let name = t["zed"]["theme"].as_str().filter(|_| there || c.restore)?;
        serde_json::to_string(name).ok()
    };
    let path = root.join("settings.json");
    let mut ours = "\"Samarchy\"".to_owned();
    if !c.restore {
        ours = theirs(&c.t).unwrap_or(ours);
    } else if path.is_file() {
        // Any of our themes can be the one in use.
        let current = edit_setting(&read(&path)?, "theme", None)?.0;
        ours = crate::palette::themes(&c.root)?
            .iter()
            .filter_map(theirs)
            .find(|name| current.as_ref() == Some(name))
            .unwrap_or(ours);
    }
    setting(c, &path, "theme", &ours)?;
    theme_file(c, &root.join("themes/samarchy.json"), "zed.theme.tpl")
}

fn editor(c: &Context, key: &str) -> Result<()> {
    let (cli, app, folder, field) = match key {
        "vscode" => ("code", "Code", ".vscode", "vscodeTheme"),
        "cursor" => ("cursor", "Cursor", ".cursor", "cursorTheme"),
        "vscodium" => ("codium", "VSCodium", ".vscode-oss", ""),
        "insiders" => ("code-insiders", "Code - Insiders", ".vscode-insiders", ""),
        "windsurf" => ("windsurf", "Windsurf", ".windsurf", ""),
        _ => anyhow::bail!("Unknown editor {key}"),
    };
    let dir = c.home.join(folder).join("extensions");
    if c.preinstall {
        if c.test
            || c.restore
            || (!dir.exists() && !c.roaming.join(app).exists() && cli_path(cli).is_none())
        {
            return Ok(());
        }
        // The caller already visits every theme during preinstall.
        if let Some(id) = c.t["vscode"]["extension"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            if !install(c, cli, &dir, id)? {
                eprintln!("{cli}: unavailable extension {id}");
            }
        }
        return Ok(());
    }
    let path = c.roaming.join(app).join("User/settings.json");
    if !path.is_file() {
        return Ok(());
    }
    let raw = read(&path)?;
    let name = if c.restore {
        if let Some(v) = baseline(c)?.get(field) {
            v.as_str().map(serde_json::to_string).transpose()?
        } else if let Some(old) = original(&path)? {
            edit_setting(&old, THEME, None)?.0
        } else {
            return Ok(());
        }
    } else {
        let vs = &c.t["vscode"];
        let Some(label) = vs["colorTheme"].as_str().filter(|s| !s.is_empty()) else {
            return Ok(());
        };
        let id = vs["extension"].as_str().filter(|s| !s.is_empty());
        let mut label = label;
        if let Some(id) = id.filter(|_| !c.test) {
            // Offline, or a store without this extension: our own version has the same colors.
            if !install(c, cli, &dir, id).unwrap_or(false) {
                ensure!(
                    install(c, cli, &dir, LOCAL)?,
                    "{cli}: could not add {label}"
                );
                label = local_label(&c.t)?;
            }
        }
        Some(serde_json::to_string(label)?)
    };
    let (_, out) = edit_setting(&raw, THEME, name.as_deref())?;
    if !c.restore {
        backup(&path)?;
    }
    if out != raw {
        if c.restore && out.trim() == "{}" && original(&path)?.is_some_and(|s| s.trim().is_empty())
        {
            crate::restore(&path)?;
        } else {
            write(path, out)?;
        }
    }
    Ok(())
}

fn cli_path(cli: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .flat_map(|p| ["cmd", "exe"].map(|ext| p.join(format!("{cli}.{ext}"))))
        .find(|p| p.is_file())
}

fn installed(dir: &Path, id: &str) -> Result<Option<PathBuf>> {
    if !dir.try_exists()? {
        return Ok(None);
    }
    let prefix = format!("{}-", id.to_ascii_lowercase());
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name
            .strip_prefix(&prefix)
            .is_some_and(|v| v.starts_with(|ch: char| ch.is_ascii_digit()))
            && entry.path().join("package.json").is_file()
        {
            return Ok(Some(entry.path()));
        }
    }
    Ok(None)
}

fn install(c: &Context, cli: &str, dir: &Path, id: &str) -> Result<bool> {
    ensure!(
        Regex::new(r"^[a-zA-Z0-9_][\w-]*\.[a-zA-Z0-9_][\w-]*$")?.is_match(id),
        "Invalid extension ID"
    );
    if id == LOCAL {
        let version = read(c.root.join("VERSION"))?;
        let version = version.trim().trim_start_matches('v');
        ensure!(
            Regex::new(r"^\d+\.\d+\.\d+[-.\w]*$")?.is_match(version),
            "Bad version"
        );
        let dest = dir.join(format!("{LOCAL}-{version}"));
        let themes = crate::palette::themes(&c.root)?;
        if c.preinstall
            && themes
                .iter()
                .find(|t| t["vscode"]["extension"] == LOCAL)
                .is_some_and(|first| first["name"] != c.t["name"])
        {
            return Ok(true);
        }
        let package = dest.join("package.json");
        let before = package.is_file().then(|| read(&package)).transpose()?;
        generate(&dest, version, &themes)?;
        register(dir, &dest, id, version)?;
        // The editor only looks at our theme list again when this file has a new time.
        if before.is_some_and(|old| read(&package).is_ok_and(|new| new != old)) {
            fs::File::options()
                .write(true)
                .open(dir.join("extensions.json"))?
                .set_modified(std::time::SystemTime::now())?;
        }
        return Ok(true);
    }
    if installed(dir, id)?.is_some() {
        return Ok(true);
    }
    let cmd = cli_path(cli);
    if let Some(path) = &cmd {
        let command = || {
            let mut cmd = Command::new(path);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            cmd
        };
        let _ = command().args(["--install-extension", id]).output()?;
        if installed(dir, id)?.is_some()
            || String::from_utf8_lossy(&command().arg("--list-extensions").output()?.stdout)
                .lines()
                .any(|s| s.eq_ignore_ascii_case(id))
        {
            return Ok(true);
        }
    }
    if cli != "code" {
        if let Some(src) = installed(&c.home.join(".vscode/extensions"), id)? {
            let package: Value = serde_json::from_str(&read(src.join("package.json"))?)?;
            let version = package["version"]
                .as_str()
                .context("Missing extension version")?;
            let dst = dir.join(src.file_name().unwrap());
            copy_extension(&src, &dst)?;
            register(dir, &dst, id, version)?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// The name of our own editor theme for a palette.
fn local_label(t: &Value) -> Result<&str> {
    t["windowsTerminal"]["schemeName"]
        .as_str()
        .context("Missing theme label")
}

fn copy_extension(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_extension(&entry.path(), &target)?;
        } else if kind.is_file() {
            write(target, fs::read(entry.path())?)?;
        }
    }
    Ok(())
}

fn register(dir: &Path, dest: &Path, id: &str, version: &str) -> Result<()> {
    let file = dir.join("extensions.json");
    let mut list: Vec<Value> = if file.try_exists()? {
        serde_json::from_str(&read(&file)?)?
    } else {
        vec![]
    };
    let name = dest.file_name().unwrap().to_string_lossy();
    let matches = |v: &Value| {
        v["identifier"]["id"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(id))
    };
    if list
        .iter()
        .any(|v| matches(v) && v["relativeLocation"].as_str() == Some(name.as_ref()))
    {
        return Ok(());
    }
    list.retain(|v| !matches(v));
    let path = dest.to_string_lossy().replace('\\', "/");
    list.push(json!({
        "identifier":{"id":id},"version":version,
        "location":{"$mid":1,"scheme":"file","path":format!("/{}",path.trim_start_matches('/'))},
        "relativeLocation":name,
        "metadata":{"installedTimestamp":chrono::Utc::now().timestamp_millis(),"pinned":true,"source":"vsix"}
    }));
    write(file, serde_json::to_vec(&list)?)
}

fn generate(dest: &Path, version: &str, themes: &[Value]) -> Result<()> {
    let mut entries = vec![];
    for t in themes {
        let name = t["name"].as_str().context("Missing theme name")?;
        let file = format!("themes/{name}.json");
        let muted = &t["muted"];
        let mut colors = json!({});
        let back = t["background"].as_str().context("Missing background")?;
        let text = t["foreground"].as_str().context("Missing foreground")?;
        // Shades between the background and the text, for panels and lines.
        let raised = json!(blend(back, text, 0.06));
        let hover = json!(blend(back, text, 0.1));
        let line = json!(blend(back, text, 0.16));
        for (color, keys) in [
            (
                &t["background"],
                "editor.background editorGutter.background tab.activeBackground breadcrumb.background \
                 panel.background terminal.background statusBar.background input.background \
                 button.foreground badge.foreground activityBarBadge.foreground",
            ),
            (
                &t["backgroundDark"],
                "sideBar.background activityBar.background titleBar.activeBackground \
                 titleBar.inactiveBackground editorGroupHeader.tabsBackground tab.inactiveBackground \
                 sideBarSectionHeader.background",
            ),
            (
                &t["foreground"],
                "foreground editor.foreground sideBar.foreground activityBar.foreground \
                 titleBar.activeForeground tab.activeForeground statusBar.foreground \
                 terminal.foreground input.foreground menu.foreground quickInput.foreground \
                 editorWidget.foreground editorLineNumber.activeForeground list.hoverForeground \
                 list.activeSelectionForeground list.inactiveSelectionForeground",
            ),
            (
                muted,
                "editorLineNumber.foreground descriptionForeground activityBar.inactiveForeground \
                 titleBar.inactiveForeground tab.inactiveForeground input.placeholderForeground \
                 gitDecoration.ignoredResourceForeground",
            ),
            (
                &t["accent"],
                "focusBorder tab.activeBorderTop activityBar.activeBorder panelTitle.activeBorder \
                 button.background badge.background activityBarBadge.background \
                 progressBar.background textLink.foreground textLink.activeForeground \
                 list.highlightForeground",
            ),
            (
                &raised,
                "editor.lineHighlightBackground editorWidget.background editorHoverWidget.background \
                 editorSuggestWidget.background quickInput.background menu.background \
                 dropdown.background notifications.background",
            ),
            (
                &hover,
                "list.hoverBackground list.inactiveSelectionBackground menu.selectionBackground",
            ),
            (
                &line,
                "list.activeSelectionBackground editorSuggestWidget.selectedBackground \
                 quickInputList.focusBackground editorIndentGuide.background1 panel.border \
                 sideBar.border input.border dropdown.border editorWidget.border editorGroup.border",
            ),
            (
                &t["cursor"],
                "editorCursor.foreground terminalCursor.foreground",
            ),
            (
                &t["selectionBackground"],
                "editor.selectionBackground terminal.selectionBackground",
            ),
            (
                &t["red"],
                "errorForeground editorError.foreground gitDecoration.deletedResourceForeground",
            ),
            (
                &t["yellow"],
                "editorWarning.foreground gitDecoration.modifiedResourceForeground \
                 editorBracketHighlight.foreground1",
            ),
            (
                &t["green"],
                "gitDecoration.untrackedResourceForeground gitDecoration.addedResourceForeground",
            ),
            (
                &t["blue"],
                "editorInfo.foreground editorBracketHighlight.foreground3",
            ),
            (&t["magenta"], "editorBracketHighlight.foreground2"),
        ] {
            for key in keys.split_whitespace() {
                colors[key] = color.clone();
            }
        }
        for name in crate::palette::ANSI {
            let key = format!("terminal.ansi{}{}", name[..1].to_uppercase(), &name[1..]);
            colors[key] = t[name].clone();
        }
        let tokens = [
            ("comment, punctuation.definition.comment", muted),
            ("keyword, storage, keyword.operator.new", &t["magenta"]),
            ("string, markup.inserted", &t["green"]),
            (
                "constant.numeric, constant.language, constant.character",
                &t["yellow"],
            ),
            (
                "entity.name.function, support.function, markup.heading",
                &t["blue"],
            ),
            (
                "entity.name.type, entity.name.class, support.type, support.class, string.regexp",
                &t["cyan"],
            ),
            (
                "entity.name.tag, variable.language, markup.deleted, invalid",
                &t["red"],
            ),
            (
                "entity.other.attribute-name, variable.parameter, markup.changed",
                &t["yellow"],
            ),
            (
                "support.type.property-name, meta.object-literal.key, markup.underline.link",
                &t["blue"],
            ),
            ("variable, keyword.operator, punctuation", &t["foreground"]),
        ]
        .map(|(scope, color)| json!({"scope":scope,"settings":{"foreground":color}}));
        write(
            dest.join(&file),
            serde_json::to_vec(&json!({"colors":colors,"tokenColors":tokens}))?,
        )?;
        let mode = if t["windows"]["personalizeAppsLight"] == 1 {
            "vs"
        } else {
            "vs-dark"
        };
        entries.push(json!({"label":local_label(t)?,"uiTheme":mode,"path":format!("./{file}")}));
    }
    ensure!(!entries.is_empty(), "No local editor palettes");
    let package = json!({"name":"palette-themes","publisher":"samarchy-local","version":version,
        "displayName":"Samarchy Palettes","engines":{"vscode":"^1.70.0"},"categories":["Themes"],"contributes":{"themes":entries}});
    write(dest.join("package.json"), serde_json::to_vec(&package)?)
}

fn jetbrains(c: &Context) -> Result<()> {
    let root = c.roaming.join("JetBrains");
    if !root.is_dir() {
        return Ok(());
    }
    let rx = Regex::new(r#"<global_color_scheme\s+name\s*=\s*"([^"]+)""#)?;
    let base = if c.restore { baseline(c)? } else { Value::Null };
    let mut scheme = None;
    for ide in fs::read_dir(root)? {
        let ide = ide?;
        let path = ide.path().join("options/colors.scheme.xml");
        if !path.is_file() {
            continue;
        }
        let raw = read(&path)?;
        let Some(caps) = rx.captures(&raw) else {
            continue;
        };
        let current = caps.get(1).unwrap();
        let file = ide.path().join("colors/Samarchy.icls");
        let old = file.try_exists()?.then(|| read(&file)).transpose()?;
        if old
            .as_ref()
            .is_some_and(|s| !s.starts_with("<!-- created by Samarchy for Windows -->"))
        {
            continue;
        }
        let legacy = ide.path().join("colors/Omarchy.icls");
        let legacy_old = legacy.try_exists()?.then(|| read(&legacy)).transpose()?;
        if legacy_old
            .as_ref()
            .is_some_and(|s| !s.starts_with("<!-- created by Omarchy for Windows -->"))
        {
            continue;
        }
        let want = if c.restore {
            let key = ide.file_name().to_string_lossy().into_owned();
            if let Some(s) = base["jetbrainsSchemes"][&key]
                .as_str()
                .filter(|s| !s.is_empty())
            {
                ensure!(!s.contains(['"', '<']), "Invalid scheme name");
                s.to_owned()
            } else {
                let Some(saved) = original(&path)? else {
                    continue;
                };
                let Some(m) = rx.captures(&saved) else {
                    continue;
                };
                m[1].to_owned()
            }
        } else {
            let parent = if c.t["windows"]["personalizeAppsLight"] == 1 {
                "Default"
            } else {
                "Darcula"
            };
            if scheme.is_none() {
                scheme = Some(
                    render(c, "jetbrains.icls")?
                        .replace("PARENT", parent)
                        .replace('#', ""),
                );
            }
            backup(&path)?;
            if old != scheme {
                write(&file, scheme.as_ref().unwrap())?;
            }
            if legacy_old.is_some() {
                fs::remove_file(&legacy)?;
            }
            "Samarchy".to_string()
        };
        if want != current.as_str() {
            let mut next = raw.clone();
            next.replace_range(current.range(), &want);
            write(path, next)?;
        }
        if c.restore && want != "Samarchy" && want != "Omarchy" {
            if old.is_some() {
                fs::remove_file(&file)?;
            }
            if legacy_old.is_some() {
                fs::remove_file(&legacy)?;
            }
        }
    }
    Ok(())
}

fn nvim(c: &Context) -> Result<()> {
    let home = c.local.join("nvim");
    // Neovim runs fine without a config folder, so make one when it's installed.
    if !home.is_dir() && (c.restore || c.test || crate::shell::executable("nvim.exe").is_none()) {
        return Ok(());
    }
    let plugins = home.join("lua/plugins");
    let themes = c.root.join("themes");
    let ours = |text: &str| -> Result<bool> {
        let line = text.trim_start_matches("-- ").trim_start_matches("\" ");
        if ["Samarchy", "Omarchy"]
            .iter()
            .any(|n| line.starts_with(&format!("created by {n} for Windows")))
        {
            return Ok(true);
        }
        // Older releases copied the upstream Lua spec verbatim.
        if themes.is_dir() {
            for entry in fs::read_dir(&themes)? {
                let file = entry?.path().join("neovim.lua");
                if file.is_file() && read(file)? == text {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    };
    // Writes or removes a file of ours, and leaves one the user wrote alone.
    let put = |path: &Path, text: Option<String>| -> Result<bool> {
        if path.is_file() {
            if !ours(&read(path)?)? {
                return Ok(false);
            }
            if text.is_none() {
                fs::remove_file(path)?;
            }
        }
        if let Some(text) = text {
            write(path, text)?;
        }
        Ok(true)
    };
    // LazyVim installs the plugin a theme names. Without one, Neovim loads our own colors.
    let mut plugin = None;
    let mut colors = None;
    if !c.restore {
        let name = c.t["name"].as_str().context("Missing theme name")?;
        ensure!(
            Path::new(name).file_name() == Some(std::ffi::OsStr::new(name)),
            "Invalid theme name"
        );
        let spec = themes.join(name).join("neovim.lua");
        // A plugin file is code, so one from a GitHub link never runs.
        if plugins.is_dir() && spec.is_file() && c.t["linked"] != true {
            plugin = Some(format!(
                "-- created by Samarchy for Windows\n{}",
                read(spec)?
            ));
        } else {
            colors = Some(render(c, "nvim.colorscheme.vim")?);
        }
    }
    put(&plugins.join("omarchy-theme.lua"), None)?;
    put(&home.join("colors/omarchy.vim"), None)?;
    put(&plugins.join("samarchy-theme.lua"), plugin)?;
    let mut load = colors
        .is_some()
        .then(|| "\" created by Samarchy for Windows\ncolorscheme samarchy\n".to_owned());
    if !put(&home.join("colors/samarchy.vim"), colors)? {
        load = None;
    }
    // Neovim runs this folder after init.lua and after LazyVim picks its own colors.
    put(&home.join("plugin/samarchy.vim"), load)?;
    Ok(())
}

fn scheme(t: &Value) -> Value {
    let mut s = json!({"name":t["windowsTerminal"]["schemeName"],"foreground":t["foregroundBright"],
        "cursorColor":t["cursor"],"purple":t["magenta"],"brightPurple":t["brightMagenta"]});
    for key in [
        "background",
        "selectionBackground",
        "black",
        "red",
        "green",
        "yellow",
        "blue",
        "cyan",
        "white",
        "brightBlack",
        "brightRed",
        "brightGreen",
        "brightYellow",
        "brightBlue",
        "brightCyan",
        "brightWhite",
    ] {
        s[key] = t[key].clone();
    }
    s
}

fn our_scheme(name: &Value) -> bool {
    name.as_str()
        .is_some_and(|s| s.starts_with("Samarchy ") || s.starts_with("Omarchy "))
}

/// What a profile can set to ignore the default colors.
const OWN_COLORS: [&str; 5] = [
    "colorScheme",
    "background",
    "foreground",
    "cursorColor",
    "selectionBackground",
];

fn same_profile(a: &Value, b: &Value) -> bool {
    let id = if a["guid"].is_string() {
        "guid"
    } else {
        "name"
    };
    a[id].is_string() && a[id] == b[id]
}

fn profile_list(wt: &Value) -> &[Value] {
    wt["profiles"]["list"].as_array().map_or(&[], Vec::as_slice)
}

/// Adds what changed after the backup to it, so Restore originals knows those colors too.
fn remember_own(orig: &mut Value, wt: &Value) -> bool {
    let mut added = false;
    if let Some(theme) = wt.get("theme") {
        if theme != WINDOW && orig.get("theme") != Some(theme) {
            orig["theme"] = theme.clone();
            added = true;
        }
    }
    for p in profile_list(wt) {
        let mine = OWN_COLORS
            .iter()
            .any(|k| !p[*k].is_null() && !our_scheme(&p[*k]));
        if mine && !profile_list(orig).iter().any(|o| same_profile(p, o)) {
            if let Some(list) = orig
                .pointer_mut("/profiles/list")
                .and_then(Value::as_array_mut)
            {
                list.push(p.clone());
                added = true;
            }
        }
    }
    added
}

const WINDOW: &str = "Samarchy";

/// The tab bar and window edges. A profile's colors only cover the text area.
fn window_theme(t: &Value) -> Value {
    let light = t["windows"]["personalizeAppsLight"] == 1;
    json!({
        "name": WINDOW,
        "tab": {"background": "terminalBackground"},
        "tabRow": {"background": t["backgroundDark"], "unfocusedBackground": t["backgroundDark"]},
        "window": {"applicationTheme": if light { "light" } else { "dark" }},
    })
}

fn remove_window_theme(wt: &mut Value) {
    if let Some(themes) = wt.get_mut("themes").and_then(Value::as_array_mut) {
        themes.retain(|t| t["name"] != WINDOW);
    }
}

fn use_scheme(profile: &mut serde_json::Map<String, Value>, name: &Value) {
    for key in OWN_COLORS {
        // Null also turns off a color from the app that added the profile, like Ubuntu's purple.
        profile.insert(key.into(), Value::Null);
    }
    profile.insert("colorScheme".into(), name.clone());
}

fn own_colors_back(profile: &mut serde_json::Map<String, Value>, orig: Option<&Value>) {
    for key in OWN_COLORS {
        if profile.get(key).is_some_and(Value::is_null) {
            profile.shift_remove(key);
        }
    }
    if !profile.get("colorScheme").is_some_and(our_scheme) {
        return;
    }
    profile.shift_remove("colorScheme");
    for key in OWN_COLORS {
        if let Some(v) = orig.and_then(|o| o.get(key)) {
            profile.entry(key).or_insert_with(|| v.clone());
        }
    }
}

fn theme_terminal(c: &Context, wt: &mut Value, schemes: &mut Vec<Value>) -> Result<()> {
    for theme in crate::palette::themes(&c.root)? {
        let item = scheme(&theme);
        schemes.retain(|s| s["name"] != item["name"]);
        schemes.push(item);
    }
    if !c.preinstall {
        let name = &c.t["windowsTerminal"]["schemeName"];
        ensure!(name.is_string(), "Missing Terminal scheme name");
        if !schemes.iter().any(|s| &s["name"] == name) {
            schemes.push(scheme(&c.t));
        }
        ensure!(
            wt["profiles"].is_null() || wt["profiles"].is_object(),
            "Invalid Terminal profiles"
        );
        let defaults = &mut wt["profiles"]["defaults"];
        if defaults.is_string() || defaults.is_null() {
            *defaults = json!({});
        }
        use_scheme(
            defaults
                .as_object_mut()
                .context("Invalid Terminal defaults")?,
            name,
        );
        // These win over the defaults, and so do colors from the app that added a profile.
        let list = wt
            .pointer_mut("/profiles/list")
            .and_then(Value::as_array_mut);
        for p in list.into_iter().flatten().filter_map(Value::as_object_mut) {
            use_scheme(p, name);
        }
        remove_window_theme(wt);
        if !wt["themes"].is_array() {
            wt["themes"] = json!([]);
        }
        wt["themes"]
            .as_array_mut()
            .unwrap()
            .push(window_theme(&c.t));
        wt["theme"] = json!(WINDOW);
    }
    Ok(())
}

fn restore_terminal(wt: &mut Value, schemes: &mut Vec<Value>, orig: &Value) {
    for (i, s) in orig["schemes"].as_array().into_iter().flatten().enumerate() {
        if our_scheme(&s["name"]) {
            schemes.insert(i.min(schemes.len()), s.clone());
        }
    }
    if let Some(defaults) = wt
        .pointer_mut("/profiles/defaults")
        .and_then(Value::as_object_mut)
    {
        own_colors_back(defaults, orig.pointer("/profiles/defaults"));
    }
    let list = wt
        .pointer_mut("/profiles/list")
        .and_then(Value::as_array_mut);
    for p in list.into_iter().flatten() {
        let old = profile_list(orig).iter().find(|o| same_profile(p, o));
        if let Some(p) = p.as_object_mut() {
            own_colors_back(p, old);
        }
    }
    remove_window_theme(wt);
    if let Some(map) = wt.as_object_mut() {
        if map.get("themes") == Some(&json!([])) && orig.get("themes").is_none() {
            map.shift_remove("themes");
        }
        if map.get("theme") == Some(&json!(WINDOW)) {
            map.shift_remove("theme");
            if let Some(v) = orig.get("theme") {
                map.insert("theme".into(), v.clone());
            }
        }
    }
    for (parent, key) in [("/profiles", "defaults"), ("", "profiles")] {
        if let Some(map) = wt.pointer_mut(parent).and_then(Value::as_object_mut) {
            if map.get(key) == Some(&json!({})) {
                match orig.pointer(parent).and_then(|v| v.get(key)) {
                    None => {
                        map.remove(key);
                    }
                    Some(v) if !v.is_object() => {
                        map.insert(key.into(), v.clone());
                    }
                    _ => (),
                }
            }
        }
    }
}

fn terminal(c: &Context) -> Result<()> {
    for dir in [
        "Packages/Microsoft.WindowsTerminal_8wekyb3d8bbwe/LocalState",
        "Packages/Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe/LocalState",
        "Microsoft/Windows Terminal",
        "Microsoft/Windows Terminal Preview",
    ] {
        let path = c.local.join(dir).join("settings.json");
        if path.is_file() {
            terminal_settings(c, path)?;
        }
    }
    Ok(())
}

fn terminal_settings(c: &Context, path: PathBuf) -> Result<()> {
    let raw = read(&path)?;
    let mut wt: Value = serde_json::from_str(&raw)?;
    ensure!(wt.is_object(), "Invalid Terminal settings");
    if c.preinstall && !c.restore {
        let current = scheme(&c.t);
        if wt["schemes"]
            .as_array()
            .is_some_and(|list| list.contains(&current))
        {
            return Ok(());
        }
    }
    let before = wt.clone();
    let saved = original(&path)?;
    let mut orig: Value = serde_json::from_str(saved.as_deref().unwrap_or(&raw))?;
    let remembered = !c.restore && !c.preinstall && remember_own(&mut orig, &wt);
    let mut schemes = match &wt["schemes"] {
        Value::Null => vec![],
        Value::Array(a) => a.clone(),
        _ => anyhow::bail!("Expected Terminal schemes array"),
    };
    if c.restore && saved.is_none() {
        return Ok(());
    }
    schemes.retain(|s| !our_scheme(&s["name"]));
    if c.restore {
        restore_terminal(&mut wt, &mut schemes, &orig);
    } else {
        theme_terminal(c, &mut wt, &mut schemes)?;
    }
    if schemes.is_empty() && orig.get("schemes").is_none() {
        wt.as_object_mut().unwrap().remove("schemes");
    } else {
        wt["schemes"] = Value::Array(schemes);
    }
    if wt != before {
        if c.restore && wt == orig {
            crate::restore(&path)?;
        } else {
            if !c.restore {
                backup(&path)?;
                if remembered {
                    write(crate::bak(&path), serde_json::to_vec_pretty(&orig)?)?;
                }
            }
            write(path, serde_json::to_vec_pretty(&wt)?)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox(home: &Path) -> Result<Context> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_owned();
        Ok(Context {
            t: crate::palette::load(&root.join("themes/nord"))?,
            root,
            home: home.into(),
            roaming: home.join("roaming"),
            local: home.join("local"),
            test: true,
            restore: false,
            preinstall: false,
            wallpaper: String::new(),
        })
    }

    #[test]
    fn jsonc_only_changes_top_level_theme() -> Result<()> {
        let raw = r#"// { "workbench.colorTheme":"ignored"
{ "nested":{"workbench.colorTheme":"other"}, /* "workbench.colorTheme":"ignored" */
  "workbench.colorTheme": "A\"B", "url":"https://example.org", }"#;
        let (old, out) = edit_setting(raw, THEME, Some(r#""C\"D""#))?;
        assert_eq!(old.as_deref(), Some(r#""A\"B""#));
        assert_eq!(out, raw.replace(r#"A\"B"#, r#"C\"D"#));
        for original in ["{}", "{\r\n // keep\r\n \"test\":1,\r\n}"] {
            let (_, applied) = edit_setting(original, THEME, Some("\"new\""))?;
            assert_eq!(edit_setting(&applied, THEME, None)?.1, original);
        }
        let zed = r#"{ "a": 1, "theme": { "mode": "system", "light": ["x", 2], }, "b": true }"#;
        let (old, out) = edit_setting(zed, "theme", Some("\"S\""))?;
        assert_eq!(out, r#"{ "a": 1, "theme": "S", "b": true }"#);
        assert_eq!(edit_setting(&out, "theme", old.as_deref())?.1, zed);
        Ok(())
    }

    #[test]
    fn restore_preserves_editor_changes() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        for (key, app) in [
            ("cursor", "Cursor"),
            ("vscode", "Code"),
            ("vscodium", "VSCodium"),
            ("insiders", "Code - Insiders"),
            ("windsurf", "Windsurf"),
        ] {
            let path = c.roaming.join(app).join("User/settings.json");
            let raw = "{\n // mine\n \"size\":12\n}";
            write(&path, raw)?;
            c.restore = false;
            run(&c, key)?;
            let first = read(&path)?;
            assert!(first.contains(THEME));
            run(&c, key)?;
            assert_eq!(read(&path)?, first);
            write(&path, first.replace("12", "14"))?;
            c.restore = true;
            run(&c, key)?;
            assert_eq!(read(&path)?, raw.replace("12", "14"));
        }
        Ok(())
    }

    #[test]
    fn sublime_and_zed_leave_nothing_behind() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        for (key, dir, file, theme) in [
            (
                "sublime",
                "Sublime Text",
                "Packages/User/Preferences.sublime-settings",
                "Packages/User/Samarchy.sublime-color-scheme",
            ),
            ("zed", "Zed", "settings.json", "themes/samarchy.json"),
        ] {
            let root = c.roaming.join(dir);
            let (file, theme) = (root.join(file), root.join(theme));
            c.restore = false;
            run(&c, key)?;
            assert!(!root.exists(), "{key} is not installed");
            // Neither app writes its settings file until something is changed.
            fs::create_dir_all(&root)?;
            for _ in 0..2 {
                run(&c, key)?;
            }
            assert!(read(&file)?.contains("Samarchy"));
            serde_json::from_str::<Value>(&read(&theme)?)?;
            c.restore = true;
            run(&c, key)?;
            assert!(!file.exists() && !theme.exists());
            // A theme picked in the app since then is not ours to undo.
            c.restore = false;
            run(&c, key)?;
            let mine = read(&file)?.replace("Samarchy", "Mine");
            write(&file, &mine)?;
            c.restore = true;
            run(&c, key)?;
            assert_eq!(read(&file)?, mine);
        }
        Ok(())
    }

    #[test]
    fn zed_uses_its_own_theme_when_it_has_it() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        let path = c.roaming.join("Zed/settings.json");
        let raw = r#"{"theme": "Mine"}"#;
        write(&path, raw)?;
        run(&c, "zed")?;
        assert!(read(&path)?.contains("\"Samarchy\""), "not installed yet");
        fs::create_dir_all(c.local.join("Zed/extensions/installed/nord"))?;
        run(&c, "zed")?;
        assert!(read(&path)?.contains("\"Nord Dark\""));
        c.t = crate::palette::load(&c.root.join("themes/ayu-dark"))?;
        run(&c, "zed")?;
        assert!(read(&path)?.contains("\"Ayu Dark\""), "built into Zed");
        c.restore = true;
        run(&c, "zed")?;
        assert_eq!(read(&path)?, raw);
        Ok(())
    }

    #[test]
    fn terminal_profiles_with_their_own_colors_follow_the_theme() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        let path = c.local.join("Microsoft/Windows Terminal/settings.json");
        let mut before = json!({"profiles":{"defaults":{"background":"#111111"},"list":[
            {"guid":"{1}","name":"Windows PowerShell","colorScheme":"Campbell Powershell"},
            {"guid":"{2}","name":"Ubuntu","source":"Canonical","foreground":"#ffffff"},
            {"guid":"{3}","name":"Command Prompt"},
        ]},"schemes":[],"theme":"light","themes":[{"name":"Mine"}]});
        write(&path, before.to_string())?;
        run(&c, "terminal")?;
        let name = c.t["windowsTerminal"]["schemeName"].clone();
        let mut now: Value = serde_json::from_str(&read(&path)?)?;
        for p in [
            &now["profiles"]["defaults"],
            &now["profiles"]["list"][0],
            &now["profiles"]["list"][1],
            &now["profiles"]["list"][2],
        ] {
            assert_eq!(p["colorScheme"], name);
            // Set to null, not missing, or the color from Ubuntu's own file comes back.
            assert_eq!(p.get("background"), Some(&Value::Null));
            assert_eq!(p.get("foreground"), Some(&Value::Null));
        }
        assert_eq!(now["theme"], WINDOW);
        assert_eq!(now["themes"].as_array().unwrap().len(), 2);
        assert_eq!(now["themes"][1]["window"]["applicationTheme"], "dark");
        assert_eq!(
            now["themes"][1]["tabRow"]["background"],
            c.t["backgroundDark"]
        );
        // One that was added after the backup.
        let new = json!({"guid":"{4}","name":"New","colorScheme":"Mine"});
        for v in [&mut now, &mut before] {
            v["profiles"]["list"]
                .as_array_mut()
                .unwrap()
                .push(new.clone());
        }
        write(&path, now.to_string())?;
        run(&c, "terminal")?;
        run(&c, "terminal")?;
        let now: Value = serde_json::from_str(&read(&path)?)?;
        assert_eq!(now["profiles"]["list"][3]["colorScheme"], name);
        assert_eq!(now["themes"].as_array().unwrap().len(), 2);
        c.restore = true;
        run(&c, "terminal")?;
        assert_eq!(serde_json::from_str::<Value>(&read(&path)?)?, before);
        Ok(())
    }

    #[test]
    fn every_installed_windows_terminal_is_themed_and_restored() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        let raw = json!({"profiles":{"defaults":{"colorScheme":"Mine"},"list":[]}});
        let paths = ["Windows Terminal", "Windows Terminal Preview"]
            .map(|d| c.local.join("Microsoft").join(d).join("settings.json"));
        for path in &paths {
            write(path, raw.to_string())?;
        }
        run(&c, "terminal")?;
        for path in &paths {
            let now: Value = serde_json::from_str(&read(path)?)?;
            assert_eq!(
                now["profiles"]["defaults"]["colorScheme"],
                c.t["windowsTerminal"]["schemeName"]
            );
        }
        c.restore = true;
        run(&c, "terminal")?;
        for path in &paths {
            assert_eq!(serde_json::from_str::<Value>(&read(path)?)?, raw);
        }
        Ok(())
    }

    #[test]
    fn terminal_preinstall_apply_and_restore() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        let path = c
            .local
            .join("Microsoft/Windows Terminal Preview/settings.json");
        let raw = json!({"profiles":{"defaults":{"colorScheme":{"light":"A","dark":"B"}}},"schemes":[{"name":"mine"}]});
        write(&path, raw.to_string())?;
        c.preinstall = true;
        run(&c, "terminal")?;
        let pre: Value = serde_json::from_str(&read(&path)?)?;
        assert_eq!(pre["profiles"], raw["profiles"]);
        assert!(pre["schemes"].as_array().unwrap().len() > 1);
        c.preinstall = false;
        run(&c, "terminal")?;
        let mut applied: Value = serde_json::from_str(&read(&path)?)?;
        assert_eq!(
            applied["profiles"]["defaults"]["colorScheme"],
            c.t["windowsTerminal"]["schemeName"]
        );
        assert_eq!(pre["schemes"], applied["schemes"]);
        applied["fontSize"] = json!(15);
        write(&path, applied.to_string())?;
        c.restore = true;
        run(&c, "terminal")?;
        let restored: Value = serde_json::from_str(&read(path)?)?;
        assert_eq!(restored["profiles"], raw["profiles"]);
        assert_eq!(restored["schemes"], raw["schemes"]);
        assert_eq!(restored["fontSize"], 15);
        Ok(())
    }

    #[test]
    fn generated_package_and_registration() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let c = sandbox(tmp.path())?;
        let dir = tmp.path();
        let dest = dir.join("samarchy-local.palette-themes-1.0.0");
        let themes = crate::palette::themes(&c.root)?;
        generate(&dest, "1.0.0", &themes)?;
        let pkg: Value = serde_json::from_str(&read(dest.join("package.json"))?)?;
        // Every theme, so there is something to use when an extension can't be installed.
        assert_eq!(
            pkg["contributes"]["themes"].as_array().unwrap().len(),
            themes.len()
        );
        for item in pkg["contributes"]["themes"].as_array().unwrap() {
            let file = dest.join(item["path"].as_str().unwrap());
            let palette: Value = serde_json::from_str(&read(file)?)?;
            assert_eq!(palette["tokenColors"].as_array().unwrap().len(), 10);
            let colors = palette["colors"].as_object().unwrap();
            assert_eq!(colors.keys().filter(|k| k.contains(".ansi")).count(), 16);
            let good = |v: &Value| crate::palette::is_color(v.as_str().unwrap_or_default());
            assert!(colors.values().all(good), "{item}");
        }
        for _ in 0..2 {
            register(dir, &dest, LOCAL, "1.0.0")?;
        }
        let registry: Vec<Value> = serde_json::from_str(&read(dir.join("extensions.json"))?)?;
        assert_eq!(registry.len(), 1);
        assert_eq!(registry[0]["identifier"]["id"], LOCAL);
        Ok(())
    }

    #[test]
    fn lazyvim_gets_our_colors_when_the_theme_names_no_plugin() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        let home = c.local.join("nvim");
        let spec = home.join("lua/plugins/samarchy-theme.lua");
        let load = home.join("plugin/samarchy.vim");
        fs::create_dir_all(home.join("lua/plugins"))?;
        for name in ["nord", "akane", "nord"] {
            c.t = crate::palette::load(&c.root.join("themes").join(name))?;
            run(&c, "nvim")?;
            assert_eq!(
                (spec.is_file(), load.is_file()),
                (name == "nord", name != "nord")
            );
        }
        assert!(!home.join("colors/samarchy.vim").exists());
        c.t["linked"] = json!(true);
        run(&c, "nvim")?;
        assert!(!spec.exists(), "a theme from a link ran its plugin");
        Ok(())
    }

    #[test]
    fn generated_files_respect_ownership() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = sandbox(tmp.path())?;
        let ide = c.roaming.join("JetBrains/IDE");
        let xml = ide.join("options/colors.scheme.xml");
        let scheme = ide.join("colors/Samarchy.icls");
        let vim = c.local.join("nvim/colors/samarchy.vim");
        let load = c.local.join("nvim/plugin/samarchy.vim");
        let raw = r#"<application><global_color_scheme name="Mine" /></application>"#;
        write(&xml, raw)?;
        fs::create_dir_all(c.local.join("nvim"))?;
        for user_owned in [false, true] {
            if user_owned {
                write(&scheme, "mine")?;
                write(&vim, "mine")?;
            }
            c.restore = false;
            run(&c, "jetbrains")?;
            run(&c, "nvim")?;
            assert_eq!(load.is_file(), !user_owned);
            assert_eq!(read(&xml)?.contains("Samarchy"), !user_owned);
            assert!(vim.is_file() && scheme.is_file());
            c.restore = true;
            run(&c, "jetbrains")?;
            run(&c, "nvim")?;
            assert_eq!(read(&xml)?, raw);
            assert!(!load.exists());
            for path in [&scheme, &vim] {
                if user_owned {
                    assert_eq!(read(path)?, "mine");
                } else {
                    assert!(!path.exists());
                }
            }
        }
        Ok(())
    }
}
