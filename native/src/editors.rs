use crate::{Context, backup, original, read, render, write};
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
    setting(c, &root.join("settings.json"), "theme", "\"Samarchy\"")?;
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
        if let Some(id) = vs["extension"]
            .as_str()
            .filter(|s| !s.is_empty() && !c.test)
        {
            ensure!(
                install(c, cli, &dir, id)?,
                "{cli}: install {id} to use {label}"
            );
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
    Ok(cmd.is_none() && !c.preinstall)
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
    for t in themes.iter().filter(|t| t["vscode"]["extension"] == LOCAL) {
        let name = t["name"].as_str().context("Missing theme name")?;
        let file = format!("themes/{name}.json");
        let muted = &t["muted"];
        let colors = json!({
            "editor.background":t["background"],"editor.foreground":t["foreground"],
            "editorCursor.foreground":t["cursor"],"editor.selectionBackground":t["selectionBackground"],
            "editorLineNumber.foreground":muted,"sideBar.background":t["backgroundDark"],
            "activityBar.background":t["backgroundDark"],"focusBorder":t["accent"],
            "tab.activeBorderTop":t["accent"],"statusBar.background":t["background"],
            "statusBar.foreground":t["foreground"],"terminal.background":t["background"],"terminal.foreground":t["foreground"]
        });
        let tokens = [
            ("comment", muted),
            ("keyword", &t["magenta"]),
            ("string", &t["green"]),
            ("constant.numeric", &t["yellow"]),
            ("entity.name.function", &t["blue"]),
            ("entity.name.type", &t["cyan"]),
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
        entries.push(
            json!({"label":t["vscode"]["colorTheme"],"uiTheme":mode,"path":format!("./{file}")}),
        );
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
        if plugins.is_dir() && spec.is_file() {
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
        ensure!(defaults.is_object(), "Invalid Terminal defaults");
        defaults["colorScheme"] = name.clone();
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
        if defaults.get("colorScheme").is_some_and(our_scheme) {
            if let Some(v) = orig.pointer("/profiles/defaults/colorScheme") {
                defaults.insert("colorScheme".into(), v.clone());
            } else {
                defaults.remove("colorScheme");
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
    let Some(path) = [
        "Packages/Microsoft.WindowsTerminal_8wekyb3d8bbwe/LocalState",
        "Packages/Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe/LocalState",
        "Microsoft/Windows Terminal",
        "Microsoft/Windows Terminal Preview",
    ]
    .iter()
    .map(|d| c.local.join(d).join("settings.json"))
    .find(|p| p.is_file()) else {
        return Ok(());
    };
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
    let orig: Value = serde_json::from_str(saved.as_deref().unwrap_or(&raw))?;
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
        for item in pkg["contributes"]["themes"].as_array().unwrap() {
            let file = dest.join(item["path"].as_str().unwrap());
            let palette: Value = serde_json::from_str(&read(file)?)?;
            assert_eq!(palette["tokenColors"].as_array().unwrap().len(), 6);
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
        for name in ["nord", "dracula", "nord"] {
            c.t = crate::palette::load(&c.root.join("themes").join(name))?;
            run(&c, "nvim")?;
            assert_eq!(
                (spec.is_file(), load.is_file()),
                (name == "nord", name != "nord")
            );
        }
        assert!(!home.join("colors/samarchy.vim").exists());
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
