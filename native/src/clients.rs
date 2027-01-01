use crate::{Context, backup, original, read, render, restore, write};
use anyhow::{Context as _, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

pub fn run(c: &Context, key: &str) -> Result<()> {
    if c.preinstall && key != "obsidian" {
        return Ok(());
    }
    match key {
        "discord" => discord(c),
        "obsidian" => obsidian(c),
        "qbittorrent" => qbittorrent(c),
        "obs" => obs(c),
        "flow" | "powertoys" => launcher(c, key),
        _ => bail!("Unknown client: {key}"),
    }
}

fn mode(c: &Context) -> &'static str {
    if c.t["windows"]["personalizeAppsLight"] == 1 {
        "light"
    } else {
        "dark"
    }
}

fn settings(path: &Path) -> Result<Value> {
    if !path.try_exists()? {
        return Ok(json!({}));
    }
    parse(path, &read(path)?)
}

fn parse(path: &Path, raw: &str) -> Result<Value> {
    let value: Value =
        serde_json::from_str(raw).with_context(|| format!("Invalid JSON in {}", path.display()))?;
    ensure!(value.is_object(), "Expected object in {}", path.display());
    Ok(value)
}

fn original_json(path: &Path) -> Result<Option<Value>> {
    original(path)?.map(|raw| parse(path, &raw)).transpose()
}

fn reset(obj: &mut Value, key: &str, old: &Value) {
    if let Some(v) = old.get(key) {
        obj[key] = v.clone();
    } else if let Some(map) = obj.as_object_mut() {
        map.remove(key);
    }
}

// Probe before closing a client, then merge again after it flushes its settings.
fn edit(
    c: &Context,
    path: &Path,
    client: &mut Client,
    update: impl Fn(&mut Value) -> Result<()>,
) -> Result<()> {
    let mut stopped = false;
    loop {
        let before = settings(path)?;
        let mut next = before.clone();
        update(&mut next)?;
        if next == before {
            crate::check::kept(path);
            return Ok(());
        }
        if !c.test && !client.names.is_empty() && !stopped && client.stop()? {
            stopped = true;
            continue;
        }
        if !c.restore {
            backup(path)?;
        }
        write(path, serde_json::to_vec_pretty(&next)?)?;
        return Ok(());
    }
}

fn baseline(c: &Context, key: &str) -> Result<Option<Value>> {
    if c.test {
        return Ok(None);
    }
    let data = settings(&c.root.join("factory/baseline.json"))?;
    Ok(data["observedOriginals"]
        .get(key)
        .filter(|v| v.is_string())
        .cloned())
}

fn launcher(c: &Context, key: &str) -> Result<()> {
    let flow = key == "flow";
    let (path, field) = if flow {
        (
            c.roaming.join("FlowLauncher/Settings/Settings.json"),
            "Theme",
        )
    } else {
        (c.local.join("Microsoft/PowerToys/settings.json"), "theme")
    };
    if !path.is_file() || (!flow && read(&path)?.trim().is_empty()) {
        return Ok(());
    }
    if !flow && c.restore && restore(&path)? {
        return Ok(());
    }
    let old = if c.restore {
        original_json(&path)?
    } else {
        None
    };
    let fallback = if c.restore && old.is_none() {
        baseline(
            c,
            if flow {
                "flowLauncherTheme"
            } else {
                "powertoysTheme"
            },
        )?
    } else {
        None
    };
    let mut client = Client::new(if flow { &["Flow.Launcher.exe"] } else { &[] });
    let theme = c.roaming.join("FlowLauncher/Themes/Samarchy.xaml");
    if flow && !c.restore {
        settings(&path)?;
        let next = render(c, "flow.xaml.tpl")?;
        if !theme.is_file() || read(&theme)? != next {
            // Flow only reads the file when it starts.
            if !c.test {
                client.stop()?;
            }
            write(&theme, next)?;
        }
    }
    edit(c, &path, &mut client, |v| {
        if let Some(orig) = &old {
            reset(v, field, orig);
        } else if let Some(theme) = &fallback {
            v[field] = theme.clone();
        } else if !c.restore {
            // PowerToys can follow Windows, which changes its open windows too.
            v[field] = json!(if flow { "Samarchy" } else { "system" });
        }
        Ok(())
    })?;
    if flow && c.restore && theme.is_file() {
        fs::remove_file(theme)?;
    }
    Ok(())
}

fn switch_list(
    v: &mut Value,
    field: &str,
    prefix: &str,
    old_prefix: &str,
    suffix: &str,
    add: Option<&str>,
    old: &Value,
) -> Result<bool> {
    let mut items = match v.get(field) {
        None | Some(Value::Null) => vec![],
        Some(Value::Array(a)) => a.clone(),
        _ => bail!("Expected array in {field}"),
    };
    let n = items.len();
    items.retain(|item| {
        !item.as_str().is_some_and(|name| {
            let name = name.to_ascii_lowercase();
            (name.starts_with(prefix) || (!old_prefix.is_empty() && name.starts_with(old_prefix)))
                && name.ends_with(suffix)
        })
    });
    let removed = n != items.len();
    if let Some(name) = add {
        items.push(json!(name));
    } else if !removed {
        return Ok(false);
    }
    if items.is_empty() && old.get(field).is_none() {
        v.as_object_mut().unwrap().remove(field);
    } else {
        v[field] = Value::Array(items);
    }
    Ok(removed)
}

fn obsidian(c: &Context) -> Result<()> {
    let registry = settings(&c.roaming.join("obsidian/obsidian.json"))?;
    let Some(vaults) = registry["vaults"].as_object() else {
        return Ok(());
    };
    let dirs: BTreeSet<_> = vaults
        .values()
        .filter_map(|v| v["path"].as_str())
        .map(Path::new)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(".obsidian"))
        .filter(|p| p.is_dir())
        .collect();
    let mut client = Client::new(&["Obsidian.exe"]);
    let mut snippet = None;
    if !c.restore && !dirs.is_empty() {
        let name = c.t["name"].as_str().context("Missing theme name")?;
        ensure!(
            !name.is_empty() && !name.contains(['/', '\\', ':']),
            "Invalid theme name"
        );
        let id = format!("samarchy-{name}");
        let css = render(c, "obsidian.css.tpl")?;
        for dir in &dirs {
            let file = dir.join("snippets").join(format!("{id}.css"));
            if !file.try_exists()? || read(&file)? != css {
                write(file, &css)?;
            }
            // Prune pre-rebrand snippets.
            for entry in fs::read_dir(dir.join("snippets"))? {
                let entry = entry?;
                if entry.file_name().to_string_lossy().starts_with("omarchy-") {
                    fs::remove_file(entry.path())?;
                }
            }
        }
        snippet = Some(id);
    }
    if c.preinstall {
        return Ok(());
    }
    for dir in dirs {
        let appearance = dir.join("appearance.json");
        if !appearance.is_file() {
            continue;
        }
        let old = if c.restore {
            original_json(&appearance)?
        } else {
            None
        };
        let empty = json!({});
        let before = old.as_ref().unwrap_or(&empty);
        edit(c, &appearance, &mut client, |v| {
            let removed = switch_list(
                v,
                "enabledCssSnippets",
                "samarchy-",
                "omarchy-",
                "",
                snippet.as_deref(),
                before,
            )?;
            if !c.restore {
                v["baseTheme"] = json!(mode(c));
            } else if removed || old.is_some() {
                reset(v, "baseTheme", before);
            }
            Ok(())
        })?;
        let app = dir.join("app.json");
        if app.is_file() {
            let old = if c.restore {
                original_json(&app)?
            } else {
                None
            };
            edit(c, &app, &mut client, |v| {
                if !c.restore {
                    v["baseTheme"] = json!(mode(c));
                } else if let Some(orig) = &old {
                    reset(v, "baseTheme", orig);
                } else if let Some(theme) = baseline(c, "obsidianAppBaseTheme")? {
                    v["baseTheme"] = theme;
                }
                Ok(())
            })?;
        }
    }
    Ok(())
}

use std::os::windows::{
    ffi::OsStringExt,
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use windows_sys::Win32::{
    Foundation::{ERROR_NO_MORE_FILES, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_OBJECT_0},
    System::{Diagnostics::ToolHelp::*, RemoteDesktop::ProcessIdToSessionId, Threading::*},
    UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
    },
};

/// Apps closed for a change, which open again once this is dropped.
pub struct Client {
    names: &'static [&'static str],
    reopen: BTreeSet<PathBuf>,
}

struct Process {
    id: u32,
    exe: PathBuf,
    handle: OwnedHandle,
}

fn session(pid: u32) -> Result<u32> {
    let mut id = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut id) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(id)
}

fn phoenix(path: &Path) -> bool {
    path.iter().any(|s| {
        s.to_string_lossy()
            .to_ascii_lowercase()
            .starts_with("phoenix-")
    })
}

impl Client {
    fn new(names: &'static [&'static str]) -> Self {
        Self {
            names,
            reopen: BTreeSet::new(),
        }
    }

    fn matches(&self, name: &str) -> bool {
        self.names.iter().any(|n| n.eq_ignore_ascii_case(name))
    }

    /// These hold unsaved work, so they get the same close request as their X button.
    fn gentle(&self) -> bool {
        self.matches("Obsidian.exe") || self.matches("notepad++.exe")
    }

    fn running(&self) -> Result<Vec<Process>> {
        let mut found = Vec::new();
        // Keep the handles through shutdown so a recycled PID can't target another app.
        unsafe {
            let current = session(GetCurrentProcessId())?;
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return Err(std::io::Error::last_os_error().into());
            }
            let snapshot = OwnedHandle::from_raw_handle(snapshot);
            let mut entry = PROCESSENTRY32W::default();
            entry.dwSize = std::mem::size_of_val(&entry) as u32;
            let mut ok = Process32FirstW(snapshot.as_raw_handle(), &mut entry);
            while ok != 0 {
                let pid = entry.th32ProcessID;
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&x| x == 0)
                    .unwrap_or(entry.szExeFile.len());
                if self.matches(&String::from_utf16_lossy(&entry.szExeFile[..len]))
                    && session(pid)? == current
                {
                    let mut rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
                    if !self.matches("qbittorrent.exe") && !self.gentle() {
                        rights |= PROCESS_TERMINATE;
                    }
                    let raw = OpenProcess(rights, 0, pid);
                    if raw.is_null() {
                        return Err(std::io::Error::last_os_error().into());
                    }
                    let handle = OwnedHandle::from_raw_handle(raw);
                    let mut buf = vec![0; 32768];
                    let mut size = buf.len() as u32;
                    if QueryFullProcessImageNameW(raw, 0, buf.as_mut_ptr(), &mut size) == 0 {
                        return Err(std::io::Error::last_os_error().into());
                    }
                    let exe = PathBuf::from(std::ffi::OsString::from_wide(&buf[..size as usize]));
                    ensure!(
                        exe.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| self.matches(n)),
                        "Process changed during lookup"
                    );
                    if !self.matches("Discord.exe") || !phoenix(&exe) {
                        found.push(Process {
                            id: pid,
                            exe,
                            handle,
                        });
                    }
                }
                ok = Process32NextW(snapshot.as_raw_handle(), &mut entry);
            }
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
                return Err(err.into());
            }
        }
        Ok(found)
    }

    fn stop(&mut self) -> Result<bool> {
        let processes = self.running()?;
        if processes.is_empty() {
            return Ok(false);
        }
        let gentle = self.gentle();
        if gentle {
            unsafe extern "system" fn close(hwnd: HWND, data: LPARAM) -> i32 {
                unsafe {
                    let mut pid = 0;
                    GetWindowThreadProcessId(hwnd, &mut pid);
                    let processes = &*(data as *const Vec<Process>);
                    if IsWindowVisible(hwnd) != 0 && processes.iter().any(|p| p.id == pid) {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                }
                1
            }
            unsafe {
                EnumWindows(Some(close), &processes as *const _ as LPARAM);
            }
        } else {
            for p in &processes {
                let h = p.handle.as_raw_handle();
                unsafe {
                    // Helper processes can already be on their way out with the first one.
                    if TerminateProcess(h, 0) == 0 && WaitForSingleObject(h, 5000) != WAIT_OBJECT_0
                    {
                        bail!("Could not close {}", p.exe.display());
                    }
                }
                self.reopen.insert(p.exe.clone());
            }
        }
        let deadline =
            std::time::Instant::now() + std::time::Duration::from_secs(if gentle { 10 } else { 5 });
        for p in processes {
            let ms = deadline
                .saturating_duration_since(std::time::Instant::now())
                .as_millis() as u32;
            ensure!(
                unsafe { WaitForSingleObject(p.handle.as_raw_handle(), ms) } == WAIT_OBJECT_0,
                "Please quit {} and retry",
                p.exe.display()
            );
            self.reopen.insert(p.exe);
        }
        if !self.running()?.is_empty() {
            self.reopen.clear();
            bail!("Client restarted before settings could be saved");
        }
        Ok(true)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        for exe in &self.reopen {
            // Its own log lines would end up in ours.
            let opened = std::process::Command::new(exe)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
            if let Err(err) = opened {
                eprintln!("Unable to reopen {}: {err}", exe.display());
            }
        }
    }
}

fn qb_ini(ini: &str, path: &str) -> String {
    let mut output = String::new();
    let mut preferences = false;
    let mut inserted = false;
    let mut enabled = false;
    let mut selected = false;
    let lines = format!("General\\CustomUIThemePath={path}\r\nGeneral\\UseCustomUITheme=true\r\n");
    for line in ini.split_inclusive('\n') {
        let text = line.trim();
        if text.starts_with('[') {
            preferences = text.eq_ignore_ascii_case("[Preferences]");
            if preferences && !inserted {
                output.push_str("[Preferences]\r\n");
                output.push_str(&lines);
                inserted = true;
                continue;
            }
        }
        if preferences {
            if let Some((key, value)) = text.split_once('=') {
                if key.eq_ignore_ascii_case(r"General\CustomUIThemePath") {
                    selected = value == path;
                    continue;
                }
                if key.eq_ignore_ascii_case(r"General\UseCustomUITheme") {
                    enabled = value.eq_ignore_ascii_case("true");
                    continue;
                }
            }
        }
        output.push_str(line);
    }
    if !inserted {
        output.push_str("\r\n[Preferences]\r\n");
        output.push_str(&lines);
    }
    if selected && enabled {
        ini.to_owned()
    } else {
        output
    }
}

pub fn close(c: &Context, names: &'static [&'static str]) -> Result<Client> {
    let mut client = Client::new(names);
    if !c.test {
        client.stop()?;
    }
    Ok(client)
}

fn is_open(c: &Context, exe: &'static [&'static str]) -> Result<bool> {
    Ok(!c.test && !Client::new(exe).running()?.is_empty())
}

/// Returns the old value and the edited text. Without a wanted value the key is removed.
fn edit_ini(raw: &str, section: &str, key: &str, wanted: Option<&str>) -> (Option<String>, String) {
    let header = format!("[{section}]");
    let line = wanted.map(|value| format!("{key}={value}\r\n"));
    let mut lines: Vec<&str> = raw.split_inclusive('\n').collect();
    let Some(start) = lines.iter().position(|l| l.trim() == header) else {
        let added = line.map(|line| format!("\r\n{header}\r\n{line}"));
        return (None, raw.to_owned() + &added.unwrap_or_default());
    };
    let first = start + 1;
    let found = lines[first..]
        .iter()
        .take_while(|l| !l.starts_with('['))
        .position(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == key))
        .map(|i| first + i);
    let old = found
        .and_then(|i| lines.remove(i).split_once('='))
        .map(|(_, value)| value.trim().to_owned());
    if let Some(line) = &line {
        lines.insert(found.unwrap_or(first), line);
    }
    (old, lines.concat())
}

fn obs(c: &Context) -> Result<()> {
    const ID: &str = "com.samarchy.Theme";
    let dir = c.roaming.join("obs-studio");
    // OBS 31 moved this setting from global.ini to user.ini.
    let files = [dir.join("user.ini"), dir.join("global.ini")];
    let Some(ini) = files.iter().find(|file| file.is_file()) else {
        return Ok(());
    };
    let theme = dir.join("themes/Samarchy.ovt");
    if !c.restore {
        let (parent, dark) = match mode(c) {
            "light" => ("com.obsproject.Yami.Light", "false"),
            _ => ("com.obsproject.Yami", "true"),
        };
        let text = render(c, "obs.ovt.tpl")?
            .replace("PARENT", parent)
            .replace("IS_DARK", dark);
        write(&theme, text)?;
    }
    let raw = read(ini)?;
    let chosen = |text: &str| edit_ini(text, "Appearance", "Theme", None).0;
    let current = chosen(&raw);
    let wanted = if !c.restore {
        Some(ID.to_owned())
    } else if current.as_deref() == Some(ID) {
        original(ini)?.and_then(|text| chosen(&text))
    } else {
        current.clone()
    };
    if wanted != current {
        ensure!(!is_open(c, &["obs64.exe"])?, "Close OBS Studio and retry");
        backup(ini)?;
        let (_, next) = edit_ini(&raw, "Appearance", "Theme", wanted.as_deref());
        write(ini, next)?;
    }
    if c.restore && theme.is_file() {
        fs::remove_file(theme)?;
    }
    Ok(())
}

fn remove_qb_theme(folder: &Path) -> Result<()> {
    if !folder.is_dir() {
        return Ok(());
    }
    for name in ["config.json", "stylesheet.qss"] {
        let file = folder.join(name);
        if file.try_exists()? {
            fs::remove_file(file)?;
        }
    }
    if fs::read_dir(folder)?.next().is_none() {
        fs::remove_dir(folder)?;
    }
    Ok(())
}

fn qb_colors(t: &Value) -> Value {
    let mut colors = json!({"Palette.Mid": t["extra"]["border"]});
    for (color, keys) in [
        ("background", "Palette.Window Palette.Base Palette.Button"),
        (
            "backgroundDark",
            "Palette.AlternateBase Palette.ToolTipBase Palette.Dark Palette.Shadow",
        ),
        (
            "foreground",
            "Palette.WindowText Palette.Text Palette.ToolTipText Palette.ButtonText Log.Normal",
        ),
        ("foregroundBright", "Palette.BrightText"),
        ("selectionBackground", "Palette.Highlight"),
        ("selectionForeground", "Palette.HighlightedText"),
        (
            "accent",
            "Palette.Link TransferList.Uploading TransferList.ForcedUploading",
        ),
        ("magenta", "Palette.LinkVisited"),
        (
            "brightBlack",
            "Palette.Light Palette.Midlight Palette.WindowTextDisabled Palette.TextDisabled Palette.ButtonTextDisabled Log.Time TransferList.StalledDownloading TransferList.StalledUploading TransferList.PausedDownloading TransferList.PausedUploading",
        ),
        ("blue", "Log.Info"),
        (
            "yellow",
            "Log.Warning TransferList.QueuedDownloading TransferList.QueuedUploading TransferList.Allocating",
        ),
        (
            "red",
            "Log.Critical Log.BannedPeer TransferList.MissingFiles TransferList.Error",
        ),
        (
            "green",
            "TransferList.Downloading TransferList.DownloadingMetadata TransferList.ForcedDownloading",
        ),
        (
            "cyan",
            "TransferList.CheckingDownloading TransferList.CheckingUploading TransferList.CheckingResumeData TransferList.Moving",
        ),
    ] {
        for key in keys.split_whitespace() {
            colors[key] = t[color].clone();
        }
    }
    colors
}

fn qbittorrent(c: &Context) -> Result<()> {
    let dir = c.roaming.join("qBittorrent");
    let ini = dir.join("qBittorrent.ini");
    if !ini.is_file() {
        return Ok(());
    }
    let theme = dir.join("samarchy-theme");
    let config = theme.join("config.json");
    let sheet = theme.join("stylesheet.qss");
    let closed = || -> Result<()> {
        ensure!(
            !is_open(c, &["qbittorrent.exe"])?,
            "Quit qBittorrent from the tray and retry"
        );
        Ok(())
    };
    if c.restore {
        closed()?;
        if restore(&ini)? {
            remove_qb_theme(&theme)?;
            remove_qb_theme(&dir.join("omarchy-theme"))?;
        }
        return Ok(());
    }
    let t = &c.t;
    write(
        &config,
        serde_json::to_vec_pretty(&json!({"colors": qb_colors(t)}))?,
    )?;
    let get = |k: &str| t[k].as_str().unwrap_or_default();
    write(
        sheet,
        format!(
            "/* created by Samarchy for Windows: {} */\r\nQWidget {{ background-color: {}; color: {}; selection-background-color: {}; selection-color: {}; }}\r\n",
            get("displayName"),
            get("background"),
            get("foreground"),
            get("selectionBackground"),
            get("selectionForeground")
        ),
    )?;
    let before = read(&ini)?;
    let next = qb_ini(&before, &config.to_string_lossy().replace('\\', "/"));
    if next != before {
        closed()?;
        backup(&ini)?;
        write(ini, next)?;
    }
    // The folder's name before the rebrand.
    remove_qb_theme(&dir.join("omarchy-theme"))
}

fn discord_css(t: &Value) -> Result<String> {
    let get = |k: &str| t[k].as_str().unwrap_or_default();
    let bg = get("background");
    let hex = bg.trim_start_matches('#');
    ensure!(hex.len() == 6 && hex.is_ascii(), "Invalid background");
    let [_, r, g, b] = u32::from_str_radix(hex, 16)?
        .to_be_bytes()
        .map(|x| x as f64 / 255.);
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    let delta = hi - lo;
    let light = (hi + lo) / 2.;
    let (hue, sat) = if delta == 0. {
        (0., 0.)
    } else {
        let h = if hi == r {
            (g - b) / delta
        } else if hi == g {
            (b - r) / delta + 2.
        } else {
            (r - g) / delta + 4.
        };
        (
            (h * 60.).rem_euclid(360.),
            delta / (1. - (2. * light - 1.).abs()),
        )
    };
    let decimal = |x: f64| {
        format!("{x:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    let mut css = format!(
        r#"/**
 * @name Samarchy
 * @author Samarchy
 * @description {} colors from the Samarchy theme picker
 * @version 1.0.0
 */
:root {{ --theme-h: {} !important; --theme-s: {}% !important; --theme-l: {}% !important; }}
:root, .theme-dark, .theme-light {{ --samarchy-bg: {bg}; --samarchy-bg-dark: {}; --samarchy-fg: {}; --samarchy-muted: {}; --samarchy-accent: {}; --samarchy-selection: {};
"#,
        get("displayName").replace("*/", ""),
        decimal(hue),
        decimal(sat * 100.),
        decimal(light * 100.),
        get("backgroundDark"),
        get("foregroundBright"),
        get("muted"),
        get("accent"),
        get("selectionBackground")
    );
    css.push_str(r#"  --brand-500: var(--samarchy-accent); --brand-560: var(--samarchy-accent); --brand-experiment: var(--samarchy-accent); --brand-experiment-560: var(--samarchy-accent);
  --text-normal: var(--samarchy-fg); --text-default: var(--samarchy-fg); --text-muted: var(--samarchy-muted); --header-primary: var(--samarchy-fg); --header-secondary: var(--samarchy-muted);
  --interactive-normal: var(--samarchy-fg); --interactive-active: var(--samarchy-accent); --text-link: var(--samarchy-accent);
  --text-strong: var(--samarchy-fg) !important; --text-subtle: var(--samarchy-fg) !important; --channels-default: var(--samarchy-fg) !important; --icon-strong: var(--samarchy-fg) !important; --icon-default: var(--samarchy-fg) !important; --icon-subtle: var(--samarchy-fg) !important; --icon-muted: var(--samarchy-muted) !important;
  --input-background-default: var(--samarchy-bg-dark) !important; --input-text-default: var(--samarchy-fg) !important; --input-placeholder-text-default: var(--samarchy-muted) !important; --chat-background-default: var(--samarchy-bg-dark) !important; --channel-text-area-placeholder: var(--samarchy-muted) !important;
  --background-surface-high: var(--samarchy-bg) !important; --background-surface-higher: var(--samarchy-bg) !important; --background-surface-highest: var(--samarchy-bg-dark) !important; --card-background-default: var(--samarchy-bg-dark) !important; --background-code: var(--samarchy-bg-dark) !important;
  --samarchy-hover: color-mix(in oklab, var(--samarchy-accent) 14%, transparent); --samarchy-active: color-mix(in oklab, var(--samarchy-accent) 24%, transparent); --samarchy-highlight: color-mix(in oklab, var(--samarchy-accent) 20%, transparent); --samarchy-mention: color-mix(in oklab, var(--samarchy-accent) 30%, transparent);
  --background-modifier-selected: var(--samarchy-active) !important; --background-modifier-hover: var(--samarchy-hover) !important; --background-modifier-active: var(--samarchy-active) !important;
  --mention-background: var(--samarchy-mention) !important; --mention-foreground: var(--samarchy-fg) !important;
  --message-highlight-background-default: var(--samarchy-highlight) !important; --message-highlight-background-hover: var(--samarchy-active) !important;
  --message-mentioned-background-default: var(--samarchy-highlight) !important; --message-mentioned-background-hover: var(--samarchy-active) !important;
  --keyword-highlight-background: var(--samarchy-mention) !important;
  --interactive-background-hover: var(--samarchy-hover) !important; --interactive-background-selected: var(--samarchy-active) !important; --interactive-background-active: var(--samarchy-active) !important;
  --interactive-text-default: var(--samarchy-fg) !important; --interactive-text-hover: var(--samarchy-fg) !important; --interactive-text-active: var(--samarchy-accent) !important; --interactive-icon-default: var(--samarchy-fg) !important; --interactive-icon-hover: var(--samarchy-fg) !important; --interactive-icon-active: var(--samarchy-accent) !important;
  --background-base-lowest: var(--samarchy-bg-dark) !important; --background-base-lower: var(--samarchy-bg) !important; --background-base-low: var(--samarchy-bg) !important; }
.theme-dark ::selection, .theme-light ::selection { background: var(--samarchy-accent) !important; color: var(--samarchy-bg) !important; }
.custom-theme-background {"#);
    for suffix in [
        "",
        "-lowest",
        "-lower",
        "-low",
        "-high",
        "-higher",
        "-highest",
        "-chat",
        "-app-frame",
    ] {
        css.push_str(&format!(
            " --background-gradient{suffix}: initial !important;"
        ));
    }
    css.push_str(" }");
    Ok(css)
}

fn betterdiscord_theme(c: &Context, dir: &Path, client: &mut Client) -> Result<()> {
    let data = dir.join("data");
    if !data.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(data)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        edit(c, &entry.path().join("themes.json"), client, |v| {
            v.as_object_mut().unwrap().retain(|key, _| {
                let key = key.to_ascii_lowercase();
                !key.starts_with("samarchy") && !key.starts_with("omarchy")
            });
            if !c.restore {
                v["Samarchy"] = json!(true);
            }
            Ok(())
        })?;
    }
    Ok(())
}

// Vesktop and Equicord share these settings.
fn vencord_theme(c: &Context, dir: &Path, client: &mut Client) -> Result<()> {
    let path = dir.join("settings/settings.json");
    let old = if c.restore {
        original_json(&path)?.unwrap_or_default()
    } else {
        Value::Null
    };
    edit(c, &path, client, |v| {
        let removed = switch_list(
            v,
            "enabledThemes",
            "samarchy",
            "omarchy",
            ".css",
            (!c.restore).then_some("samarchy.css"),
            &old,
        )?;
        if c.restore {
            if removed || !old.is_null() {
                if let Some(plugins) = v.get_mut("plugins") {
                    ensure!(plugins.is_object(), "Invalid plugins in {}", path.display());
                    reset(plugins, "ClientTheme", &old["plugins"]);
                    if plugins.as_object().unwrap().is_empty() && old.get("plugins").is_none() {
                        v.as_object_mut().unwrap().remove("plugins");
                    }
                }
            }
        } else {
            ensure!(
                v["plugins"].is_null() || v["plugins"].is_object(),
                "Invalid plugins in {}",
                path.display()
            );
            let plugin = &mut v["plugins"]["ClientTheme"];
            if plugin.is_null() {
                *plugin = json!({"color":c.t["background"].as_str().unwrap_or_default().trim_start_matches('#')});
            }
            ensure!(plugin.is_object(), "Invalid ClientTheme");
            plugin["enabled"] = json!(true);
        }
        Ok(())
    })
}

fn discord(c: &Context) -> Result<()> {
    let has_phoenix = c.local.join("Discord-PhoenixData").is_dir();
    if has_phoenix {
        println!("Discord Phoenix follows Windows with Appearance > Same as Device Theme");
    }
    let mut client = Client::new(&[
        "Discord.exe",
        "DiscordPTB.exe",
        "DiscordCanary.exe",
        "Vesktop.exe",
        "Equibop.exe",
    ]);
    let mut installed = false;
    let css = if c.restore {
        String::new()
    } else {
        discord_css(&c.t)?
    };
    for name in ["Vencord", "vesktop", "Equicord", "BetterDiscord"] {
        let dir = c.roaming.join(name);
        if !dir.is_dir() {
            continue;
        }
        installed = true;
        let better = name == "BetterDiscord";
        let themes = dir.join("themes");
        let suffix = if better { ".theme.css" } else { ".css" };
        if themes.is_dir() {
            for entry in fs::read_dir(&themes)? {
                let entry = entry?;
                let file = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if entry.file_type()?.is_file()
                    && (((file.starts_with("samarchy-") || file.starts_with("omarchy-"))
                        && file.ends_with(suffix))
                        || (c.restore
                            && (file == format!("samarchy{suffix}")
                                || file == format!("omarchy{suffix}"))))
                {
                    fs::remove_file(entry.path())?;
                }
            }
        }
        if !c.restore {
            write(themes.join(format!("samarchy{suffix}")), &css)?;
        }
        if better {
            betterdiscord_theme(c, &dir, &mut client)?;
        } else {
            vencord_theme(c, &dir, &mut client)?;
        }
    }
    if !installed && !has_phoenix && !c.restore {
        let stage = c.root.join("integrations/discord/generated/samarchy.css");
        write(&stage, css)?;
        println!(
            "Discord CSS staged at {}. Install Vencord (https://vencord.dev/download) or BetterDiscord (https://betterdiscord.app) and reapply.",
            stage.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(root: &Path) -> Context {
        Context {
            root: root.into(),
            home: root.join("home"),
            local: root.join("local"),
            roaming: root.join("roaming"),
            t: json!({"name":"demo","displayName":"Demo","background":"#ff0080","backgroundDark":"#100010",
                "foreground":"#fffffe","foregroundBright":"#ffffff","muted":"#000000","brightBlack":"#000000",
                "accent":"#00ffff","selectionBackground":"#acacac","selectionForeground":"#fffaaa",
                "windows":{"personalizeAppsLight":1},"extra":{"border":"#123456"}}),
            restore: false,
            test: true,
            preinstall: false,
            wallpaper: String::new(),
        }
    }

    #[test]
    fn ini_edit_only_touches_its_own_key() {
        let raw = "[A]\r\nx=1\r\n[B]\r\nTheme=other\r\n";
        let (old, set) = edit_ini(raw, "A", "Theme", Some("New"));
        assert_eq!(old, None);
        assert_eq!(set, "[A]\r\nTheme=New\r\nx=1\r\n[B]\r\nTheme=other\r\n");
        let (old, replaced) = edit_ini(&set, "A", "Theme", Some("Newer"));
        assert_eq!(old.as_deref(), Some("New"));
        assert_eq!(edit_ini(&replaced, "A", "Theme", None).1, raw);
        assert_eq!(edit_ini("x\r\n", "A", "k", None).1, "x\r\n");
        assert_eq!(
            edit_ini("x\r\n", "A", "k", Some("v")).1,
            "x\r\n\r\n[A]\r\nk=v\r\n"
        );
    }

    #[test]
    fn discord_switches_live_then_restores_only_its_settings() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = fixture(tmp.path());
        let dir = c.roaming.join("Vencord");
        let path = dir.join("settings/settings.json");
        let bd = c.roaming.join("BetterDiscord/data/stable/themes.json");
        let phoenix_file = c.local.join("Discord-PhoenixData/device_prefs.json");
        write(&phoenix_file, "unchanged")?;
        write(
            &path,
            r#"{"enabledThemes":["mine.css"],"plugins":{"ClientTheme":{"enabled":false,"other":12}}}"#,
        )?;
        write(&bd, r#"{"Other":true,"Samarchy old":true}"#)?;
        write(dir.join("themes/samarchy-old.css"), "obsolete")?;
        run(&c, "discord")?;
        let first = settings(&path)?;
        assert_eq!(first["enabledThemes"], json!(["mine.css", "samarchy.css"]));
        assert_eq!(first["plugins"]["ClientTheme"]["enabled"], true);
        assert!(!dir.join("themes/samarchy-old.css").exists());
        assert_eq!(settings(&bd)?, json!({"Other":true,"Samarchy":true}));
        let css = dir.join("themes/samarchy.css");
        assert!(read(&css)?.contains("--theme-h: 329.88"));
        assert!(read(&css)?.contains("--samarchy-muted: #000000"));
        c.t["background"] = json!("#000000");
        run(&c, "discord")?;
        assert_eq!(settings(&path)?, first);
        assert!(read(&css)?.contains("--theme-s: 0%"));
        let mut changed = first;
        changed["plugins"]["Other"] = json!(true);
        write(&path, serde_json::to_vec(&changed)?)?;
        c.restore = true;
        run(&c, "discord")?;
        assert_eq!(
            settings(&path)?,
            json!({"enabledThemes":["mine.css"],"plugins":{"ClientTheme":{"enabled":false,"other":12},"Other":true}})
        );
        assert_eq!(settings(&bd)?, json!({"Other":true}));
        assert!(!css.exists());
        assert_eq!(read(phoenix_file)?, "unchanged");
        assert!(phoenix(Path::new(r"C:\Discord\Phoenix-1.2\Discord.exe")));
        assert!(!phoenix(Path::new(r"C:\Discord\app-1.2\Discord.exe")));
        Ok(())
    }

    #[test]
    fn preinstall_only_stages_snippets_then_switches_and_restores() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = fixture(tmp.path());
        let vault = c.home.join("vault");
        let dir = vault.join(".obsidian");
        let appearance = dir.join("appearance.json");
        let app = dir.join("app.json");
        write(
            c.roaming.join("obsidian/obsidian.json"),
            serde_json::to_vec(&json!({"vaults":{"v":{"path":vault}}}))?,
        )?;
        write(
            c.root.join("templates/obsidian.css.tpl"),
            "body {color: {{ accent }};}",
        )?;
        let before = r#"{"enabledCssSnippets":["mine"],"baseTheme":"system"}"#;
        write(&appearance, before)?;
        write(&app, r#"{"baseTheme":"dark"}"#)?;
        c.preinstall = true;
        run(&c, "obsidian")?;
        assert_eq!(read(&appearance)?, before);
        assert!(original_json(&appearance)?.is_none());
        assert!(read(dir.join("snippets/samarchy-demo.css"))?.contains("#00ffff"));
        c.preinstall = false;
        run(&c, "obsidian")?;
        c.t["name"] = json!("other");
        run(&c, "obsidian")?;
        assert_eq!(
            settings(&appearance)?["enabledCssSnippets"],
            json!(["mine", "samarchy-other"])
        );
        assert_eq!(settings(&app)?["baseTheme"], "light");
        c.restore = true;
        run(&c, "obsidian")?;
        assert_eq!(
            settings(&appearance)?,
            serde_json::from_str::<Value>(before)?
        );
        assert_eq!(settings(&app)?["baseTheme"], "dark");
        Ok(())
    }

    #[test]
    fn qb_updates_only_preferences_and_keeps_unrelated_files() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = fixture(tmp.path());
        let dir = c.roaming.join("qBittorrent");
        let ini = dir.join("qBittorrent.ini");
        let theme = dir.join("samarchy-theme");
        let before = "[Other]\nGeneral\\UseCustomUITheme=false\n[Preferences]";
        write(&ini, before)?;
        run(&c, "qbittorrent")?;
        let after = read(&ini)?;
        assert!(after.starts_with(before));
        assert!(after.contains("General\\UseCustomUITheme=true"));
        assert_eq!(
            settings(&theme.join("config.json"))?["colors"]["Palette.Mid"],
            "#123456"
        );
        run(&c, "qbittorrent")?;
        assert_eq!(read(&ini)?, after);
        write(theme.join("mine"), "keep")?;
        c.restore = true;
        run(&c, "qbittorrent")?;
        assert_eq!(read(ini)?, before);
        assert!(!theme.join("config.json").exists());
        assert_eq!(read(theme.join("mine"))?, "keep");
        Ok(())
    }

    #[test]
    fn launchers_preserve_invalid_files_and_restore_original_themes() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = fixture(tmp.path());
        c.root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .into();
        let flow = c.roaming.join("FlowLauncher/Settings/Settings.json");
        let theme = c.roaming.join("FlowLauncher/Themes/Samarchy.xaml");
        let toys = c.local.join("Microsoft/PowerToys/settings.json");
        write(&flow, "[")?;
        write(&toys, " ")?;
        assert!(run(&c, "flow").is_err());
        run(&c, "powertoys")?;
        assert_eq!(read(&flow)?, "[");
        assert_eq!(read(&toys)?, " ");
        write(&flow, r#"{"Theme":"custom"}"#)?;
        let original = r#"{"theme":"dark", "startup":false}"#;
        write(&toys, original)?;
        for _ in 0..2 {
            run(&c, "flow")?;
            run(&c, "powertoys")?;
        }
        assert_eq!(settings(&flow)?["Theme"], "Samarchy");
        assert!(read(&theme)?.contains("Value=\"#ff0080\"") && !read(&theme)?.contains("{{"));
        assert_eq!(settings(&toys)?["theme"], "system");
        write(&flow, r#"{"Theme":"Samarchy","other":true}"#)?;
        c.restore = true;
        run(&c, "flow")?;
        run(&c, "powertoys")?;
        assert_eq!(settings(&flow)?, json!({"Theme":"custom","other":true}));
        assert!(!theme.exists());
        assert_eq!(read(toys)?, original);
        Ok(())
    }
}
