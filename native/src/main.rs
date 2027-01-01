#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use anyhow::{Context as _, Result, ensure};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};
mod palette;
use palette::{render, themes};
mod assistants;
mod check;
mod clients;
mod community;
mod custom;
mod daily;
mod desktop;
mod editors;
mod history;
mod market;
mod notepad;
mod picker;
mod reopen;
mod setup;
mod shell;
mod splash;
mod tray;
mod updates;
mod web;

pub struct Context {
    pub root: PathBuf,
    pub home: PathBuf,
    pub local: PathBuf,
    pub roaming: PathBuf,
    pub t: Value,
    pub restore: bool,
    pub test: bool,
    pub preinstall: bool,
    pub wallpaper: String,
}
fn data_dir() -> PathBuf {
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap()).join("Samarchy");
    // One-time move from the pre-rebrand folder, so picker choices carry over.
    let old = dir.with_file_name("OmarchyThemeSystem");
    if !dir.exists() && old.is_dir() {
        let _ = fs::rename(&old, &dir);
    }
    dir
}
// Asks Windows, because OneDrive and users move Documents and Pictures.
fn known_folder(csidl: u32) -> Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut buf = [0; 260];
    let hr = unsafe {
        windows_sys::Win32::UI::Shell::SHGetFolderPathW(
            std::ptr::null_mut(),
            csidl as i32,
            std::ptr::null_mut(),
            0,
            buf.as_mut_ptr(),
        )
    };
    ensure!(
        hr == 0 && buf[0] != 0,
        "Cannot locate folder {csidl} ({hr:#x})"
    );
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Ok(std::ffi::OsString::from_wide(&buf[..end]).into())
}
fn documents(c: &Context) -> Result<PathBuf> {
    if c.test {
        return Ok(c.home.join("Documents"));
    }
    known_folder(windows_sys::Win32::UI::Shell::CSIDL_PERSONAL)
}
fn read(path: impl AsRef<Path>) -> Result<String> {
    Ok(fs::read_to_string(path.as_ref())
        .with_context(|| path.as_ref().display().to_string())?
        .trim_start_matches('\u{feff}')
        .to_owned())
}
fn prefs(path: impl AsRef<Path>) -> Result<Value> {
    let path = path.as_ref();
    if !path.try_exists()? {
        return Ok(json!({}));
    }
    let v: Value =
        serde_json::from_str(&read(path)?).with_context(|| format!("Check {}", path.display()))?;
    ensure!(v.is_object(), "Expected JSON object in {}", path.display());
    Ok(v)
}
fn write(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
    let path = path.as_ref();
    let dir = path.parent().context("Missing parent")?;
    check::wrote(path, data.as_ref());
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(data.as_ref())?;
    tmp.persist(path)
        .with_context(|| path.display().to_string())?;
    Ok(())
}
fn bak(p: &Path) -> PathBuf {
    let mut b = p.as_os_str().to_owned();
    b.push(".bak-samarchy");
    b.into()
}
fn old_bak(p: &Path) -> PathBuf {
    let mut b = p.as_os_str().to_owned();
    b.push(".bak-omarchy");
    b.into()
}
fn backup(path: impl AsRef<Path>) -> Result<()> {
    let p = path.as_ref();
    let b = bak(p);
    if b.try_exists()? {
        return Ok(());
    }
    // A pre-rebrand backup holds the true original; rename it instead of
    // backing up the already-themed file.
    let old = old_bak(p);
    if old.try_exists()? {
        fs::rename(&old, &b)?;
    } else if p.try_exists()? {
        write(b, fs::read(p)?)?
    }
    Ok(())
}
/// The text of a file as it was before the first change.
fn original(path: &Path) -> Result<Option<String>> {
    for saved in [bak(path), old_bak(path)] {
        if saved.try_exists()? {
            return read(saved).map(Some);
        }
    }
    Ok(None)
}
fn restore(path: impl AsRef<Path>) -> Result<bool> {
    let p = path.as_ref();
    let b = bak(p);
    let b = if b.try_exists()? {
        b
    } else {
        let old = old_bak(p);
        if !old.try_exists()? {
            return Ok(false);
        }
        old
    };
    write(p, fs::read(b)?)?;
    Ok(true)
}
fn apps() -> Vec<Value> {
    serde_json::from_str(include_str!("../../integrations/apps.json")).unwrap()
}
fn chosen(p: &Value) -> Result<Vec<String>> {
    let list: Vec<String> =
        serde_json::from_value(p["apps"].clone()).context("Choose apps in the picker first")?;
    ensure!(!list.is_empty(), "Choose at least one app");
    Ok(list)
}
fn selected(p: &Value) -> &str {
    p["theme"]
        .as_str()
        .or_else(|| p["theme"][0].as_str())
        .unwrap_or("tokyo-night")
}
fn apply_lock() -> Result<fs::File> {
    fs::create_dir_all(data_dir())?;
    let lock = fs::File::create(data_dir().join("apply.lock"))?;
    // Tests run side by side, so there they wait for each other.
    #[cfg(test)]
    lock.lock()?;
    #[cfg(not(test))]
    lock.try_lock().context("Another theme change is running")?;
    Ok(lock)
}
fn apply_saved(root: &Path, theme: &str, preinstall: bool) -> Result<()> {
    change(root, theme, None, None, false, preinstall, |_| {})
}
fn change(
    root: &Path,
    theme: &str,
    keys: Option<&[String]>,
    wallpaper: Option<&str>,
    reset: bool,
    preinstall: bool,
    progress: impl Fn(&str),
) -> Result<()> {
    let _lock = apply_lock()?;
    let mut state = history::load()?;
    let saved_keys;
    let keys = match keys {
        Some(keys) => {
            // The person saw these when choosing, so only apps added later count as new.
            state["known"] = apps()
                .iter()
                .filter(|d| picker::detected(d))
                .map(|d| d["key"].clone())
                .collect();
            keys
        }
        None if preinstall => &[],
        None => {
            saved_keys = chosen(&state)?;
            &saved_keys
        }
    };
    let saved_wall = history::wallpaper(&state, theme);
    let wallpaper = if reset || preinstall {
        ""
    } else {
        wallpaper.unwrap_or(&saved_wall)
    };
    let defs = apps();
    ensure!(
        preinstall
            || (!keys.is_empty() && keys.iter().all(|k| defs.iter().any(|d| d["key"] == *k))),
        "Invalid app selection"
    );
    let mut palettes = themes(root)?;
    if !preinstall {
        if reset {
            palettes.truncate(1)
        } else {
            palettes.retain(|t| t["name"] == theme);
            ensure!(palettes.len() == 1, "Unknown theme {theme}")
        }
    }
    let mut errors = vec![];
    let mut done = vec![];
    for t in palettes {
        let c = context(root, t, wallpaper, reset, preinstall)?;
        for def in &defs {
            let key = def["key"].as_str().unwrap();
            if preinstall {
                if !matches!(
                    key,
                    "terminal"
                        | "vscode"
                        | "cursor"
                        | "vscodium"
                        | "insiders"
                        | "windsurf"
                        | "obsidian"
                        | "btop"
                        | "opencode"
                ) {
                    continue;
                }
            } else if !keys.iter().any(|k| k == key) {
                continue;
            }
            if key == "windows" && !c.test && state["active"]["windows"]["wallpaper"] == "keep" {
                let path = desktop::current_wallpaper()?;
                history::capture_kept_wall(&mut state, &path);
            }
            progress(def["label"].as_str().unwrap());
            match history::result(
                &mut state,
                key,
                run(&c, key),
                if reset {
                    "Restored"
                } else {
                    c.t["name"].as_str().unwrap()
                },
                &progress,
            ) {
                Ok(()) => done.push(key),
                Err(e) => errors.push(e),
            }
        }
    }
    if !preinstall {
        history::record(&mut state, theme, keys, wallpaper, reset, &done);
        history::save(&state)?;
        let what = if reset { "Originals" } else { theme };
        check::log(&format!(
            "{what}: {} apps done. {}",
            done.len(),
            errors.join(". ")
        ));
    }
    check_errors(errors)
}
fn context(
    root: &Path,
    t: Value,
    wallpaper: &str,
    restore: bool,
    preinstall: bool,
) -> Result<Context> {
    ensure!(
        wallpaper.is_empty()
            || wallpaper.eq_ignore_ascii_case("keep")
            || Path::new(wallpaper).is_file(),
        "Wallpaper file not found"
    );
    Ok(Context {
        root: root.into(),
        home: env::var("USERPROFILE")?.into(),
        local: env::var("LOCALAPPDATA")?.into(),
        roaming: env::var("APPDATA")?.into(),
        t,
        restore,
        test: env::var_os("SAMARCHY_TEST").is_some(),
        preinstall,
        wallpaper: wallpaper.into(),
    })
}
fn run(c: &Context, key: &str) -> Result<()> {
    check::take();
    let action = match key {
        "windows" | "icons" | "console" | "office" => desktop::run,
        "discord" | "obsidian" | "qbittorrent" | "flow" | "powertoys" | "obs" => clients::run,
        "notepadpp" => return notepad::run(c),
        "vscode" | "cursor" | "vscodium" | "insiders" | "windsurf" | "sublime" | "zed"
        | "jetbrains" | "nvim" | "terminal" => editors::run,
        "chrome" | "chromium" | "edge" | "brave" | "firefox" | "librewolf" | "waterfox"
        | "floorp" | "zen" | "thunderbird" | "omarchywm" | "rainmeter" | "spotify" => web::run,
        "t3code" | "codex" | "gemini" | "qwen" | "crush" | "pi" | "hermes" | "aider" => {
            assistants::run
        }
        _ => shell::run,
    };
    action(c, key)
}
fn check_errors(errors: Vec<String>) -> Result<()> {
    ensure!(
        errors.is_empty(),
        "Failed: {}. The rest are done\n{}",
        errors
            .iter()
            .filter_map(|e| e.split(':').next())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(", "),
        errors.join("\n")
    );
    Ok(())
}
fn start() -> Result<()> {
    if setup::start(env::args().any(|a| a == "--quiet"))? {
        return Ok(());
    }
    let exe = env::current_exe()?;
    let root = exe
        .ancestors()
        .skip(1)
        .take(5)
        .find(|p| p.join("themes").is_dir() && p.join("VERSION").is_file())
        .context("Keep dist next to themes and VERSION")?;
    let args: Vec<String> = env::args().skip(1).collect();
    if web::admin_setup(&args)? {
        return Ok(());
    }
    let has = |s: &str| args.iter().any(|a| a.eq_ignore_ascii_case(s));
    // Before anything slow, so something shows as soon as the app is opened.
    let card = if args.is_empty() || has("--picker") {
        picker::opening_card()
    } else {
        None
    };
    let arg = |s: &str| {
        args.windows(2)
            .find(|a| a[0].eq_ignore_ascii_case(s))
            .map(|a| a[1].as_str())
            .unwrap_or("")
    };
    // If the handover fails, this exe still works, so carry on and retry next time.
    if (args.is_empty() || has("--startup") || has("--picker"))
        && let Ok(Some(new)) = updates::renamed(&exe)
        && std::process::Command::new(new).args(&args).spawn().is_ok()
    {
        return Ok(());
    }
    if has("--picker") || has("--smoke") {
        return picker::open(root, has("--smoke"), card);
    }
    if has("--check") {
        check::now()?.iter().for_each(|s| println!("{s}"));
        return Ok(());
    }
    if has("--undo") {
        return history::undo(root, None, |s| println!("{s}")).map(|_| ());
    }
    if has("--update") {
        return updates::update(root, None, |_, _| ()).map(|s| println!("{s}"));
    }
    if has("--install") {
        return community::install(root, arg("--install")).map(|_| ());
    }
    if has("--apply") || has("-Restore") || has("-Theme") || has("-Preinstall") {
        let keys = arg("-Apps")
            .split(',')
            .map(String::from)
            .collect::<Vec<_>>();
        return change(
            root,
            arg("-Theme"),
            Some(&keys),
            has("-Wallpaper").then(|| arg("-Wallpaper")),
            has("-Restore"),
            has("-Preinstall"),
            |s| println!("{s}"),
        );
    }
    tray::start(root, card)
}
fn main() {
    // There is no console to print to, so a crash would leave no trace.
    std::panic::set_hook(Box::new(|crash| {
        check::log(&format!("Crash: {crash}"));
    }));
    if let Err(e) = start() {
        eprintln!("{e:#}");
        check::log(&format!("Stopped: {e:#}"));
        std::process::exit(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefs_migration() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("prefs");
        write(
            &path,
            "\u{feff}".to_owned() + r#"{"theme":["nord"],"apps":["vscode"]}"#,
        )?;
        let p = prefs(&path)?;
        assert_eq!(selected(&p), "nord");
        assert_eq!(chosen(&p)?, ["vscode"]);
        for bad in [json!({}), json!({"apps":[]}), json!({"apps":true})] {
            assert!(chosen(&bad).is_err())
        }
        write(&path, "[")?;
        assert!(prefs(path).is_err());
        Ok(())
    }
    #[test]
    fn legacy_backup_is_renamed_and_restored() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        write(&path, "themed")?;
        write(old_bak(&path), "original")?;
        backup(&path)?;
        assert!(!old_bak(&path).exists());
        assert_eq!(read(bak(&path))?, "original");
        assert!(restore(&path)?);
        assert_eq!(read(&path)?, "original");
        // A lone legacy backup also restores when no new-name backup exists.
        fs::remove_file(bak(&path))?;
        write(old_bak(&path), "legacy")?;
        assert!(restore(&path)?);
        assert_eq!(read(&path)?, "legacy");
        Ok(())
    }
    // The sandbox skips registry apps, so check them against a private HKEY_CURRENT_USER.
    #[test]
    fn registry_apps_restore_every_value() -> Result<()> {
        use windows_sys::Win32::System::Registry::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RegOverridePredefKey,
        };
        use winreg::RegKey;

        fn dump(key: &RegKey, path: &str, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
            for (name, value) in key.enum_values().map(Result::unwrap) {
                // Windows bumps this counter itself when icons refresh.
                if name == "GlobalAssocChangedCounter" {
                    continue;
                }
                out.insert(
                    format!("{path}|{name}|{:?}", value.vtype),
                    value.bytes.to_vec(),
                );
            }
            for name in key.enum_keys().map(Result::unwrap) {
                dump(
                    &key.open_subkey(&name).unwrap(),
                    &format!("{path}\\{name}"),
                    out,
                );
            }
        }
        struct Sandbox(RegKey, String);
        impl Drop for Sandbox {
            fn drop(&mut self) {
                for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
                    unsafe { RegOverridePredefKey(hive, std::ptr::null_mut()) };
                }
                let _ = self.0.delete_subkey_all(&self.1);
            }
        }
        let name = format!(r"Software\SamarchyTest-{}", std::process::id());
        let real = RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey("")?;
        let fake = real.create_subkey(&name)?.0;
        let sandbox = Sandbox(real, name);
        let set = |path: &str, name: &str, value: &dyn Fn(&RegKey, &str) -> std::io::Result<()>| {
            value(&fake.create_subkey(path)?.0, name)
        };
        let themes = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize";
        set(r"SOFTWARE\Microsoft\Windows\DWM", "AccentColor", &|k, n| {
            k.set_value(n, &0xff010203u32)
        })?;
        set(themes, "AppsUseLightTheme", &|k, n| k.set_value(n, &1u32))?;
        set(
            r"SOFTWARE\Microsoft\Office\16.0\Common",
            "UI Theme",
            &|k, n| k.set_value(n, &4u32),
        )?;
        set("Console", "ColorTable00", &|k, n| {
            k.set_value(n, &0x123456u32)
        })?;
        let window = r"Console\%SystemRoot%_powershell.exe";
        for name in ["ScreenColors", "ColorTable05"] {
            set(window, name, &|k, n| k.set_value(n, &86u32))?;
        }
        set(window, "QuickEdit", &|k, n| k.set_value(n, &1u32))?;
        set(r"SOFTWARE\Policies\Chromium", "Other", &|k, n| {
            k.set_value(n, &"mine")
        })?;
        let bin = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon";
        for value in ["", "empty", "full"] {
            set(bin, value, &|k, n| k.set_value(n, &format!("mine-{value}")))?;
        }

        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let tmp = tempfile::tempdir()?;
        for kind in ["folder", "recycle-empty", "recycle-full"] {
            write(tmp.path().join(format!("icons/nord-{kind}.ico")), "")?;
        }
        let mut c = context(
            tmp.path(),
            palette::load(&repo.join("themes/nord"))?,
            "keep",
            false,
            false,
        )?;
        c.test = false;
        c.local = tmp.path().into();
        let keys = ["windows", "icons", "console", "office", "chromium"];
        let shell = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons";
        let machine = fake.create_subkey("machine")?.0;
        machine
            .create_subkey(shell)?
            .0
            .set_value("3", &"mine.ico")?;
        let folder = tmp.path().join(r"Samarchy\folder.ico");
        unsafe { env::set_var("ProgramData", tmp.path()) };
        let mut before = Default::default();
        dump(&fake, "", &mut before);
        for (hive, key) in [(HKEY_CURRENT_USER, &fake), (HKEY_LOCAL_MACHINE, &machine)] {
            let status = unsafe { RegOverridePredefKey(hive, key.raw_handle() as _) };
            assert_eq!(status, 0);
        }
        for key in keys {
            run(&c, key)?;
        }
        let get = |path: &str, name: &str| fake.open_subkey(path)?.get_value::<u32, _>(name);
        assert_eq!(get(themes, "AppsUseLightTheme")?, 0);
        assert_eq!(get("Console", "ColorTable00")?, 0x40342e);
        assert_eq!(get("Console", "ScreenColors")?, 7);
        assert!(get(window, "ScreenColors").is_err() && get(window, "ColorTable05").is_err());
        assert_eq!(get(window, "QuickEdit")?, 1);
        assert_eq!(
            get(r"SOFTWARE\Microsoft\Office\16.0\Common", "UI Theme")?,
            6
        );
        let policy: String = fake
            .open_subkey(r"SOFTWARE\Policies\Chromium")?
            .get_value("BrowserThemeColor")?;
        assert_eq!(policy, "#2e3440");
        let icon: String = fake.open_subkey(bin)?.get_value("full")?;
        assert!(icon.ends_with("nord-recycle-full.ico,0"));
        let icon: String = machine.open_subkey(shell)?.get_value("3")?;
        assert_eq!(icon, r"%ProgramData%\Samarchy\folder.ico");
        assert!(folder.is_file());
        c.restore = true;
        for key in keys {
            run(&c, key)?;
        }
        let mut after = Default::default();
        dump(&fake, "", &mut after);
        drop(sandbox);
        assert_eq!(before, after);
        assert!(!folder.exists());
        Ok(())
    }
    #[test]
    fn first_backup_survives() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a");
        write(&path, [255])?;
        backup(&path)?;
        write(&path, "b")?;
        backup(&path)?;
        assert!(restore(&path)?);
        assert_eq!(fs::read(path)?, [255]);
        Ok(())
    }
}
