use crate::{Context, backup, original, read, write};
use anyhow::{Result, ensure};
use regex::{Captures, Regex};
use std::{
    collections::BTreeSet,
    env, fs, io,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
    ptr::null_mut,
    thread::sleep,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, Threading::*},
};
use winreg::{RegKey, enums::*};

pub fn run(c: &Context, key: &str) -> Result<()> {
    match key {
        "firefox" => mozilla(c, "Mozilla/Firefox", "Firefox"),
        "librewolf" => mozilla(c, "librewolf", "LibreWolf"),
        "waterfox" => mozilla(c, "Waterfox", "Waterfox"),
        "floorp" => mozilla(c, "Floorp", "Floorp"),
        "zen" => mozilla(c, "zen", "Zen Browser"),
        "thunderbird" => mozilla(c, "Thunderbird", "Thunderbird"),
        "omarchywm" => desktop(c),
        "rainmeter" => rainmeter(c),
        "spotify" => spotify(c),
        "browsers" | "chrome" | "chromium" | "edge" | "brave" => browsers(c, key),
        _ => anyhow::bail!("Unknown web integration {key}"),
    }
}

fn value<'a>(c: &'a Context, key: &str) -> &'a str {
    c.t[key].as_str().unwrap_or_default()
}

fn append(text: &mut String, block: &str) {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push_str("\r\n");
    }
    text.push_str(block);
    text.push_str("\r\n");
}

const ENABLE: &str = r#"user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);"#;

const CHROME_RULES: &str = r#"#navigator-toolbox, #zen-sidebar-top-buttons, #zen-tabs-wrapper, #sidebar-box, #sidebar-header, #sidebar-search-container { background: var(--samarchy-bg-dark) !important; color: var(--samarchy-fg) !important; }
#nav-bar, #PersonalToolbar, #TabsToolbar { background: var(--samarchy-bg) !important; color: var(--samarchy-fg) !important; border-color: var(--samarchy-selection) !important; }
.tabbrowser-tab[selected], .tabbrowser-tab[visuallyselected] { background: var(--samarchy-selection) !important; color: var(--samarchy-fg) !important; }
.tabbrowser-tab[selected] .tab-label, .tabbrowser-tab[visuallyselected] .tab-label, #zen-sidebar-top-buttons toolbarbutton:hover { color: var(--samarchy-accent) !important; }
#urlbar, #searchbar, .urlbar-input-container { background: var(--samarchy-bg-dark) !important; color: var(--samarchy-fg) !important; border-color: var(--samarchy-selection) !important; }
#unifiedToolbar, #spacesToolbar, #folderPane, #threadPane, #messengerBody { background: var(--samarchy-bg-dark) !important; color: var(--samarchy-fg) !important; }
#statuspanel-label { background: var(--samarchy-bg-dark) !important; color: var(--samarchy-fg) !important; border-color: var(--samarchy-accent) !important; }"#;

fn mozilla(c: &Context, dir: &str, label: &str) -> Result<()> {
    let root = c.roaming.join(dir);
    if !root.join("profiles.ini").is_file() {
        return Ok(());
    }
    let start = format!("/* >>> Samarchy Theme Picker Windows: {label} >>> */");
    let end = format!("/* <<< Samarchy Theme Picker Windows: {label} <<< */");
    // Blocks written before the rename say Omarchy.
    let ours = Regex::new(
        &format!(
            "(?s){}.*?{}\\r?\\n?",
            regex::escape(&start),
            regex::escape(&end)
        )
        .replace("Samarchy", "(?:Sam|Om)archy"),
    )?;
    for profile in mozilla_profiles(c, &root)? {
        let css = profile.join("chrome/userChrome.css");
        let prefs = profile.join("prefs.js");
        let old_css = if css.try_exists()? {
            read(&css)?
        } else {
            String::new()
        };
        let old_prefs = read(&prefs)?;
        let mut new_css = ours.replace_all(&old_css, "").into_owned();
        let new_prefs;
        if c.restore {
            if new_css != old_css
                && let Some(saved) = original(&css)?
            {
                new_css = without_added_newline(new_css, &saved);
            }
            new_prefs = match original(&prefs)? {
                Some(saved) => restored_prefs(&old_prefs, &saved)?,
                None => old_prefs.clone(),
            };
        } else {
            backup(&css)?;
            backup(&prefs)?;
            let block = format!("{start}\n{}\n{CHROME_RULES}\n{end}", chrome_colors(c));
            append(&mut new_css, &block.replace('\n', "\r\n"));
            new_prefs = with_pref(&old_prefs, ENABLE)?;
        }
        if new_css != old_css {
            write(css, new_css)?;
        }
        if new_prefs != old_prefs {
            write(prefs, new_prefs)?;
        }
        keep_stylesheets_on(c, &profile.join("user.js"))?;
    }
    Ok(())
}

/// An open browser saves over prefs.js when it closes, but only ever reads user.js.
fn keep_stylesheets_on(c: &Context, path: &Path) -> Result<()> {
    let ours = format!("{ENABLE} // Samarchy");
    let old = if path.try_exists()? {
        read(path)?
    } else {
        String::new()
    };
    let mut next = old.replace(&format!("{ours}\r\n"), "");
    if !c.restore {
        append(&mut next, &ours);
    }
    if next == old {
        return Ok(());
    }
    if next.is_empty() {
        fs::remove_file(path)?;
        return Ok(());
    }
    write(path, next)
}

fn mozilla_profiles(c: &Context, root: &Path) -> Result<BTreeSet<PathBuf>> {
    let mut profiles = BTreeSet::new();
    for line in read(root.join("profiles.ini"))?.lines() {
        let Some((key, path)) = line.split_once('=') else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("Path") || path.trim().is_empty() {
            continue;
        }
        let profile = root.join(path.trim());
        if !profile.join("prefs.js").is_file() {
            continue;
        }
        // A profile can live anywhere, so tests must stay inside their sandbox.
        if !c.test
            || profile
                .canonicalize()?
                .starts_with(c.roaming.canonicalize()?)
        {
            profiles.insert(profile);
        }
    }
    Ok(profiles)
}

fn chrome_colors(c: &Context) -> String {
    let variables = [
        ("bg", "background"),
        ("bg-dark", "backgroundDark"),
        ("fg", "foregroundBright"),
        ("accent", "accent"),
        ("selection", "selectionBackground"),
    ]
    .map(|(name, key)| format!("--samarchy-{name}: {};", value(c, key)));
    format!(":root {{ {} }}", variables.join(" "))
}

fn stylesheet_pref() -> Result<Regex> {
    Ok(Regex::new(
        r#"(?m)^[ \t]*user_pref\("toolkit\.legacyUserProfileCustomizations\.stylesheets",\s*[^;\r\n]+\);"#,
    )?)
}

fn with_pref(prefs: &str, line: &str) -> Result<String> {
    let pref = stylesheet_pref()?;
    if pref.is_match(prefs) {
        return Ok(pref.replace_all(prefs, regex::NoExpand(line)).into_owned());
    }
    let mut prefs = prefs.to_owned();
    append(&mut prefs, line);
    Ok(prefs)
}

fn restored_prefs(prefs: &str, saved: &str) -> Result<String> {
    let pref = stylesheet_pref()?;
    let restored = match pref.find(saved) {
        Some(line) => with_pref(prefs, line.as_str())?,
        None => Regex::new(&format!(r"{}\r?\n?", pref.as_str()))?
            .replace_all(prefs, "")
            .into_owned(),
    };
    Ok(without_added_newline(restored, saved))
}

/// Adding our block can end the last line of a file that had no final newline.
fn without_added_newline(text: String, saved: &str) -> String {
    if !saved.ends_with('\n') && text == format!("{saved}\r\n") {
        saved.to_owned()
    } else {
        text
    }
}

fn desktop(c: &Context) -> Result<()> {
    let dir = c.home.join(".glzr");
    let mut css = false;
    let mut yaml = false;
    for file in ["styles.css", "popup.css", "config.yaml"] {
        let config = file == "config.yaml";
        let path = dir
            // The tiling bar installs as zebar/omarchy; that folder name is the dependency's.
            .join(if config { "glazewm" } else { "zebar/omarchy" })
            .join(file);
        let saved = dir.join("samarchy-originals").join(file);
        let saved =
            if saved.try_exists()? || !dir.join("omarchy-originals").join(file).try_exists()? {
                saved
            } else {
                dir.join("omarchy-originals").join(file)
            };
        if !path.is_file() || (c.restore && !saved.try_exists()?) {
            continue;
        }
        let current = read(&path)?;
        let original = if c.restore {
            Some(read(&saved)?)
        } else {
            if !saved.try_exists()? {
                write(saved, &current)?;
            }
            None
        };
        let next = if config {
            borders(c, &current, original.as_deref())?
        } else {
            bar(c, &current, original.as_deref())?
        };
        if current != next {
            write(path, next)?;
            yaml |= config;
            css |= !config;
        }
    }
    if c.test || !(css || yaml) {
        return Ok(());
    }
    let cli = program_files().join("glzr.io/GlazeWM/cli/glazewm.exe");
    if cli.is_file() && running(Path::new("glazewm.exe"))? {
        if yaml {
            invoke(&cli, &["command", "wm-reload-config"])?;
        }
        if css {
            processes(Path::new("zebar.exe"), true)?;
            invoke(&cli, &["command", "shell-exec", "zebar"])?;
        }
    }
    Ok(())
}

fn bar(c: &Context, current: &str, original: Option<&str>) -> Result<String> {
    let var = Regex::new(r"(--([\w-]+):\s*)(#[\da-fA-F]{6})\b")?;
    let mut old = std::collections::HashMap::new();
    for m in var.captures_iter(original.unwrap_or_default()) {
        old.entry(m.get(2).unwrap().as_str())
            .or_insert(m.get(3).unwrap().as_str());
    }
    let mut next = var
        .replace_all(current, |m: &Captures| {
            let key = &m[2];
            let color = if original.is_some() {
                old.get(key).copied().unwrap_or("")
            } else {
                match key {
                    "line" => c.t["extra"]["border"].as_str().unwrap_or_default(),
                    _ => value(
                        c,
                        match key {
                            "bg" => "background",
                            "bg2" => "backgroundDark",
                            "fg" => "foreground",
                            "fg-hi" => "foregroundBright",
                            "dim" => "brightBlack",
                            "accent" => "accent",
                            "green" => "green",
                            "warn" => "yellow",
                            "crit" => "red",
                            _ => "",
                        },
                    ),
                }
            };
            if color.is_empty() {
                m[0].to_owned()
            } else {
                format!("{}{color}", &m[1])
            }
        })
        .into_owned();
    let tint = if let Some(src) = original {
        Regex::new(r"--hover:\s*rgb\(([\d ]+) /")?
            .captures(src)
            .map(|m| m[1].to_owned())
    } else {
        let rgb = u32::from_str_radix(value(c, "accent").trim_start_matches('#'), 16)?;
        Some(format!("{} {} {}", rgb >> 16, (rgb >> 8) & 255, rgb & 255))
    };
    if let Some(tint) = tint {
        next = Regex::new(r"rgb\(\d+ \d+ \d+ /")?
            .replace_all(&next, format!("rgb({tint} /"))
            .into_owned();
    }
    for (selector, key) in [
        (".ws.displayed:not(.focused)", "foregroundBright"),
        (".cal td.out", "black"),
        (".cal td.we", "brightMagenta"),
    ] {
        let rx = Regex::new(&format!(
            r"({}\s*\{{\s*color:\s*)(#[\da-fA-F]{{6}})\b",
            regex::escape(selector)
        ))?;
        let color = match original {
            Some(src) => rx
                .captures(src)
                .and_then(|m| m.get(2))
                .map_or("", |m| m.as_str()),
            None => value(c, key),
        };
        if !color.is_empty() {
            next = rx
                .replace_all(&next, |m: &Captures| format!("{}{color}", &m[1]))
                .into_owned();
        }
    }
    Ok(next)
}

fn borders(c: &Context, current: &str, original: Option<&str>) -> Result<String> {
    let color = Regex::new(r#"^color:\s*['"]?(#[a-fA-F0-9]{6})\b"#)?;
    let scan = |text: &str| {
        let mut ranges = [None, None];
        let mut group = None;
        let mut border = None;
        let mut offset = 0;
        for line in text.split_inclusive('\n') {
            let start = offset;
            offset += line.len();
            let content = line.trim_start();
            if content.is_empty() || content.starts_with('#') {
                continue;
            }
            let indent = line.len() - content.len();
            let name = content.split('#').next().unwrap().trim_end();
            if group.is_some_and(|(_, depth)| indent <= depth) {
                group = None;
                border = None;
            }
            if border.is_some_and(|depth| indent <= depth) {
                border = None;
            }
            if name == "focused_window:" || name == "other_windows:" {
                group = Some((usize::from(name == "other_windows:"), indent));
                border = None;
            } else if name == "border:" {
                border = Some(indent);
            } else if let (Some((i, _)), Some(_), Some(m)) =
                (group, border, color.captures(content))
            {
                let pos = start + indent + m.get(1).unwrap().start();
                ranges[i] = Some(pos..pos + 7);
            }
        }
        ranges
    };
    let saved = scan(original.unwrap_or_default());
    let mut next = current.to_owned();
    for (i, range) in scan(current).into_iter().enumerate() {
        let Some(range) = range else { continue };
        let (extra, fallback) = [("activeBorder", "accent"), ("gutter", "brightBlack")][i];
        let hex = match original {
            Some(src) => saved[i].clone().map_or("", |r| &src[r]),
            None => c.t["extra"][extra]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(value(c, fallback)),
        };
        if !hex.is_empty() {
            ensure!(
                hex.len() == 7
                    && hex.starts_with('#')
                    && hex[1..].bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid border color"
            );
            next.replace_range(range, hex);
        }
    }
    Ok(next)
}

fn program_files() -> PathBuf {
    env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
}
fn on_path(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(name))
        .find(|p| p.is_file())
}
fn command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}
fn invoke(exe: &Path, args: &[&str]) -> Result<String> {
    let output = command(exe).args(args).output()?;
    ensure!(
        output.status.success(),
        "{} {} failed: {}",
        exe.display(),
        args[0],
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim_end().to_owned())
}

fn skin(c: &Context) -> Vec<u8> {
    let hex = |key| value(c, key).trim_start_matches('#');
    let ini = format!(
        "; created by Samarchy for Windows - {}: clock + date + accent bar
[Rainmeter]
Update=1000
AccurateText=1
[Variables]
Accent={}
Fg={}
FgBright={}
[MeasureTime]
Measure=Time
Format=%H:%M
[MeasureDate]
Measure=Time
Format=%A, %d %B
[Bar]
Meter=Shape
Shape=Rectangle 0,0,200,4,2 | Fill Color #Accent# | StrokeWidth 0
[Clock]
Meter=String
MeasureName=MeasureTime
X=0
Y=8
FontFace=JetBrainsMono Nerd Font
FontColor=#FgBright#
FontSize=42
FontWeight=600
AntiAlias=1
Text=%1
[Date]
Meter=String
MeasureName=MeasureDate
X=0
Y=0R
FontFace=JetBrainsMono Nerd Font
FontColor=#Fg#
FontSize=13
AntiAlias=1
Text=%1
",
        value(c, "displayName"),
        hex("accent"),
        hex("foreground"),
        hex("foregroundBright")
    );
    std::iter::once(0xfeff)
        .chain(ini.replace('\n', "\r\n").encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect()
}

// Rainmeter records its skin folder, which can be anywhere.
fn skin_path(ini: &[u8]) -> Option<PathBuf> {
    let text = if ini.starts_with(&[0xff, 0xfe]) {
        let units: Vec<_> = ini[2..]
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(ini).into_owned()
    };
    text.lines()
        .find_map(|l| l.trim().strip_prefix("SkinPath="))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn rainmeter(c: &Context) -> Result<()> {
    let skins = match fs::read(c.roaming.join("Rainmeter/Rainmeter.ini")) {
        Ok(ini) => skin_path(&ini),
        Err(_) => None,
    };
    let skins = match skins {
        Some(dir) => dir,
        None => crate::documents(c)?.join("Rainmeter/Skins"),
    };
    let path = skins.join("Samarchy/Samarchy.ini");
    let exe = program_files().join("Rainmeter/Rainmeter.exe");
    let exe = if c.test || exe.is_file() {
        exe
    } else if let Some(p) = on_path("Rainmeter.exe") {
        p
    } else {
        return Ok(());
    };
    if c.restore {
        if !c.test && running(&exe)? {
            invoke(&exe, &["!DeactivateConfig", "Samarchy"])?;
            // Pre-rebrand skin folder; best effort.
            let _ = invoke(&exe, &["!DeactivateConfig", "Omarchy"]);
        }
        return Ok(());
    }
    let ini = skin(c);
    let new = !path.try_exists()?;
    if !new && fs::read(&path)? == ini {
        return Ok(());
    }
    write(path, ini)?;
    // A theme swap must not open Rainmeter or bring back a clock the user closed.
    if c.test || !running(&exe)? {
        return Ok(());
    }
    if !new {
        invoke(&exe, &["!Refresh", "Samarchy"])?;
        return Ok(());
    }
    if skins.join("Omarchy/Omarchy.ini").is_file() {
        // Stop the pre-rebrand skin so two clocks do not show at once.
        let _ = invoke(&exe, &["!DeactivateConfig", "Omarchy"]);
    }
    invoke(&exe, &["!RefreshApp"])?;
    sleep(Duration::from_millis(500));
    invoke(&exe, &["!ActivateConfig", "Samarchy", "Samarchy.ini"])?;
    Ok(())
}

fn scheme(c: &Context) -> String {
    let mut text = String::from("[samarchy]\r\n");
    for (name, key) in [
        ("text", "foregroundBright"),
        ("subtext", "muted"),
        ("main", "background"),
        ("sidebar", "backgroundDark"),
        ("player", "backgroundDark"),
        ("card", "black"),
        ("shadow", "backgroundDark"),
        ("selected-row", "foreground"),
        ("button", "accent"),
        ("button-active", "accent"),
        ("button-disabled", "brightBlack"),
        ("tab-active", "selectionBackground"),
        ("notification", "accent"),
        ("notification-error", "red"),
        ("misc", "brightBlack"),
    ] {
        let color = value(c, key).trim_start_matches('#');
        text.push_str(&format!("{name} = {color}\r\n"));
    }
    text
}

fn spotify(c: &Context) -> Result<()> {
    if c.test {
        return Ok(());
    }
    let Some(exe) = on_path("spicetify.exe") else {
        return Ok(());
    };
    let output = invoke(&exe, &["path", "userdata"])?;
    let base = Path::new(output.lines().next().unwrap_or_default());
    ensure!(base.is_absolute(), "Invalid Spicetify userdata directory");
    let dir = base.join("Themes/Samarchy");
    let previous = dir.join("previous.txt");
    // The pre-rebrand theme kept the user's old setting in Themes/Omarchy.
    let legacy_previous = base.join("Themes/Omarchy/previous.txt");
    if !previous.try_exists()? && legacy_previous.try_exists()? {
        write(&previous, fs::read(&legacy_previous)?)?;
    }
    if c.restore {
        if !previous.try_exists()? {
            return Ok(());
        }
        let was = read(&previous)?;
        let mut lines = was.lines();
        invoke(
            &exe,
            &[
                "config",
                "current_theme",
                lines.next().unwrap_or_default(),
                "color_scheme",
                lines.next().unwrap_or_default(),
            ],
        )?;
    } else {
        let theme = invoke(&exe, &["config", "current_theme"])?;
        let color = invoke(&exe, &["config", "color_scheme"])?;
        if !previous.try_exists()? {
            write(&previous, format!("{theme}\r\n{color}\r\n"))?;
        }
        let path = dir.join("color.ini");
        let css = dir.join("user.css");
        let ini = scheme(c);
        let same = path.try_exists()? && read(&path)?.trim() == ini.trim();
        if !same {
            write(path, ini)?;
        }
        if !css.try_exists()? {
            write(css, "")?;
        } else if same && theme == "Samarchy" && color == "samarchy" {
            return Ok(());
        }
        invoke(
            &exe,
            &[
                "config",
                "current_theme",
                "Samarchy",
                "color_scheme",
                "samarchy",
            ],
        )?;
    }
    command(&exe).arg("apply").spawn()?;
    if c.restore {
        fs::remove_file(previous)?;
    }
    Ok(())
}

fn running(path: &Path) -> Result<bool> {
    Ok(!processes(path, false)?.is_empty())
}

/// An open program.
pub struct Running {
    pub id: u32,
    pub exe: PathBuf,
    pub started: FILETIME,
    parent: u32,
}

/// Browsers run as many processes. These are the ones that opened the others.
pub fn main_processes(path: &Path) -> Result<Vec<Running>> {
    let all = processes(path, false)?;
    let ids: Vec<_> = all.iter().map(|p| p.id).collect();
    Ok(all
        .into_iter()
        .filter(|p| !ids.contains(&p.parent))
        .collect())
}

fn processes(path: &Path, stop: bool) -> Result<Vec<Running>> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    let name = path.file_name().unwrap().to_string_lossy();
    // Windows reports backslashes only; a joined "Rainmeter/Rainmeter.exe" would never match.
    let wanted = path.to_string_lossy().replace('/', r"\");
    let mut found = vec![];
    unsafe {
        let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error().into());
        }
        let snapshot = OwnedHandle::from_raw_handle(raw);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snapshot.as_raw_handle(), &mut entry);
        while ok != 0 {
            let len = entry
                .szExeFile
                .iter()
                .position(|&v| v == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(&name) {
                let access = PROCESS_QUERY_LIMITED_INFORMATION
                    | if stop {
                        PROCESS_TERMINATE | PROCESS_SYNCHRONIZE
                    } else {
                        0
                    };
                let handle = OpenProcess(access, 0, entry.th32ProcessID);
                if !handle.is_null() {
                    let process = OwnedHandle::from_raw_handle(handle);
                    let mut buf = vec![0u16; 32768];
                    let mut n = buf.len() as u32;
                    if QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut n) != 0 {
                        let full = String::from_utf16_lossy(&buf[..n as usize]);
                        let actual = Path::new(&full);
                        if path.is_absolute() && full.eq_ignore_ascii_case(&wanted)
                            || !path.is_absolute()
                                && actual.file_name().is_some_and(|s| {
                                    s.to_string_lossy().eq_ignore_ascii_case(&name)
                                })
                        {
                            let [mut started, mut a, mut b, mut c] = [FILETIME::default(); 4];
                            GetProcessTimes(handle, &mut started, &mut a, &mut b, &mut c);
                            ensure!(
                                !stop
                                    || TerminateProcess(process.as_raw_handle(), 0) != 0
                                        && WaitForSingleObject(handle, 3000) == WAIT_OBJECT_0,
                                "Could not stop {name}"
                            );
                            found.push(Running {
                                id: entry.th32ProcessID,
                                exe: actual.to_owned(),
                                started,
                                parent: entry.th32ParentProcessID,
                            });
                        }
                    }
                }
            }
            ok = Process32NextW(snapshot.as_raw_handle(), &mut entry);
        }
    }
    Ok(found)
}

const BROWSERS: [(&str, &str, &str); 4] = [
    (
        "chrome",
        r"SOFTWARE\Policies\Google\Chrome",
        r"Google\Chrome\Application\chrome.exe",
    ),
    (
        "chromium",
        r"SOFTWARE\Policies\Chromium",
        r"Chromium\Application\chrome.exe",
    ),
    (
        "edge",
        r"SOFTWARE\Policies\Microsoft\Edge",
        r"Microsoft\Edge\Application\msedge.exe",
    ),
    (
        "brave",
        r"SOFTWARE\Policies\BraveSoftware\Brave",
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
    ),
];

fn browser_color(c: &Context) -> Result<String> {
    let file = c
        .root
        .join("themes")
        .join(value(c, "name"))
        .join("chromium.theme");
    if file.is_file() {
        let rgb = read(file)?
            .split(',')
            .map(|s| s.trim().parse::<u8>())
            .collect::<std::result::Result<Vec<_>, _>>();
        if let Ok(rgb) = rgb
            && let [r, g, b] = rgb.as_slice()
        {
            return Ok(format!("#{r:02x}{g:02x}{b:02x}"));
        }
    }
    Ok(value(c, "background").to_owned())
}

fn browsers(c: &Context, key: &str) -> Result<()> {
    if c.test {
        return Ok(());
    }
    let color = if c.restore {
        String::new()
    } else {
        browser_color(c)?
    };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for (app, path, rel) in BROWSERS {
        if key != "browsers" && key != app {
            continue;
        }
        // Edge ignores these policies and follows Windows, so only take ours out.
        let clear = c.restore || app == "edge";
        let exe = browser_exe(app, rel, &c.local);
        let existing = match hkcu.open_subkey_with_flags(path, KEY_QUERY_VALUE) {
            Ok(k) => Some(k),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        if existing.is_none() && (clear || exe.is_none()) {
            continue;
        }
        // Up to 3.1.4 Samarchy also set BrowserColorScheme. Chrome lists it as an unknown policy.
        let values = [
            (COLOR, (!clear).then_some(color.as_str())),
            ("BrowserColorScheme", None),
        ];
        let had = |name| existing.as_ref()?.get_value::<String, _>(name).ok();
        let old = had(COLOR);
        if existing.as_ref().is_some_and(|k| {
            values.iter().all(|(name, want)| match want {
                Some(v) => had(name).is_some_and(|old| old.eq_ignore_ascii_case(v)),
                None => k
                    .get_raw_value(name)
                    .is_err_and(|e| e.kind() == io::ErrorKind::NotFound),
            })
        }) {
            continue;
        }
        let open = || match hkcu.open_subkey_with_flags(path, KEY_SET_VALUE) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => hkcu
                .create_subkey_with_flags(path, KEY_SET_VALUE)
                .map(|p| p.0),
            other => other,
        };
        let policy = match open() {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                request_access(app)?;
                open()?
            }
            other => other?,
        };
        for (name, v) in values {
            if let Some(v) = v {
                policy.set_value(name, &v)?;
            } else if let Err(e) = policy.delete_value(name)
                && e.kind() != io::ErrorKind::NotFound
            {
                return Err(e.into());
            }
        }
        let open = match exe {
            Some(exe) if running(&exe)? => Some(exe),
            _ => None,
        };
        let state = browser_state(rel, &c.local);
        let wrong = open.is_some() && !clear && differs(&old.unwrap_or_default(), &color);
        crate::check::shows(
            &state,
            shown(&state).filter(|now| wrong && now.split(' ').any(|now| differs(now, &color))),
        );
        if let Some(exe) = open {
            repaint(&exe)?;
        }
    }
    Ok(())
}

const COLOR: &str = "BrowserThemeColor";

pub fn chromium_exe(key: &str) -> Option<PathBuf> {
    let (app, _, rel) = BROWSERS.iter().find(|b| b.0 == key)?;
    let local = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    browser_exe(app, rel, &local.unwrap_or_default())
}

fn browser_exe(app: &str, rel: &str, local: &Path) -> Option<PathBuf> {
    let pf = program_files();
    let x86 = env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_else(|| pf.clone());
    let dirs: &[&Path] = match app {
        "edge" => &[&x86, &pf],
        "chromium" => &[local, &pf],
        "chrome" => &[&pf, &x86, local],
        _ => &[&pf, local],
    };
    dirs.iter().map(|d| d.join(rel)).find(|p| p.is_file())
}

fn repaint(exe: &Path) -> Result<()> {
    command(exe)
        .args(["--refresh-platform-policy", "--no-startup-window"])
        .spawn()?;
    Ok(())
}

/// Where a browser keeps the color its open windows have now.
fn browser_state(rel: &str, local: &Path) -> PathBuf {
    let folder = rel.split(r"\Application").next().unwrap();
    local.join(folder).join(r"User Data\Local State")
}

/// The colors of the profiles in use, or nothing if the browser never saved any.
fn shown(state: &Path) -> Option<String> {
    let state: serde_json::Value = serde_json::from_str(&read(state).ok()?).ok()?;
    let used = state["profile"]["last_active_profiles"].as_array()?;
    let colors: Vec<_> = used
        .iter()
        .filter_map(|name| {
            state["profile"]["info_cache"][name.as_str()?]["profile_highlight_color"].as_i64()
        })
        .map(|color| format!("{:06x}", color & 0xffffff))
        .collect();
    (!colors.is_empty()).then(|| colors.join(" "))
}

/// Browsers turn very light or dark colors into the same one, so only a clear change can be seen.
fn differs(a: &str, b: &str) -> bool {
    let rgb = |s: &str| u32::from_str_radix(s.trim_start_matches('#'), 16).map(u32::to_be_bytes);
    match (rgb(a), rgb(b)) {
        (Ok(a), Ok(b)) => a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > 32),
        _ => true,
    }
}

/// Whether an open browser still has the color from before the change. Asks it to repaint again.
pub fn still_shows(key: &str, state: &Path, before: &str, changed: i64) -> bool {
    // One opened after the change started with the new color.
    let open = chromium_exe(key).filter(|exe| crate::reopen::open_since(exe, changed));
    let Some(exe) = open else { return false };
    if !kept_color(state, before, changed) {
        return false;
    }
    let _ = repaint(&exe);
    true
}

/// A file from before the change says nothing about the windows that are open now.
fn kept_color(state: &Path, before: &str, changed: i64) -> bool {
    let saved = fs::metadata(state)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    saved.is_some_and(|t| t.as_secs() as i64 > changed)
        && shown(state).is_some_and(|now| now == before)
}

use std::sync::atomic::{AtomicBool, Ordering};

// Without the startup hook, relaunching the executable would start another tray.
static SETUP_REGISTERED: AtomicBool = AtomicBool::new(false);

pub(crate) fn request_access(app: &str) -> Result<()> {
    ensure!(
        SETUP_REGISTERED.load(Ordering::Relaxed),
        "This needs admin. Call web::admin_setup(&args) before CLI dispatch."
    );
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    let exe: Vec<_> = env::current_exe()?
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let args: Vec<_> = format!("--admin-setup {app} {}\0", std::process::id())
        .encode_utf16()
        .collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: windows_sys::core::w!("runas"),
        lpFile: exe.as_ptr(),
        lpParameters: args.as_ptr(),
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        ensure!(!info.hProcess.is_null(), "Could not ask for admin");
        let result = WaitForSingleObject(info.hProcess, INFINITE);
        CloseHandle(info.hProcess);
        ensure!(result == WAIT_OBJECT_0, "Admin setup failed");
    }
    Ok(())
}

// Call before normal CLI dispatch. Never accept an arbitrary registry path.
pub fn admin_setup(args: &[String]) -> Result<bool> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Security::{Authorization::*, *};
    if args.first().is_none_or(|s| s != "--admin-setup") {
        SETUP_REGISTERED.store(true, Ordering::Relaxed);
        return Ok(false);
    }
    ensure!(
        args.len() == 3 && env::var_os("SAMARCHY_TEST").is_none(),
        "Invalid admin setup"
    );
    if let "icons-on" | "icons-off" = args[1].as_str() {
        crate::desktop::set_folder_icon(args[1] == "icons-on")?;
        return Ok(true);
    }
    let (_, path, _) = BROWSERS
        .into_iter()
        .find(|(app, _, _)| *app == args[1])
        .ok_or_else(|| anyhow::anyhow!("Unknown browser"))?;
    let pid = args[2].parse()?;
    unsafe {
        // Read the invoking user's SID even if UAC used a different administrator.
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let process = OwnedHandle::from_raw_handle(handle);
        let mut token = null_mut();
        if OpenProcessToken(process.as_raw_handle(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut buf = [0usize; 64];
        let mut len = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buf.as_mut_ptr().cast(),
            std::mem::size_of_val(&buf) as u32,
            &mut len,
        ) == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let mut p = null_mut();
        if ConvertSidToStringSidW(sid, &mut p) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        let user = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        LocalFree(p.cast());
        let (key, _) = RegKey::predef(HKEY_USERS)
            .create_subkey_with_flags(format!(r"{user}\{path}"), KEY_ALL_ACCESS)?;
        let handle = key.raw_handle() as HANDLE;
        let mut old = null_mut();
        let mut descriptor = null_mut();
        let status = GetSecurityInfo(
            handle,
            SE_REGISTRY_KEY,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut old,
            null_mut(),
            &mut descriptor,
        );
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as i32).into());
        }
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: KEY_QUERY_VALUE | KEY_SET_VALUE,
            grfAccessMode: GRANT_ACCESS,
            Trustee: TRUSTEE_W {
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_USER,
                ptstrName: sid.cast(),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut acl = null_mut();
        let mut result = SetEntriesInAclW(1, &entry, old, &mut acl);
        if result == 0 {
            result = SetSecurityInfo(
                handle,
                SE_REGISTRY_KEY,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                acl,
                null_mut(),
            );
            LocalFree(acl.cast());
        }
        LocalFree(descriptor);
        if result != 0 {
            return Err(io::Error::from_raw_os_error(result as i32).into());
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(root: &Path) -> Context {
        Context {
            root: root.into(),
            home: root.into(),
            local: root.join("Local"),
            roaming: root.join("AppData"),
            t: serde_json::json!({"name":"sample","displayName":"Café","accent":"#0102fe","background":"#000000",
                "backgroundDark":"#101010","foreground":"#aaaaaa","foregroundBright":"#ffffff","muted":"#888888",
                "selectionBackground":"#ab1234","brightBlack":"#333333","black":"#121212","extra":{"gutter":"#444444"}}),
            restore: false,
            test: true,
            preinstall: false,
            wallpaper: String::new(),
        }
    }

    #[test]
    fn profiles_preserve_edits_and_restore_preferences() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = fixture(tmp.path());
        for (key, dir) in [
            ("firefox", "Mozilla/Firefox"),
            ("zen", "zen"),
            ("thunderbird", "Thunderbird"),
        ] {
            let root = c.roaming.join(dir);
            let css = root.join("Profiles/a/chrome/userChrome.css");
            let prefs = root.join("Profiles/a/prefs.js");
            let second = root.join("Profiles/b/prefs.js");
            let user = root.join("Profiles/a/user.js");
            let new_user = root.join("Profiles/b/user.js");
            let old = ENABLE.replace("true", "false");
            write(
                root.join("profiles.ini"),
                format!(
                    "IsRelative=1\nPath=Profiles/a\nPath=Profiles/a\nPath={}\nPath=missing\n",
                    second.parent().unwrap().display()
                ),
            )?;
            write(&prefs, &old)?;
            write(&css, "/* mine */")?;
            write(&second, "// original")?;
            write(&user, format!("{old}\n"))?;
            c.restore = false;
            run(&c, key)?;
            let first = read(&css)?;
            run(&c, key)?;
            assert_eq!(first, read(&css)?);
            assert_eq!(first.matches("/* >>>").count(), 1);
            assert!(first.contains("--samarchy-accent: #0102fe"));
            assert_eq!(read(&prefs)?, ENABLE);
            assert!(read(&second)?.contains(ENABLE));
            // Firefox goes by the last line, so ours has to follow the user's own.
            assert_eq!(read(&user)?, format!("{old}\n{ENABLE} // Samarchy\r\n"));
            assert!(new_user.is_file());
            write(&css, format!("{first}/* later */"))?;
            write(&prefs, format!("{ENABLE}\n// later"))?;
            c.restore = true;
            run(&c, key)?;
            assert_eq!(read(css)?, "/* mine */\r\n/* later */");
            assert_eq!(read(prefs)?, format!("{old}\n// later"));
            assert_eq!(read(second)?, "// original");
            assert_eq!(read(user)?, format!("{old}\n"));
            assert!(!new_user.exists());
            assert!(!root.join("missing").exists());
        }
        Ok(())
    }

    #[test]
    fn all_desktop_palettes_and_restore() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = fixture(tmp.path());
        let dir = c.home.join(".glzr");
        let bar = dir.join("zebar/omarchy");
        let yaml = dir.join("glazewm/config.yaml");
        let original = "focused_window:\n  border:\n    color: '#112233'\nother_windows:\n  border:\n    color: \"#445566\"\nuntouched:\n  color: '#123456'\n";
        write(&yaml, original)?;
        let keys = [
            ("bg", "background"),
            ("bg2", "backgroundDark"),
            ("fg", "foreground"),
            ("fg-hi", "foregroundBright"),
            ("line", "border"),
            ("dim", "brightBlack"),
            ("accent", "accent"),
            ("green", "green"),
            ("warn", "yellow"),
            ("crit", "red"),
        ];
        let css = keys
            .iter()
            .map(|(k, _)| format!("--{k}: #112233; "))
            .collect::<String>();
        let paths = [bar.join("styles.css"), bar.join("popup.css")];
        for p in &paths {
            write(p, &css)?
        }
        for theme in crate::themes(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())? {
            c.t = theme;
            run(&c, "omarchywm")?;
            for p in &paths {
                let output = read(p)?;
                for (k, v) in keys {
                    let expected = if v == "border" {
                        &c.t["extra"][v]
                    } else {
                        &c.t[v]
                    };
                    assert!(
                        output.contains(&format!("--{k}: {};", expected.as_str().unwrap())),
                        "{} {k}",
                        c.t["name"]
                    );
                }
            }
            let active = c.t["extra"]["activeBorder"]
                .as_str()
                .unwrap_or(value(&c, "accent"));
            assert_eq!(
                read(&yaml)?,
                original
                    .replace("#112233", active)
                    .replace("#445566", c.t["extra"]["gutter"].as_str().unwrap())
            );
        }
        c.restore = true;
        run(&c, "omarchywm")?;
        assert_eq!(read(yaml)?, original);
        for p in paths {
            assert_eq!(read(p)?, css)
        }
        Ok(())
    }

    #[test]
    fn desktop_restores_colors_without_reverting_layout() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut c = fixture(tmp.path());
        let dir = c.home.join(".glzr");
        let css = dir.join("zebar/omarchy/styles.css");
        let yaml = dir.join("glazewm/config.yaml");
        let bar = ":root { --bg: #123456; --hover: rgb(5 6 7 / 18%); --unknown: #abcdef; }\n.cal td.out { color: #cccccc; }";
        let config = "focused_window:\r\n  border:\r\n    color: '#112233'\r\n  shadow:\r\n    color: '#123456'\r\nother_windows:\r\n  border:\r\n    color: \"#445566\"";
        write(&css, bar)?;
        write(&yaml, config)?;
        run(&c, "omarchywm")?;
        assert_eq!(
            read(&yaml)?,
            config
                .replace("#112233", "#0102fe")
                .replace("#445566", "#444444")
        );
        let applied = read(&css)?;
        assert!(applied.contains("rgb(1 2 254 /") && applied.contains("color: #121212"));
        write(&css, format!("{applied}\n/* later */"))?;
        c.t["accent"] = serde_json::json!("#ffffff");
        run(&c, "omarchywm")?;
        c.restore = true;
        run(&c, "omarchywm")?;
        assert_eq!(read(css)?, format!("{bar}\n/* later */"));
        assert_eq!(read(yaml)?, config);
        Ok(())
    }

    #[test]
    fn bundled_browser_colors_are_valid_for_chrome_and_edge() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let tmp = tempfile::tempdir()?;
        let mut c = fixture(tmp.path());
        c.root = root.into();
        for t in crate::themes(root)? {
            c.t = t;
            let color = browser_color(&c)?;
            assert_eq!(color.len(), 7);
            assert!(color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit()));
        }
        for key in ["chrome", "edge"] {
            assert!(
                BROWSERS
                    .iter()
                    .any(|(app, path, _)| *app == key && path.to_lowercase().ends_with(key))
            );
        }
        Ok(())
    }

    #[test]
    fn sees_when_an_open_browser_kept_its_color() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = browser_state(BROWSERS[0].2, tmp.path());
        assert!(file.ends_with(r"Google\Chrome\User Data\Local State"));
        let save = |color: i64| {
            let cache = serde_json::json!({"Default":{"profile_highlight_color":color},"Old":{"profile_highlight_color":1}});
            write(&file, serde_json::json!({"profile":{"last_active_profiles":["Default"],"info_cache":cache}}).to_string())
        };
        assert_eq!(shown(&file), None);
        // Chrome saves it as a signed number with the alpha in front.
        save(0xff1a1b26u32 as i32 as i64)?;
        let before = shown(&file).unwrap();
        assert_eq!(before, "1a1b26");
        assert!(kept_color(&file, &before, 0));
        // Not saved since the change, so nothing is known yet.
        assert!(!kept_color(&file, &before, i64::MAX));
        save(0xffdfdfdfu32 as i32 as i64)?;
        assert!(!kept_color(&file, &before, 0));
        assert!(differs("#1a1b26", "#ffffff") && differs("", "#000000"));
        assert!(!differs("#000000", "#0D1117"));
        assert!(!still_shows("terminal", &file, "dfdfdf", 0));
        Ok(())
    }
    #[test]
    fn browser_rgb_override_rejects_invalid_channels() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let c = fixture(tmp.path());
        let file = c.root.join("themes/sample/chromium.theme");
        write(&file, " 1, 15, 255\r\n")?;
        assert_eq!(browser_color(&c)?, "#010fff");
        for invalid in ["0,1", "0,0,256", "0,0,0,1"] {
            write(&file, invalid)?;
            assert_eq!(browser_color(&c)?, "#000000");
        }
        run(&c, "browsers")
    }

    #[test]
    fn running_accepts_forward_slashes() -> Result<()> {
        let exe = env::current_exe()?;
        assert!(running(Path::new(
            &exe.to_string_lossy().replace('\\', "/")
        ))?);
        assert!(!running(
            &exe.with_file_name("elsewhere")
                .join(exe.file_name().unwrap())
        )?);
        Ok(())
    }

    #[test]
    fn native_skin_encoding_and_spicetify_colors() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let c = fixture(tmp.path());
        run(&c, "rainmeter")?;
        let bytes = fs::read(
            c.home
                .join("Documents/Rainmeter/Skins/Samarchy/Samarchy.ini"),
        )?;
        assert_eq!(&bytes[..2], &[255, 254]);
        let ini = String::from_utf16(
            &bytes[2..]
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .collect::<Vec<_>>(),
        )?;
        assert!(ini.contains("Café") && ini.contains("Accent=0102fe\r\n"));
        let custom: Vec<_> = "\u{feff}[Rainmeter]\r\nSkinPath=D:\\Skins\\\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(skin_path(&custom), Some(r"D:\Skins".into()));
        assert_eq!(skin_path(b"[Rainmeter]\r\nSkinPath=Skins\r\n"), None);
        let colors = scheme(&c);
        assert!(
            colors.contains("subtext = 888888\r\n")
                && colors.contains("button-active = 0102fe\r\n")
        );
        run(&c, "spotify")
    }
}
