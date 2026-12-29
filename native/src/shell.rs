use crate::{Context, backup, bak, original, prefs, read, render, restore, write};
use anyhow::{Context as _, Result, ensure};
use regex::{NoExpand, Regex};
use serde_json::{Value, json};
use std::{
    env, fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
};

const MARK: &str = "# created by Samarchy for Windows";
const OLD_MARK: &str = "# created by Omarchy for Windows";
fn marked(text: &str) -> bool {
    // Files written before the rebrand carry the old header.
    text.lines()
        .next()
        .is_some_and(|l| l == MARK || l == OLD_MARK)
}
const ANSI: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];
const BRIGHT: [&str; 8] = [
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightMagenta",
    "brightCyan",
    "brightWhite",
];

pub(crate) fn executable(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(name))
        .find(|p| p.is_file())
}

pub(crate) fn optional(path: &Path) -> Result<String> {
    if path.try_exists()? {
        read(path)
    } else {
        Ok(String::new())
    }
}

pub(crate) fn generated(path: &Path, text: &str) -> Result<()> {
    if optional(path)? != text {
        write(path, text)?;
    }
    Ok(())
}

fn rgb(hex: &str) -> Result<[u8; 3]> {
    ensure!(
        hex.len() == 7 && hex.starts_with('#') && hex[1..].bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid color {hex:?}"
    );
    let [_, r, g, b] = u32::from_str_radix(&hex[1..], 16)?.to_be_bytes();
    Ok([r, g, b])
}

fn channels(hex: &str) -> Result<String> {
    let [r, g, b] = rgb(hex)?;
    Ok(format!("{r};{g};{b}"))
}

pub fn run(c: &Context, key: &str) -> Result<()> {
    if c.preinstall && !matches!(key, "opencode" | "btop") {
        return Ok(());
    }
    if !c.restore {
        let name = c.t["name"].as_str().context("Missing theme name")?;
        ensure!(
            !name.is_empty()
                && !name.starts_with('.')
                && !name.contains(['/', '\\', ':', '\r', '\n', '"']),
            "Invalid theme name"
        );
        ensure!(
            !c.t["displayName"]
                .as_str()
                .unwrap_or_default()
                .contains(['\r', '\n']),
            "Invalid display name"
        );
    }
    match key {
        "shell" => shell(c),
        "cli" => cli(c),
        "extras" => extras(c),
        "starship" => starship(c),
        "alacritty" | "wezterm" => terminal(c, key),
        "noctty" => noctty(c),
        "btop" => {
            if c.test {
                return Ok(());
            }
            if let Some(exe) = executable("btop.exe") {
                for dir in btop_dirs(&exe)? {
                    btop(c, &dir)?;
                }
            }
            Ok(())
        }
        "opencode" | "claude" => assistant(c, key),
        _ => anyhow::bail!("Unknown shell integration {key}"),
    }
}

fn allows_scripts(policy: Option<&str>) -> bool {
    policy.is_some_and(|p| {
        ["RemoteSigned", "Unrestricted", "Bypass"]
            .iter()
            .any(|v| p.eq_ignore_ascii_case(v))
    })
}

// Windows PowerShell 5.1 blocks scripts by default. A profile would then show an error in every window.
fn powershell_5_runs_profiles() -> bool {
    const POLICY: &str = r"SOFTWARE\Policies\Microsoft\Windows\PowerShell";
    const LOCAL: &str = r"SOFTWARE\Microsoft\PowerShell\1\ShellIds\Microsoft.PowerShell";
    let policy = [
        (HKEY_LOCAL_MACHINE, POLICY),
        (HKEY_CURRENT_USER, POLICY),
        (HKEY_CURRENT_USER, LOCAL),
        (HKEY_LOCAL_MACHINE, LOCAL),
    ]
    .into_iter()
    .find_map(|(hive, path)| {
        let key = RegKey::predef(hive).open_subkey(path).ok()?;
        if key.get_value::<u32, _>("EnableScripts").ok() == Some(0) {
            return Some("Restricted".to_owned());
        }
        key.get_value::<String, _>("ExecutionPolicy").ok()
    });
    allows_scripts(policy.as_deref())
}

fn shell(c: &Context) -> Result<()> {
    let docs = crate::documents(c)?;
    let mut block = String::new();
    if !c.restore {
        let t = &c.t;
        let title = t["displayName"].as_str().context("Missing display name")?;
        let mut options = Vec::new();
        for (option, key) in [
            ("Command", "blue"),
            ("Parameter", "cyan"),
            ("String", "green"),
            ("Operator", "magenta"),
            ("Variable", "brightCyan"),
            ("Member", "foregroundBright"),
            ("Type", "yellow"),
            ("Number", "brightYellow"),
            ("Comment", "muted"),
            ("ContinuationPrompt", "muted"),
            ("Emphasis", "accent"),
            ("Error", "red"),
            ("Selection", "selectionBackground"),
        ] {
            let color = t[key].as_str().context("Missing profile color")?;
            rgb(color)?;
            options.push(format!("{option} = '{color}'"));
        }
        block = format!(
            r#"# >>> Samarchy {title} >>>
try {{
  Set-PSReadLineOption -Colors @{{ {} }} -ErrorAction SilentlyContinue
  if ($PSStyle) {{ $PSStyle.FileInfo.Directory = $PSStyle.Foreground.Blue + $PSStyle.Bold }}
  if (-not $env:STARSHIP_SHELL) {{
    function global:prompt {{
      $e = [char]27
      "$e[38;2;{}m$([char]0x276F)$e[38;2;{}m$(Split-Path -Leaf (Get-Location))$e[0m "
    }}
  }}
}} catch {{}}
# <<< Samarchy {title} <<<
"#,
            options.join("; "),
            channels(t["green"].as_str().unwrap())?,
            channels(t["accent"].as_str().unwrap())?
        )
        .replace('\n', "\r\n");
    }
    let managed = Regex::new(
        r"(?ms)^# >>> (?:Samarchy|Omarchy) [^\r\n]* >>>\r?\n.*?^# <<< (?:Samarchy|Omarchy) [^\r\n]* <<<\r?\n?",
    )?;
    for name in [
        "PowerShell/Microsoft.PowerShell_profile.ps1",
        "PowerShell/Microsoft.VSCode_profile.ps1",
        "WindowsPowerShell/Microsoft.PowerShell_profile.ps1",
    ] {
        let path = docs.join(name);
        let old = optional(&path)?;
        let block = if c.test || !name.starts_with("Windows") || powershell_5_runs_profiles() {
            block.as_str()
        } else {
            ""
        };
        let mut next = managed.replace_all(&old, "").into_owned();
        if !block.is_empty() {
            if !next.is_empty() && !next.ends_with('\n') {
                next.push_str("\r\n")
            }
            next.push_str(block);
        }
        if old != next {
            if next.is_empty() && !bak(&path).try_exists()? {
                fs::remove_file(path)?;
                continue;
            }
            if !c.restore {
                backup(&path)?;
            }
            // Windows PowerShell 5.1 needs the BOM for UTF-8 profile content.
            let bom = path.is_file() && fs::read(&path)?.starts_with(&[0xef, 0xbb, 0xbf]);
            if bom || (name.starts_with("Windows") && !next.is_ascii()) {
                next.insert(0, '\u{feff}');
            }
            write(path, next)?;
        }
    }
    Ok(())
}

fn owned(path: &Path, restore: bool) -> Result<bool> {
    if path.try_exists()? {
        if !marked(&read(path)?) {
            return Ok(false);
        }
        if restore {
            fs::remove_file(path)?;
        }
    }
    Ok(!restore)
}

fn extras(c: &Context) -> Result<()> {
    let path = c.roaming.join("lazygit/config.yml");
    if !c.restore && !c.test && executable("lazygit.exe").is_none() {
        return Ok(());
    }
    if owned(&path, c.restore)? {
        let t = &c.t;
        generated(
            &path,
            &format!(
                "{MARK}\ngui:\n  theme:\n    activeBorderColor: [{0}, bold]\n    inactiveBorderColor: [{1}]\n    searchingActiveBorderColor: [{0}, bold]\n    optionsTextColor: [{0}]\n    selectedLineBgColor: [{2}]\n    defaultFgColor: [{3}]\n    unstagedChangesColor: [{4}]\n",
                t["accent"],
                t["brightBlack"],
                t["selectionBackground"],
                t["foregroundBright"],
                t["red"]
            ),
        )?;
    }
    Ok(())
}

// "ansi" uses the terminal's own colors, so it fits every theme, light or dark.
const SYNTAX: &str = "--theme=\"ansi\"";

fn cli(c: &Context) -> Result<()> {
    let t = &c.t;
    let bat = c.roaming.join("bat/config");
    let old = optional(&bat)?;
    let ours = marked(&old);
    let mut lines: Vec<_> = old.lines().filter(|s| !s.starts_with("--theme=")).collect();
    if c.restore {
        if ours {
            lines.remove(0);
        }
        let saved = bak(&bat);
        if ours && lines.is_empty() {
            fs::remove_file(&bat)?;
        } else if bat.is_file() && (ours || saved.is_file()) {
            let prev = if ours { String::new() } else { read(saved)? };
            lines.extend(prev.lines().filter(|s| s.starts_with("--theme=")));
            write(&bat, lines.join("\r\n") + "\r\n")?;
        }
    } else {
        if !bat.try_exists()? {
            lines.push(MARK)
        } else if !ours {
            backup(&bat)?;
        }
        lines.push(SYNTAX);
        generated(&bat, &(lines.join("\r\n") + "\r\n"))?;
    }
    let mintty = c.home.join(".minttyrc");
    if owned(&mintty, c.restore)? {
        let mut text = format!("{MARK}\r\n");
        for (label, k) in [
            ("ForegroundColour", "foreground"),
            ("BackgroundColour", "background"),
            ("CursorColour", "cursor"),
        ] {
            text += &format!(
                "{label}={}\r\n",
                channels(t[k].as_str().unwrap_or_default())?.replace(';', ",")
            );
        }
        for (normal, bright) in ANSI.into_iter().zip(BRIGHT) {
            let label = &bright["bright".len()..];
            for (prefix, k) in [("", normal), ("Bold", bright)] {
                text += &format!(
                    "{prefix}{label}={}\r\n",
                    channels(t[k].as_str().unwrap_or_default())?.replace(';', ",")
                );
            }
        }
        generated(&mintty, &text)?;
    }
    if !c.test {
        environment(c)?;
        delta(c)?;
    }
    Ok(())
}

fn delta(c: &Context) -> Result<()> {
    let path = c.home.join(".gitconfig");
    let saved = bak(&path);
    if !path.is_file() || (c.restore && !saved.is_file()) {
        return Ok(());
    }
    let Some(exe) = executable("git.exe") else {
        return Ok(());
    };
    let git = |file: &Path| {
        let mut cmd = Command::new(&exe);
        cmd.creation_flags(0x08000000)
            .args(["config", "--file"])
            .arg(file);
        cmd
    };
    let key = "delta.syntax-theme";
    let get = |file: &Path| -> Result<Option<String>> {
        let out = git(file).args(["--get", key]).output()?;
        if out.status.code() == Some(1) {
            return Ok(None);
        }
        ensure!(
            out.status.success(),
            "git config read failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(Some(
            String::from_utf8(out.stdout)?
                .trim_end_matches(['\r', '\n'])
                .to_owned(),
        ))
    };
    let next = if c.restore {
        get(&saved)?
    } else {
        backup(&path)?;
        Some("ansi".into())
    };
    if get(&path)? != next {
        let mut cmd = git(&path);
        if let Some(value) = next {
            cmd.arg(key).arg(value);
        } else {
            cmd.args(["--unset", key]);
        }
        let out = cmd.output()?;
        ensure!(
            out.status.success(),
            "git config failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(())
}

fn legacy(value: &str) -> bool {
    Regex::new(r"^(--color=fg:#\w{6},bg:#\w{6},hl:#\w{6},.*,header:#\w{6}|di=1;38;2;[\d;]+:fi=38;2;.*:\*\.jpg=38;2;[\d;]+)$")
        .unwrap()
        .is_match(value)
}

fn environment(c: &Context) -> Result<()> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let (vars, _) = user.create_subkey("Environment")?;
    let (saved, _) = user.create_subkey(r"Software\Samarchy\ShellEnvironment")?;
    // Move saved originals from the pre-rebrand key, once.
    if let Ok(old_saved) = user.open_subkey(r"Software\Omarchy\ShellEnvironment") {
        for name in [
            "FZF_DEFAULT_OPTS",
            "FZF_DEFAULT_OPTS.absent",
            "EZA_COLORS",
            "EZA_COLORS.absent",
        ] {
            if saved.get_raw_value(name).is_err() {
                if let Ok(v) = old_saved.get_raw_value(name) {
                    saved.set_raw_value(name, &v)?;
                    old_saved.delete_value(name)?;
                }
            }
        }
    }
    let mut fzf = String::new();
    let mut eza = Vec::new();
    if !c.restore {
        let t = &c.t;
        fzf = format!(
            "--color=fg:{0},bg:{1},hl:{2},fg+:{3},bg+:{4},hl+:{2},info:{5},prompt:{6},pointer:{7},marker:{8},spinner:{7},header:{9}",
            t["foreground"].as_str().unwrap(),
            t["background"].as_str().unwrap(),
            t["accent"].as_str().unwrap(),
            t["foregroundBright"].as_str().unwrap(),
            t["selectionBackground"].as_str().unwrap(),
            t["yellow"].as_str().unwrap(),
            t["green"].as_str().unwrap(),
            t["cyan"].as_str().unwrap(),
            t["magenta"].as_str().unwrap(),
            t["muted"].as_str().unwrap()
        );
        for (label, k) in [
            ("di", "accent"),
            ("fi", "foreground"),
            ("ex", "green"),
            ("ln", "cyan"),
            ("or", "red"),
            ("pi", "yellow"),
            ("so", "magenta"),
            ("*.zip", "yellow"),
            ("*.7z", "yellow"),
            ("*.png", "magenta"),
            ("*.jpg", "magenta"),
        ] {
            let bold = if label == "di" { "1;" } else { "" };
            eza.push(format!(
                "{label}={bold}38;2;{}",
                channels(t[k].as_str().unwrap())?
            ));
        }
    }
    for (name, value) in [("FZF_DEFAULT_OPTS", fzf), ("EZA_COLORS", eza.join(":"))] {
        let flag = format!("{name}.absent");
        let get = |key: &RegKey, name: &str| match key.get_raw_value(name) {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        };
        let prev = get(&saved, name)?;
        let absent = get(&saved, &flag)?.is_some();
        let current = get(&vars, name)?;
        if c.restore {
            if let Some(v) = prev {
                vars.set_raw_value(name, &v)?;
                saved.delete_value(name)?;
            } else if absent {
                if current.is_some() {
                    vars.delete_value(name)?;
                }
                saved.delete_value(&flag)?;
            }
        } else {
            if prev.is_none() && !absent {
                // Versions before 2.0 set these without saving an original, so our own value isn't one.
                if let Some(v) = current.filter(|v| !legacy(&v.to_string())) {
                    saved.set_raw_value(name, &v)?;
                } else {
                    saved.set_value(&flag, &1u32)?;
                }
            }
            vars.set_value(name, &value)?;
        }
    }
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            windows_sys::core::w!("Environment") as isize,
            SMTO_ABORTIFHUNG,
            2000,
            std::ptr::null_mut(),
        );
    }
    Ok(())
}

fn starship(c: &Context) -> Result<()> {
    let path = c.home.join(".config/starship.toml");
    if !path.is_file() {
        return Ok(());
    }
    let old = read(&path)?;
    let select =
        Regex::new(r#"(?m)^[ \t]*palette[ \t]*=[ \t]*["'](?:samarchy|omarchy)["'][ \t]*\r?\n?"#)?;
    let block = Regex::new(
        r##"(?m)^# >>> (?:Samarchy|Omarchy) [^\r\n]*palette <<<\r?\n(?:\[palettes\.(?:samarchy|omarchy)\]\r?\n|[a-zA-Z_]+ = "#[0-9a-fA-F]{6}"\r?\n?)*"##,
    )?;
    let clean = select.replace_all(&old, "");
    let clean = block.replace_all(&clean, "");
    if Regex::new(r"(?m)^[ \t]*(?:\[palettes[.\]]|palette[ \t]*=)")?.is_match(&clean) {
        return Ok(());
    }
    if c.restore {
        if clean != old {
            let saved = bak(&path);
            if saved.is_file() && read(saved)?.trim_end() == clean.trim_end() {
                restore(&path)?;
            } else {
                write(path, clean.as_bytes())?;
            }
        }
        return Ok(());
    }
    backup(&path)?;
    let t = &c.t;
    let mut next = format!(
        "palette = \"samarchy\"\r\n{}\r\n# >>> Samarchy {} palette <<<\r\n[palettes.samarchy]\r\n",
        clean.trim_end(),
        t["displayName"].as_str().unwrap_or_default()
    );
    for (label, k) in [
        ("cyan", "brightCyan"),
        ("blue", "accent"),
        ("magenta", "brightMagenta"),
        ("green", "green"),
        ("yellow", "yellow"),
        ("red", "red"),
    ] {
        next += &format!("{label} = {}\r\n", t[k]);
    }
    generated(&path, &next)
}

fn terminal(c: &Context, key: &str) -> Result<()> {
    let t = &c.t;
    let mut scheme = format!(
        "{MARK}: {}\n",
        t["displayName"].as_str().unwrap_or_default()
    );
    if key == "wezterm" {
        let dir = c.home.join(".config/wezterm");
        if c.restore || !(dir.is_dir() || c.home.join(".wezterm.lua").is_file()) {
            return Ok(());
        }
        scheme += &format!(
            "[colors]\nforeground = {0}\nbackground = {1}\ncursor_bg = {2}\ncursor_border = {2}\ncursor_fg = {1}\nselection_bg = {3}\nselection_fg = {4}\nansi = {5}\nbrights = {6}\n[metadata]\nname = \"Samarchy\"\n",
            t["foreground"],
            t["background"],
            t["cursor"],
            t["selectionBackground"],
            t["selectionForeground"],
            json!(ANSI.map(|k| &t[k])),
            json!(BRIGHT.map(|k| &t[k]))
        );
        // Drop the pre-rebrand generated scheme, if it is ours.
        let legacy = dir.join("colors/Omarchy.toml");
        if legacy.is_file() && marked(&read(&legacy)?) {
            fs::remove_file(legacy)?;
        }
        return generated(&dir.join("colors/Samarchy.toml"), &scheme);
    }
    let dir = c.roaming.join("alacritty");
    // Alacritty doesn't make its settings folder itself.
    let installed = env::var_os("ProgramFiles")
        .is_some_and(|p| Path::new(&p).join("Alacritty/alacritty.exe").is_file());
    if !dir.is_dir() && (c.restore || !installed) {
        return Ok(());
    }
    let path = dir.join("alacritty.toml");
    let theme = dir.join("samarchy.toml");
    let old = optional(&path)?;
    const IMPORT: &str = "import = [\"samarchy.toml\"] # Samarchy";
    let strip_imports = Regex::new(
        r#"(?m)^(?:general\.)?import = \["(?:samarchy.toml"\] # Samarchy|omarchy.toml"\] # Omarchy)\r?\n?"#,
    )?;
    // The pre-rebrand import line and theme file are ours to remove.
    let legacy_theme = dir.join("omarchy.toml");
    if legacy_theme.is_file() && marked(&read(&legacy_theme)?) {
        fs::remove_file(&legacy_theme)?;
    }
    if c.restore {
        let clean = strip_imports.replace_all(&old, "");
        if clean != old {
            write(&path, clean.as_bytes())?;
        }
        if theme.is_file() && marked(&read(&theme)?) {
            fs::remove_file(theme)?;
        }
        return Ok(());
    }
    scheme += &format!(
        "[colors.primary]\nbackground = {0}\nforeground = {1}\n[colors.cursor]\ntext = {0}\ncursor = {2}\n[colors.selection]\ntext = {3}\nbackground = {4}\n",
        t["background"],
        t["foreground"],
        t["cursor"],
        t["selectionForeground"],
        t["selectionBackground"]
    );
    for (section, keys) in [("normal", ANSI), ("bright", BRIGHT)] {
        scheme += &format!("[colors.{section}]\n");
        for (label, k) in ANSI.into_iter().zip(keys) {
            scheme += &format!("{label} = {}\n", t[k]);
        }
    }
    generated(&theme, &scheme)?;
    let old = strip_imports.replace_all(&old, "").into_owned();
    if !old.contains("samarchy.toml") {
        if Regex::new(r"(?m)^\s*(?:general\.)?import\s*=")?.is_match(&old) {
            eprintln!("Alacritty: add \"samarchy.toml\" to your existing imports");
        } else {
            backup(&path)?;
            // Alacritty wants it under general, and TOML allows only one [general].
            let table = Regex::new(r"(?m)^\s*\[general\][^\r\n]*\r?\n?")?;
            let next = if let Some(found) = table.find(&old) {
                let (top, rest) = old.split_at(found.end());
                format!("{}\r\n{IMPORT}\r\n{rest}", top.trim_end())
            } else {
                format!("general.{IMPORT}\r\n{old}")
            };
            write(path, next)?;
        }
    }
    Ok(())
}

/// Noctty uses Ghostty's config. A file it includes is read last, so it wins over `theme`.
fn noctty(c: &Context) -> Result<()> {
    const INCLUDE: &str = "# Samarchy\nconfig-file = ?samarchy.ghostty\n";
    let path = c.local.join("noctty/config.ghostty");
    let colors = path.with_file_name("samarchy.ghostty");
    if !path.is_file() || !owned(&colors, c.restore)? && !c.restore {
        return Ok(());
    }
    let ours = Regex::new(r"(?m)^# Samarchy\r?\nconfig-file = \?samarchy\.ghostty\r?\n?")?;
    let old = read(&path)?;
    if c.restore {
        let clean = ours.replace(&old, "");
        if clean == old {
            return Ok(());
        }
        // The backup also has the exact start and end of the file.
        if original(&path)?.is_some_and(|saved| saved.trim_end() == clean.trim_end()) {
            return restore(&path).map(drop);
        }
        return write(&path, clean.as_bytes());
    }
    let t = &c.t;
    let mut text = format!("{MARK}\n");
    for (name, key) in [
        ("background", "background"),
        ("foreground", "foreground"),
        ("cursor-color", "cursor"),
        ("selection-background", "selectionBackground"),
        ("selection-foreground", "selectionForeground"),
    ] {
        text += &format!("{name} = {}\n", t[key].as_str().context("Missing color")?);
    }
    for (i, key) in ANSI.into_iter().chain(BRIGHT).enumerate() {
        text += &format!(
            "palette = {i}={}\n",
            t[key].as_str().context("Missing color")?
        );
    }
    generated(&colors, &text)?;
    if !ours.is_match(&old) {
        backup(&path)?;
        let gap = if old.is_empty() || old.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        write(&path, format!("{old}{gap}{INCLUDE}"))?;
    }
    Ok(())
}

/// btop reads the folder it was started from. With winget that is the folder of a link,
/// not the one btop is in, so theme both.
fn btop_dirs(exe: &Path) -> Result<Vec<PathBuf>> {
    let folder = |p: &Path| {
        p.parent()
            .context("Missing btop directory")?
            .canonicalize()
            .map_err(anyhow::Error::from)
    };
    let mut dirs = vec![folder(exe)?, folder(&exe.canonicalize()?)?];
    dirs.dedup();
    Ok(dirs)
}

fn btop(c: &Context, dir: &Path) -> Result<()> {
    let path = dir.join("btop.conf");
    // btop writes this when it's first closed, and fills in whatever is missing.
    if c.restore && !path.is_file() {
        return Ok(());
    }
    let themes = dir.join("themes");
    let line = Regex::new(r"(?m)^color_theme[ \t]*=[^\r\n]*")?;
    let old = optional(&path)?;
    let next = if c.restore {
        let saved = optional(&bak(&path))?;
        line.find(&saved)
            .map_or("color_theme = \"Default\"", |m| m.as_str())
            .to_owned()
    } else {
        let name = c.t["name"].as_str().context("Missing btop theme")?;
        let staged = c.root.join("themes").join(name).join("btop.theme");
        let text = if staged.try_exists()? {
            read(staged)?
        } else {
            render(c, "btop.theme.tpl")?
        };
        generated(&themes.join(format!("samarchy-{name}.theme")), &text)?;
        if c.preinstall {
            return Ok(());
        }
        // One we already changed isn't the user's original.
        if !old.contains("\"samarchy-") {
            backup(&path)?;
        }
        format!("color_theme = \"samarchy-{name}\"")
    };
    if line.is_match(&old) {
        let text = line.replace_all(&old, NoExpand(&next));
        if text != old {
            write(&path, text.as_bytes())?;
        }
    } else if !c.restore {
        write(&path, format!("{next}\r\n{old}"))?;
    }
    if c.restore && themes.is_dir() {
        for item in fs::read_dir(themes)? {
            let item = item?;
            let name = item.file_name();
            let name = name.to_string_lossy();
            if (name.starts_with("samarchy-") || name.starts_with("omarchy-"))
                && name.ends_with(".theme")
                && item.file_type()?.is_file()
            {
                fs::remove_file(item.path())?;
            }
        }
    }
    Ok(())
}

fn opencode(c: &Context) -> Result<String> {
    let mut doc: Value =
        serde_json::from_str(&read(c.root.join("templates/opencode.theme.json"))?)?;
    let t = &c.t;
    let fg = t["foregroundBright"]
        .as_str()
        .context("Missing foregroundBright")?;
    let bg = t["background"].as_str().context("Missing background")?;
    let mut hue = json!({});
    for key in [
        "neutral", "red", "orange", "yellow", "green", "cyan", "blue", "purple", "accent",
    ] {
        let color = match key {
            "neutral" => fg,
            "orange" => t["extra"]["orange"].as_str().context("Missing orange")?,
            "purple" => t["magenta"].as_str().context("Missing magenta")?,
            _ => t[key].as_str().with_context(|| format!("Missing {key}"))?,
        };
        let steps = if key == "neutral" {
            [0, 25, 45, 58, 70, 80, 88, 94, 100]
        } else {
            [-55, -35, -15, 0, 35, 55, 70, 82, 90]
        };
        for (i, pct) in steps.into_iter().enumerate() {
            let target = if pct < 0 { fg } else { bg };
            let p = (pct as f64).abs() / 100.;
            let mut mixed = String::from("#");
            for (a, b) in rgb(color)?.into_iter().zip(rgb(target)?) {
                let v = (a as f64 * (1. - p) + b as f64 * p).round_ties_even() as u8;
                mixed += &format!("{v:02x}");
            }
            hue[key][format!("{}00", i + 1)] = json!(mixed);
        }
    }
    hue["interactive"] = hue["accent"].clone();
    hue["gray"] = hue["neutral"].clone();
    doc["dark"]["hue"] = hue.clone();
    doc["light"]["hue"] = hue;
    Ok(serde_json::to_string_pretty(&doc)?)
}

/// Puts our theme in a JSON settings file, or on restore the one that was there before.
/// `field` is a path like /ui/theme.
pub(crate) fn pick(c: &Context, path: &Path, field: &str, ours: Value) -> Result<()> {
    let existing = path.try_exists()?;
    let saved = bak(path);
    let mut doc: Value = prefs(path)?;
    let next = if !c.restore {
        if existing {
            backup(path)?;
        } else if !saved.try_exists()? {
            // Record an absent theme before a second apply can back up our own selection.
            write(&saved, "{}")?;
        }
        Some(ours)
    } else if saved.try_exists()? {
        prefs(saved)?.pointer(field).cloned()
    } else {
        let name = |v: &Value| {
            let name = v["name"].as_str().or(v.as_str()).unwrap_or_default();
            name.rsplit([':', '/', '\\'])
                .next()
                .unwrap_or_default()
                .to_owned()
        };
        doc.pointer(field)
            .filter(|v| {
                let name = name(v);
                !name.starts_with("samarchy") && !name.starts_with("omarchy")
            })
            .cloned()
    };
    if (c.restore && !existing) || doc.pointer(field) == next.as_ref() {
        return Ok(());
    }
    let keys: Vec<_> = field.split('/').skip(1).collect();
    put(&mut doc, &keys, next)?;
    write(path, serde_json::to_vec_pretty(&doc)?)
}

/// Sets a nested value, or removes it along with the objects that leaves empty.
fn put(doc: &mut Value, keys: &[&str], value: Option<Value>) -> Result<()> {
    let obj = doc
        .as_object_mut()
        .context("Settings must be a JSON object")?;
    let key = keys[0];
    match (value, &keys[1..]) {
        (Some(value), []) => {
            obj.insert(key.into(), value);
        }
        (None, []) => {
            obj.remove(key);
        }
        (value, rest) => {
            let clear = value.is_none();
            let child = obj.entry(key).or_insert_with(|| json!({}));
            put(child, rest, value)?;
            if clear && *child == json!({}) {
                obj.remove(key);
            }
        }
    }
    Ok(())
}

fn assistant(c: &Context, key: &str) -> Result<()> {
    let claude = key == "claude";
    let dir = c.home.join(if claude {
        ".claude"
    } else {
        ".config/opencode"
    });
    if claude && !dir.is_dir() {
        return Ok(());
    }
    if c.preinstall
        && !c.test
        && executable("opencode.exe").is_none()
        && executable("opencode.cmd").is_none()
        && !dir.is_dir()
    {
        return Ok(());
    }
    let name = format!("samarchy-{}", c.t["name"].as_str().unwrap_or_default());
    let file = dir.join("themes").join(if claude {
        "samarchy.json".into()
    } else {
        format!("{name}.json")
    });
    let path = dir.join(if claude { "settings.json" } else { "cli.json" });
    if !c.restore {
        let data = if claude {
            render(c, "claude.json.tpl")?
        } else {
            opencode(c)?
        };
        generated(&file, &data)?;
        if !claude {
            // Prune pre-rebrand per-theme files.
            let themes = dir.join("themes");
            if themes.is_dir() {
                for item in fs::read_dir(&themes)? {
                    let item = item?;
                    if item.file_name().to_string_lossy().starts_with("omarchy-") {
                        fs::remove_file(item.path())?;
                    }
                }
            }
        }
        if c.preinstall {
            return Ok(());
        }
    }
    if claude {
        pick(c, &path, "/theme", json!("custom:samarchy"))?;
    } else {
        // OpenCode 2 copies the settings from tui.json when it has no cli.json yet, so let it.
        let tui = dir.join("tui.json");
        if path.try_exists()? || !tui.try_exists()? {
            let mode = if c.t["windows"]["personalizeAppsLight"] == 1 {
                "light"
            } else {
                "dark"
            };
            pick(c, &path, "/theme", json!({"name":name,"mode":mode}))?;
        }
        // OpenCode 1 can't read our theme file, but this one follows the terminal's colors.
        pick(c, &tui, "/theme", json!("system"))?;
    }
    if c.restore && claude {
        if file.is_file() && prefs(&file)?["name"] == "Samarchy" {
            fs::remove_file(&file)?;
        }
        let legacy = dir.join("themes/omarchy.json");
        if legacy.is_file() && prefs(&legacy)?["name"] == "Omarchy" {
            fs::remove_file(legacy)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn json_restore_preserves_later_edits_and_absent_theme() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = sandbox(dir.path())?;
        let oc = c.home.join(".config/opencode/cli.json");
        let claude = c.home.join(".claude/settings.json");
        fs::create_dir_all(claude.parent().unwrap())?;
        write(&oc, r#"{"model":"old","theme":{"name":"personal"}}"#)?;
        c.preinstall = true;
        run(&c, "opencode")?;
        assert!(!bak(&oc).exists());
        let doc = prefs(c.home.join(".config/opencode/themes/samarchy-nord.json"))?;
        assert_eq!(doc["light"]["hue"], doc["dark"]["hue"]);
        assert_eq!(doc["dark"]["hue"]["interactive"]["400"], c.t["accent"]);
        assert_eq!(doc["light"]["hue"]["neutral"]["900"], "#2e3440");
        c.preinstall = false;
        for key in ["claude", "opencode"] {
            run(&c, key)?;
            run(&c, key)?;
        }
        assert_eq!(prefs(&claude)?["theme"], "custom:samarchy");
        let tui = oc.with_file_name("tui.json");
        assert_eq!(prefs(&tui)?["theme"], "system");
        let mut live = prefs(&oc)?;
        assert_eq!(live["theme"], json!({"name":"samarchy-nord","mode":"dark"}));
        live["model"] = json!("new");
        write(&oc, live.to_string())?;
        c.restore = true;
        run(&c, "claude")?;
        run(&c, "opencode")?;
        assert_eq!(prefs(&tui)?, json!({}));
        assert_eq!(
            prefs(&oc)?,
            json!({"theme":{"name":"personal"},"model":"new"})
        );
        assert_eq!(prefs(&claude)?, json!({}));
        assert!(!c.home.join(".claude/themes/samarchy.json").exists());
        Ok(())
    }

    #[test]
    fn apply_twice_and_restore_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = sandbox(dir.path())?;
        let profile = c
            .home
            .join("Documents/PowerShell/Microsoft.PowerShell_profile.ps1");
        let sp = c.home.join(".config/starship.toml");
        let al = c.roaming.join("alacritty/alacritty.toml");
        let wez = c.home.join(".config/wezterm/colors/Samarchy.toml");
        let bat = c.roaming.join("bat/config");
        let mintty = c.home.join(".minttyrc");
        let lazy = c.roaming.join("lazygit/config.yml");
        let star = "\u{feff}format = '$directory'\n[directory]\nstyle = 'blue'\n";
        write(&sp, star)?;
        write(&profile, "# mine\n")?;
        write(&al, "[window]\nopacity = 0.9\n")?;
        write(c.home.join(".wezterm.lua"), "return {}")?;
        write(&bat, "--paging=never\n--theme=old\n")?;
        write(&mintty, "Font=Mine")?;
        let keys = ["shell", "starship", "alacritty", "wezterm", "cli", "extras"];
        for key in keys {
            run(&c, key)?;
            run(&c, key)?;
        }
        assert_eq!(read(&profile)?.matches("# >>> Samarchy").count(), 1);
        assert_eq!(read(&sp)?.matches("[palettes.samarchy]").count(), 1);
        assert!(read(&sp)?.starts_with("palette = \"samarchy\""));
        assert_eq!(
            read(&al)?,
            "general.import = [\"samarchy.toml\"] # Samarchy\r\n[window]\nopacity = 0.9\n"
        );
        assert!(read(&profile)?.contains("$PSStyle.FileInfo.Directory"));
        assert!(read(&wez)?.contains("brights = ["));
        assert!(read(&bat)?.contains("--theme=\"ansi\""));
        assert!(read(&lazy)?.starts_with(MARK));
        c.restore = true;
        for key in keys {
            run(&c, key)?;
        }
        assert_eq!(read(profile)?, "# mine\n");
        assert!(
            !c.home
                .join("Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1")
                .exists()
        );
        assert!(allows_scripts(Some("remotesigned")));
        assert!(!allows_scripts(Some("AllSigned")) && !allows_scripts(None));
        assert_eq!(fs::read(sp)?, star.as_bytes());
        assert_eq!(read(al)?, "[window]\nopacity = 0.9\n");
        assert!(wez.is_file());
        assert_eq!(read(bat)?, "--paging=never\r\n--theme=old\r\n");
        assert_eq!(read(mintty)?, "Font=Mine");
        assert!(!lazy.exists());
        Ok(())
    }

    #[test]
    fn only_our_old_shell_colors_count_as_legacy() {
        assert!(legacy(
            "--color=fg:#f0f2f5,bg:#0a1220,hl:#b8b8b6,fg+:#ffffff,header:#fcfdfd"
        ));
        assert!(legacy(
            "di=1;38;2;184;184;182:fi=38;2;240;242;245:*.jpg=38;2;228;139;122"
        ));
        assert!(!legacy("--height=40% --color=fg:#f0f2f5"));
        assert!(!legacy("di=34:fi=0"));
    }

    #[test]
    fn starship_keeps_later_edits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = sandbox(dir.path())?;
        let path = c.home.join(".config/starship.toml");
        write(&path, "[directory]\nstyle = 'blue'\n")?;
        run(&c, "starship")?;
        write(&path, read(&path)?.replace("'blue'", "'red'"))?;
        c.restore = true;
        run(&c, "starship")?;
        assert_eq!(read(path)?.trim_end(), "[directory]\nstyle = 'red'");
        Ok(())
    }

    #[test]
    fn btop_started_through_a_link_is_themed_there_too() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let real = tmp.path().join("package/btop4win.exe");
        let link = tmp.path().join("links/btop.exe");
        write(&real, "")?;
        fs::create_dir(link.parent().unwrap())?;
        assert_eq!(btop_dirs(&real)?.len(), 1);
        // Making links needs Developer Mode or admin.
        if std::os::windows::fs::symlink_file(&real, &link).is_ok() {
            let dirs = btop_dirs(&link)?;
            assert!(dirs[0].ends_with("links") && dirs[1].ends_with("package"));
        }
        Ok(())
    }

    #[test]
    fn btop_preinstall_and_selective_restore() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = sandbox(dir.path())?;
        let path = dir.path().join("btop.conf");
        let old = "color_theme = \"custom$1\"\r\n";
        write(&path, old)?;
        c.preinstall = true;
        btop(&c, dir.path())?;
        assert_eq!(read(&path)?, old);
        assert!(dir.path().join("themes/samarchy-nord.theme").is_file());
        assert!(!bak(&path).exists());
        c.preinstall = false;
        btop(&c, dir.path())?;
        assert_eq!(read(&path)?, "color_theme = \"samarchy-nord\"\r\n");
        write(&path, read(&path)? + "update_ms = 1000\n")?;
        c.restore = true;
        btop(&c, dir.path())?;
        assert_eq!(read(path)?, format!("{old}update_ms = 1000\n"));
        assert!(!dir.path().join("themes/samarchy-nord.theme").exists());
        // installed, but never opened
        let new = dir.path().join("new");
        fs::create_dir_all(&new)?;
        btop(&c, &new)?;
        assert!(!new.join("btop.conf").exists());
        c.restore = false;
        for _ in 0..2 {
            btop(&c, &new)?;
        }
        assert!(read(new.join("btop.conf"))?.starts_with("color_theme = \"samarchy-nord\""));
        c.restore = true;
        btop(&c, &new)?;
        assert!(read(new.join("btop.conf"))?.starts_with("color_theme = \"Default\""));
        Ok(())
    }

    #[test]
    fn noctty_includes_our_colors_and_goes_back() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = sandbox(dir.path())?;
        let path = c.local.join("noctty/config.ghostty");
        let colors = c.local.join("noctty/samarchy.ghostty");
        let raw = "\u{feff}theme = Atom One Dark\r\nfont-size = 12";
        write(&path, raw)?;
        run(&c, "noctty")?;
        run(&c, "noctty")?;
        assert!(read(&path)?.ends_with("12\n# Samarchy\nconfig-file = ?samarchy.ghostty\n"));
        assert_eq!(read(&path)?.matches("samarchy.ghostty").count(), 1);
        let text = read(&colors)?;
        assert!(text.contains(&format!(
            "background = {}\n",
            c.t["background"].as_str().unwrap()
        )));
        assert_eq!(text.matches("palette = ").count(), 16);
        c.restore = true;
        run(&c, "noctty")?;
        assert_eq!(fs::read(&path)?, raw.as_bytes());
        assert!(!colors.exists());
        Ok(())
    }

    #[test]
    fn alacritty_import_goes_in_the_general_table_there_is() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = sandbox(dir.path())?;
        let path = c.roaming.join("alacritty/alacritty.toml");
        let ours = "import = [\"samarchy.toml\"] # Samarchy\r\n";
        let raw = "[window]\r\nopacity = 0.9\r\n[general]\r\nlive_config_reload = true\r\n";
        // what earlier versions wrote at the top
        write(&path, format!("{ours}{raw}"))?;
        for _ in 0..2 {
            run(&c, "alacritty")?;
            let want = raw.replace("[general]\r\n", &format!("[general]\r\n{ours}"));
            assert_eq!(read(&path)?, want);
        }
        c.restore = true;
        run(&c, "alacritty")?;
        assert_eq!(read(&path)?, raw);
        Ok(())
    }

    #[test]
    fn opencode_2_still_gets_to_copy_the_old_settings() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let c = sandbox(dir.path())?;
        let tui = c.home.join(".config/opencode/tui.json");
        write(&tui, r#"{"theme":"nord","scroll_speed":3}"#)?;
        run(&c, "opencode")?;
        run(&c, "opencode")?;
        assert_eq!(prefs(&tui)?, json!({"theme":"system","scroll_speed":3}));
        assert!(!tui.with_file_name("cli.json").exists());
        Ok(())
    }

    #[test]
    fn protects_custom_configs_and_rejects_profile_injection() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = sandbox(dir.path())?;
        let sp = c.home.join(".config/starship.toml");
        let al = c.roaming.join("alacritty/alacritty.toml");
        let oc = c.home.join(".config/opencode/cli.json");
        write(&sp, "palette = 'mine'\n")?;
        write(&al, "[general]\nimport = ['mine.toml']\n")?;
        write(&oc, "{invalid")?;
        run(&c, "starship")?;
        run(&c, "alacritty")?;
        assert!(run(&c, "opencode").is_err());
        assert_eq!(read(sp)?, "palette = 'mine'\n");
        assert_eq!(read(al)?, "[general]\nimport = ['mine.toml']\n");
        assert_eq!(read(oc)?, "{invalid");
        c.t["displayName"] = json!("abc\nWrite-Host injected");
        assert!(run(&c, "shell").is_err());
        assert!(!c.home.join("Documents").exists());
        Ok(())
    }
}
