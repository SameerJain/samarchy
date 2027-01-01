use crate::Context;
use anyhow::{Context as _, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    ffi::c_void,
    io,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{RECT, RPC_E_CHANGED_MODE},
        System::Com::*,
        UI::{
            Shell::{DWPOS_FILL, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify},
            WindowsAndMessaging::*,
        },
    },
    core::{GUID, w},
};
use winreg::{
    RegKey, RegValue,
    enums::*,
    types::{FromRegValue, ToRegValue},
};

const DWM: &str = r"SOFTWARE\Microsoft\Windows\DWM";
const PERSONAL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const ACCENT: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Accent";
const DESK: &str = r"Control Panel\Desktop";
const SHELL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons";
const PC: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\DefaultIcon";
const BIN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon";
const OFFICE: &str = r"SOFTWARE\Microsoft\Office\16.0\Common";
const SLOTS: [&str; 16] = [
    "background",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "foreground",
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightMagenta",
    "brightCyan",
    "brightWhite",
];

fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        other => other.map(Some),
    }
}

fn get(path: &str, name: &str) -> Result<Value> {
    let Some(key) = optional(RegKey::predef(HKEY_CURRENT_USER).open_subkey(path))? else {
        return Ok(Value::Null);
    };
    let Some(raw) = optional(key.get_raw_value(name))? else {
        return Ok(Value::Null);
    };
    Ok(match raw.vtype {
        REG_DWORD => json!(u32::from_reg_value(&raw)?),
        REG_SZ => json!(String::from_reg_value(&raw)?),
        REG_EXPAND_SZ => json!({"expand":String::from_reg_value(&raw)?}),
        REG_BINARY => json!(raw.bytes),
        _ => bail!("Unsupported registry type at {path}\\{name}"),
    })
}

fn dword(v: &Value) -> Result<u32> {
    if let Some(hex) = v
        .as_str()
        .and_then(|s| s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")))
    {
        return Ok(u32::from_str_radix(hex, 16)?);
    }
    // Windows PowerShell serializes DWORDs with bit 31 set as signed integers.
    let n = v.as_i64().context("Invalid DWORD")?;
    ensure!(
        (i32::MIN as i64..=u32::MAX as i64).contains(&n),
        "DWORD out of range"
    );
    Ok(n as u32)
}

fn raw_value(v: &Value) -> Result<Option<RegValue>> {
    Ok(Some(match v {
        Value::Null => return Ok(None),
        Value::String(s) => {
            ensure!(!s.contains('\0'), "Invalid registry string");
            s.to_reg_value()
        }
        Value::Array(_) => RegValue {
            vtype: REG_BINARY,
            bytes: serde_json::from_value(v.clone())?,
        },
        Value::Object(_) => {
            let mut raw = v["expand"]
                .as_str()
                .context("Invalid expanded string")?
                .to_reg_value();
            raw.vtype = REG_EXPAND_SZ;
            raw
        }
        _ => dword(v)?.to_reg_value(),
    }))
}

fn set(path: &str, name: &str, v: &Value) -> Result<bool> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let want = raw_value(v)?;
    let key = match optional(hkcu.open_subkey_with_flags(path, KEY_QUERY_VALUE | KEY_SET_VALUE))? {
        Some(k) => k,
        None if want.is_none() || path == OFFICE => return Ok(false),
        None => hkcu.create_subkey(path)?.0,
    };
    if optional(key.get_raw_value(name))? == want {
        return Ok(false);
    }
    if let Some(raw) = want {
        key.set_raw_value(name, &raw)?
    } else {
        key.delete_value(name)?
    }
    Ok(true)
}

pub fn current_wallpaper() -> Result<String> {
    let value = get(DESK, "Wallpaper")?;
    Ok(value
        .as_str()
        .or_else(|| value["expand"].as_str())
        .unwrap_or_default()
        .to_owned())
}

fn capture() -> Result<Value> {
    let mut b = json!({
        "observedOriginals":{
            "officeUiTheme":get(OFFICE,"UI Theme")?,
            "wallpaperStyle":get(DESK,"WallpaperStyle")?,
            "tileWallpaper":get(DESK,"TileWallpaper")?
        },
        "wallpaper":get(DESK,"Wallpaper")?,
        "icons":{"thisPC":get(PC,"")?,"recycleEmpty":get(BIN,"empty")?,"recycleFull":get(BIN,"full")?,
            "recycleDefault":get(BIN,"")?,"folder":get(SHELL,"3")?},
        "shellIconsPresent":optional(RegKey::predef(HKEY_CURRENT_USER).open_subkey(SHELL))?.is_some(),
        "console":{"ScreenColors":get("Console","ScreenColors")?,"PopupColors":get("Console","PopupColors")?,"colorTables":{}}
    });
    for i in 0..16 {
        let n = format!("ColorTable{i:02}");
        b["console"]["colorTables"][&n] = get("Console", &n)?;
    }
    for (path, group, names) in COLOR_KEYS {
        for name in names {
            b[group][*name] = get(path, name)?;
        }
    }
    Ok(b)
}

const COLOR_KEYS: [(&str, &str, &[&str]); 3] = [
    (
        DWM,
        "dwmValues",
        &["AccentColor", "ColorizationColor", "ColorPrevalence"],
    ),
    (
        PERSONAL,
        "personalizeValues",
        &[
            "AppsUseLightTheme",
            "SystemUsesLightTheme",
            "ColorPrevalence",
        ],
    ),
    (
        ACCENT,
        "accentValues",
        &["AccentPalette", "AccentColorMenu", "StartColorMenu"],
    ),
];

fn baseline_path(c: &Context) -> PathBuf {
    std::env::var_os("SAMARCHY_BASELINE")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| c.root.join("factory/baseline.json"))
}

fn baseline(c: &Context) -> Result<Value> {
    let path = baseline_path(c);
    if path.try_exists()? {
        let b: Value = serde_json::from_str(&crate::read(&path)?)?;
        ensure!(
            b["observedOriginals"].is_object(),
            "Invalid desktop baseline"
        );
        return Ok(b);
    }
    ensure!(!c.restore, "No desktop baseline found");
    let b = capture()?;
    crate::write(path, serde_json::to_vec_pretty(&b)?)?;
    Ok(b)
}

fn rgb(v: &Value) -> Result<[u8; 3]> {
    let s = v.as_str().context("Missing color")?.trim_start_matches('#');
    ensure!(
        s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid color"
    );
    let [_, r, g, b] = u32::from_str_radix(s, 16)?.to_be_bytes();
    Ok([r, g, b])
}

fn colors(t: &Value) -> Result<Value> {
    let a = rgb(&t["accent"])?;
    let bg = rgb(&t["background"])?;
    let mix = |other: [u8; 3], weight: f64| -> [u8; 3] {
        std::array::from_fn(|i| {
            (a[i] as f64 * weight + other[i] as f64 * (1.0 - weight)).round_ties_even() as u8
        })
    };
    let shade = mix(bg, 0.25);
    let palette = [
        mix([255; 3], 0.2),
        mix([255; 3], 0.4),
        mix([255; 3], 0.7),
        a,
        shade,
        mix([0; 3], 0.6),
        mix([0; 3], 0.35),
        bg,
    ]
    .map(|[r, g, b]| [r, g, b, 0]);
    let opaque = |[r, g, b]: [u8; 3]| u32::from_le_bytes([r, g, b, 255]);
    let sys = t["windows"]["personalizeSystemLight"].as_u64().unwrap_or(0);
    Ok(json!({
        "dwmValues":{"AccentColor":opaque(a),"ColorPrevalence":1},
        "personalizeValues":{"AppsUseLightTheme":t["windows"]["personalizeAppsLight"].as_u64().unwrap_or(0),
            "SystemUsesLightTheme":sys,"ColorPrevalence":u32::from(sys==0)},
        "accentValues":{"AccentPalette":palette.as_flattened(),"AccentColorMenu":opaque(a),"StartColorMenu":opaque(shade)}
    }))
}

// Older baselines only have individual fields. Explicit null means the value was absent.
fn original_colors(b: &Value) -> Result<Value> {
    let o = &b["observedOriginals"];
    let mut result = json!({
        "dwmValues":{"AccentColor":o.get("defaultAccentDword").unwrap_or(&json!(0xffd47800u32)),
            "ColorizationColor":b.get("colorizationColor").unwrap_or(&json!(0xc40078d4u32)),"ColorPrevalence":0},
        "personalizeValues":{"AppsUseLightTheme":o.get("appsUseLightTheme").unwrap_or(&json!(1)),
            "SystemUsesLightTheme":o.get("systemUsesLightTheme").unwrap_or(&json!(0)),
            "ColorPrevalence":o.get("personalizeColorPrevalence").unwrap_or(&json!(0))},
        "accentValues":{"AccentPalette":[153,235,255,0,76,194,255,0,0,145,248,0,0,120,212,0,0,103,192,0,0,62,146,0,0,26,104,0,247,99,12,0],
            "AccentColorMenu":0xffd47800u32,"StartColorMenu":0xffc06700u32}
    });
    for (_, group, names) in COLOR_KEYS {
        for &name in names {
            if let Some(map) = b[group].as_object() {
                if let Some((_, v)) = map.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
                    result[group][name] = v.clone();
                }
            }
            let v = &mut result[group][name];
            if name != "AccentPalette" && !v.is_null() {
                *v = json!(dword(v)?);
            }
            raw_value(v)?;
        }
    }
    Ok(result)
}

fn apply_colors(values: Value) -> Result<()> {
    let mut changed = false;
    for (path, group, names) in COLOR_KEYS {
        for &name in names {
            if let Some(v) = values[group].get(name) {
                changed |= set(path, name, v)?;
            }
        }
    }
    if changed {
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                w!("ImmersiveColorSet") as isize,
                SMTO_ABORTIFHUNG,
                1000,
                null_mut(),
            );
        }
    }
    Ok(())
}

fn images(root: &Path, name: &str, choice: &str) -> Result<Vec<PathBuf>> {
    if choice.eq_ignore_ascii_case("keep") {
        return Ok(vec![]);
    }
    if !choice.is_empty() && Path::new(choice).is_file() {
        return Ok(vec![std::path::absolute(choice)?]);
    }
    let dir = root.join("themes").join(name).join("backgrounds");
    let mut paths = Vec::new();
    if let Some(entries) = optional(std::fs::read_dir(dir))? {
        for entry in entries {
            let path = entry?.path();
            if path.is_file()
                && matches!(
                    path.extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .as_str(),
                    "jpg" | "jpeg" | "webp" | "png" | "bmp"
                )
            {
                paths.push(path)
            }
        }
    }
    if paths.is_empty() {
        let preview = root.join("themes").join(name).join("preview.png");
        if preview.is_file() {
            paths.push(preview);
        }
    }
    paths.sort_by_cached_key(|p| p.to_string_lossy().to_lowercase());
    Ok(paths)
}

// IDesktopWallpaper through SetPosition, including the three IUnknown slots.
type ComPtr = *mut c_void;
#[repr(C)]
struct WallpaperVtable {
    unknown: [usize; 2],
    release: unsafe extern "system" fn(ComPtr) -> u32,
    set_wallpaper: unsafe extern "system" fn(ComPtr, *const u16, *const u16) -> i32,
    get_wallpaper: usize,
    monitor_path: unsafe extern "system" fn(ComPtr, u32, *mut *mut u16) -> i32,
    count: unsafe extern "system" fn(ComPtr, *mut u32) -> i32,
    rect: unsafe extern "system" fn(ComPtr, *const u16, *mut RECT) -> i32,
    background_color: [usize; 2],
    set_position: unsafe extern "system" fn(ComPtr, i32) -> i32,
}

fn spread(images: &[Vec<u16>]) -> bool {
    const CLASS: GUID = GUID::from_u128(0xc2cf3110_460e_4fc1_b9d0_8a1c0c9cc4bd);
    const IID: GUID = GUID::from_u128(0xb92b56a9_8b55_4e14_9a89_0199bbb6f93b);
    // The caller may already own a COM apartment with a different threading model.
    unsafe {
        if images.len() < 2 || GetSystemMetrics(SM_CMONITORS) < 2 {
            return false;
        }
        let init = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        if init < 0 && init != RPC_E_CHANGED_MODE {
            return false;
        }
        let mut wp = null_mut();
        let mut connected = 0;
        if CoCreateInstance(&CLASS, null_mut(), CLSCTX_ALL, &IID, &mut wp) == 0 {
            let vt = &**wp.cast::<*const WallpaperVtable>();
            let mut count = 0;
            if (vt.count)(wp, &mut count) == 0
                && count > 1
                && (vt.set_position)(wp, DWPOS_FILL) == 0
            {
                for i in 0..count {
                    let mut id = null_mut();
                    if (vt.monitor_path)(wp, i, &mut id) != 0 || id.is_null() {
                        connected = 0;
                        break;
                    }
                    let mut rect = std::mem::zeroed();
                    let online = (vt.rect)(wp, id, &mut rect) == 0;
                    let failed = online
                        && (vt.set_wallpaper)(wp, id, images[connected % images.len()].as_ptr())
                            != 0;
                    CoTaskMemFree(id.cast());
                    if failed {
                        connected = 0;
                        break;
                    }
                    if online {
                        connected += 1;
                    }
                }
            }
            (vt.release)(wp);
        }
        if init >= 0 {
            CoUninitialize()
        }
        connected > 1
    }
}

fn build() -> u32 {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber"))
        .ok()
        .and_then(|b| b.parse().ok())
        .unwrap_or(u32::MAX)
}

fn windows_10() -> bool {
    build() < 22000
}

/// Such as "11 (26200)".
pub fn windows_version() -> String {
    format!("{} ({})", if windows_10() { 10 } else { 11 }, build())
}

// Windows 10 cannot show WebP wallpapers, so give it a PNG copy.
fn png_copy(path: PathBuf, dir: &Path) -> Result<PathBuf> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("webp"))
    {
        return Ok(path);
    }
    let mut hash = DefaultHasher::new();
    (&path, path.metadata()?.modified()?).hash(&mut hash);
    let out = dir.join(format!("{:x}.png", hash.finish()));
    if !out.is_file() {
        let mut png = io::Cursor::new(Vec::new());
        image::open(&path)?.write_to(&mut png, image::ImageFormat::Png)?;
        crate::write(&out, png.into_inner())?;
    }
    Ok(out)
}

/// Points Windows at the new file when an update renamed the wallpaper it is showing.
pub fn follow_renamed_wallpaper(root: &Path) -> Result<()> {
    let Some(new) = crate::history::renamed(&current_wallpaper()?) else {
        return Ok(());
    };
    let _lock = crate::apply_lock()?;
    let p = crate::history::load()?;
    let active = &p["active"]["windows"];
    // Empty means each screen has its own wallpaper from the theme.
    let each = active["theme"].is_string() && active["wallpaper"] == "";
    let choice = if each {
        String::new()
    } else {
        new.to_string_lossy().into_owned()
    };
    let theme = json!({"name": active["theme"].as_str().unwrap_or_default()});
    wallpaper(
        &crate::context(root, theme, &choice, false, false)?,
        &Value::Null,
    )
}

fn wallpaper(c: &Context, b: &Value) -> Result<()> {
    if c.wallpaper.eq_ignore_ascii_case("keep") {
        return Ok(());
    }
    let o = &b["observedOriginals"];
    let paths = if c.restore {
        let Some(saved) = b.get("wallpaper") else {
            return Ok(());
        };
        let path = match saved {
            Value::Null => PathBuf::new(),
            Value::String(s) => PathBuf::from(s),
            _ => PathBuf::from(
                saved["expand"]
                    .as_str()
                    .context("Invalid wallpaper baseline")?,
            ),
        };
        if !path.as_os_str().is_empty() && !path.is_file() {
            return Ok(());
        }
        vec![path]
    } else {
        images(
            &c.root,
            c.t["name"].as_str().context("Missing theme name")?,
            &c.wallpaper,
        )?
    };
    let paths = if !c.restore && windows_10() {
        let dir = crate::data_dir().join("wallpapers");
        paths
            .into_iter()
            .map(|p| png_copy(p, &dir))
            .collect::<Result<_>>()?
    } else {
        paths
    };
    let Some(first) = paths.first() else {
        return Ok(());
    };
    let wall = if c.restore {
        b["wallpaper"].clone()
    } else {
        json!(first)
    };
    let style = if c.restore {
        o.get("wallpaperStyle").cloned().unwrap_or(json!("10"))
    } else {
        json!("10")
    };
    let tile = if c.restore {
        o.get("tileWallpaper").cloned().unwrap_or(json!("0"))
    } else {
        json!("0")
    };
    use std::os::windows::ffi::OsStrExt;
    let mut wide: Vec<Vec<u16>> = paths
        .iter()
        .map(|p| p.as_os_str().encode_wide().chain([0]).collect())
        .collect();
    let multi = c.wallpaper.is_empty() && wide.len() > 1;
    let spread_ok = multi && spread(&wide);
    let mut changed = set(DESK, "WallpaperStyle", &style)?;
    changed |= set(DESK, "TileWallpaper", &tile)?;
    changed |= set(DESK, "Wallpaper", &wall)?;
    if !spread_ok && (multi || changed || c.restore) {
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_SETDESKWALLPAPER,
                0,
                wide[0].as_mut_ptr().cast(),
                SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error().into());
        }
    }
    Ok(())
}

fn theme_icons(root: &Path, name: &str) -> [PathBuf; 3] {
    ["folder", "recycle-empty", "recycle-full"]
        .map(|kind| root.join("icons").join(format!("{name}-{kind}.ico")))
}

// Windows 11 only reads the folder icon from the machine's settings. Every account shares those,
// so the file has to be somewhere they can all read.
const FOLDER: &str = r"%ProgramData%\Samarchy\folder.ico";
const FOLDER_BEFORE: &str = "Before Samarchy";

/// Points Windows at our folder icon, or back at the one from before. Needs admin.
pub fn set_folder_icon(on: bool) -> Result<()> {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(SHELL)?.0;
    let ours = raw_value(&json!({"expand": FOLDER}))?.context("Missing folder icon")?;
    if on {
        if let Some(old) = optional(key.get_raw_value("3"))?.filter(|v| *v != ours) {
            key.set_raw_value(FOLDER_BEFORE, &old)?;
        }
        key.set_raw_value("3", &ours)?;
    } else if let Some(old) = optional(key.get_raw_value(FOLDER_BEFORE))? {
        key.set_raw_value("3", &old)?;
        key.delete_value(FOLDER_BEFORE)?;
    } else {
        key.delete_value("3")?;
    }
    Ok(())
}

/// Windows asks for admin once. After that, a new theme only swaps the file.
fn folder_icon(icon: Option<&Path>) -> Result<bool> {
    let data = std::env::var_os("ProgramData").context("Missing ProgramData")?;
    let file = PathBuf::from(data).join(r"Samarchy\folder.ico");
    let ours = || -> Result<bool> {
        let key = optional(RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(SHELL))?;
        Ok(key.is_some_and(|k| k.get_value("3").is_ok_and(|v: String| v == FOLDER)))
    };
    let had = ours()?;
    let mut changed = had != icon.is_some();
    if let Some(icon) = icon {
        let new = std::fs::read(icon)?;
        if !file.is_file() || std::fs::read(&file)? != new {
            std::fs::create_dir_all(file.parent().unwrap())?;
            std::fs::write(&file, new)?;
            changed = true;
        }
    }
    if had != icon.is_some() {
        if cfg!(test) {
            set_folder_icon(!had)?;
        } else {
            crate::web::request_access(if had { "icons-off" } else { "icons-on" })?;
        }
        ensure!(
            ours()? != had,
            "Windows didn't let Samarchy change the folder icon"
        );
    }
    // Folders show as blank pages when the setting points at a missing file, so this goes last.
    if icon.is_none() && file.is_file() {
        std::fs::remove_file(file)?;
    }
    Ok(changed)
}

fn icons(c: &Context, b: &Value) -> Result<()> {
    let original = &b["icons"];
    let mut themed = None;
    let (pc, empty, full) = if c.restore {
        ensure!(
            ["thisPC", "recycleEmpty", "recycleFull"]
                .iter()
                .all(|&n| original.get(n).is_some()),
            "Missing icon baseline"
        );
        (
            original["thisPC"].clone(),
            original["recycleEmpty"].clone(),
            original["recycleFull"].clone(),
        )
    } else {
        let name = c.t["icons"].as_str().or(c.t["name"].as_str());
        let name = name.context("Missing theme name")?;
        let [folder, empty, full] = theme_icons(&c.root, name);
        if !folder.is_file() {
            return Ok(());
        }
        ensure!(
            empty.is_file() && full.is_file(),
            "Missing recycle bin icon for {name}"
        );
        let indexed = |p: &Path| json!(format!("{},0", p.display()));
        let icons = (indexed(&folder), indexed(&empty), indexed(&full));
        themed = Some(folder);
        icons
    };
    let current = get(BIN, "")?;
    let is_full = !current.is_null() && current == get(BIN, "full")?;
    let mut default = if is_full { &full } else { &empty };
    if c.restore
        && let Some(saved) = original.get("recycleDefault")
    {
        if saved.is_null() || (saved != &full && saved != &empty) {
            default = saved
        }
    }
    // Older versions set the folder icon here, where Windows 11 ignores it.
    let mut changed = set(SHELL, "3", &original["folder"])?;
    if b["shellIconsPresent"] == false && original["folder"].is_null() {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Some(key) = optional(hkcu.open_subkey(SHELL))? {
            let info = key.query_info()?;
            if info.values == 0 && info.sub_keys == 0 {
                hkcu.delete_subkey(SHELL)?;
            }
        }
    }
    changed |= set(PC, "", &pc)?;
    changed |= set(BIN, "empty", &empty)?;
    changed |= set(BIN, "full", &full)?;
    changed |= set(BIN, "", default)?;
    let folder = folder_icon(themed.as_deref());
    if changed || folder.as_ref().is_ok_and(|&changed| changed) {
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null());
        }
    }
    folder.map(|_| ())
}

/// Colors saved for one window, such as Windows PowerShell. They win over the shared ones.
fn window_colors() -> Result<Value> {
    let mut found = json!({});
    let Some(key) = optional(RegKey::predef(HKEY_CURRENT_USER).open_subkey("Console"))? else {
        return Ok(found);
    };
    for window in key.enum_keys() {
        let window = window?;
        let names = (0..16).map(|i| format!("ColorTable{i:02}"));
        for name in names.chain(["ScreenColors".to_owned()]) {
            let v = get(&format!(r"Console\{window}"), &name)?;
            if !v.is_null() {
                found[&window][&name] = v;
            }
        }
    }
    Ok(found)
}

fn set_window_colors(windows: &Value, restore: bool) -> Result<()> {
    for (window, colors) in windows.as_object().into_iter().flatten() {
        for (name, v) in colors.as_object().into_iter().flatten() {
            let v = if restore { v } else { &Value::Null };
            set(&format!(r"Console\{window}"), name, v)?;
        }
    }
    Ok(())
}

fn console(t: &Value) -> Result<Value> {
    let mut table = json!({});
    for (i, name) in SLOTS.iter().enumerate() {
        if !t[*name].is_null() {
            let [r, g, b] = rgb(&t[*name])?;
            table[format!("ColorTable{i:02}")] = json!(u32::from_le_bytes([r, g, b, 0]));
        }
    }
    Ok(table)
}

fn office_theme(restore: bool, b: &Value) -> Value {
    if restore {
        b["observedOriginals"]["officeUiTheme"].clone()
    } else {
        json!(6)
    }
}

pub fn run(c: &crate::Context, key: &str) -> anyhow::Result<()> {
    if c.test || c.preinstall {
        return Ok(());
    }
    ensure!(
        matches!(key, "windows" | "icons" | "console" | "office"),
        "Unknown desktop integration {key}"
    );
    let mut b = baseline(c)?;
    match key {
        "windows" => {
            let accent = if c.restore {
                original_colors(&b)
            } else {
                colors(&c.t)
            }
            .and_then(apply_colors);
            let wall = wallpaper(c, &b);
            accent?;
            wall?;
        }
        "icons" => icons(c, &b)?,
        "office" => {
            let theme = office_theme(c.restore, &b);
            set(OFFICE, "UI Theme", &theme)?;
        }
        "console" => {
            if c.restore {
                set_window_colors(&b["console"]["windows"], true)?;
            } else {
                let found = window_colors()?;
                let mut new = false;
                for (window, colors) in found.as_object().unwrap() {
                    let saved = &mut b["console"]["windows"][window];
                    if saved.is_null() {
                        *saved = colors.clone();
                        new = true;
                    }
                }
                if new {
                    crate::write(baseline_path(c), serde_json::to_vec_pretty(&b)?)?;
                }
                set_window_colors(&found, false)?;
                // The first and eighth colors, which are the theme's background and text.
                set("Console", "ScreenColors", &json!(7))?;
            }
            let saved = &b["console"];
            let table = if c.restore {
                saved["colorTables"].clone()
            } else {
                console(&c.t)?
            };
            ensure!(table.is_object(), "Missing console baseline");
            for i in 0..16 {
                let name = format!("ColorTable{i:02}");
                if let Some(v) = table.get(&name) {
                    set("Console", &name, v)?;
                }
            }
            if c.restore {
                for name in ["ScreenColors", "PopupColors"] {
                    if let Some(v) = saved.get(name) {
                        set("Console", name, v)?;
                    }
                }
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_fields_and_registry_maps() {
        let mut b = json!({"observedOriginals":{"defaultAccentDword":"0xFF010203","appsUseLightTheme":0},"colorizationColor":"0xC40078D4"});
        let old = original_colors(&b).unwrap();
        assert_eq!(old["dwmValues"]["AccentColor"], 0xff010203u32);
        assert_eq!(old["dwmValues"]["ColorizationColor"], 0xc40078d4u32);
        assert_eq!(old["personalizeValues"]["AppsUseLightTheme"], 0);
        b["dwmValues"] = json!({"accentcolor":-1,"PSPath":"provider","ColorPrevalence":null});
        b["accentValues"] = json!({"AccentPalette":[0,128,255]});
        let new = original_colors(&b).unwrap();
        assert_eq!(new["dwmValues"]["AccentColor"], u32::MAX);
        assert!(new["dwmValues"].get("PSPath").is_none());
        assert!(
            raw_value(&new["dwmValues"]["ColorPrevalence"])
                .unwrap()
                .is_none()
        );
        let palette = raw_value(&new["accentValues"]["AccentPalette"])
            .unwrap()
            .unwrap();
        assert_eq!(palette.vtype, REG_BINARY);
        assert_eq!(palette.bytes, [0, 128, 255]);
        assert!(raw_value(&json!([256])).is_err());
        assert!(dword(&json!(4294967296i64)).is_err());
    }

    #[test]
    fn palette_byte_order_and_rounding() {
        let t = json!({"accent":"#02060a","background":"#000000","foreground":"#abcdef","white":"#111111","windows":{"personalizeSystemLight":1}});
        let values = colors(&t).unwrap();
        let a = &values["accentValues"];
        assert_eq!(a["AccentColorMenu"], 0xff0a0602u32);
        assert_eq!(a["StartColorMenu"], 0xff020200u32);
        let bytes = a["AccentPalette"].as_array().unwrap();
        assert_eq!(bytes.len(), 32);
        assert_eq!(&bytes[12..20], &[2, 6, 10, 0, 0, 2, 2, 0]);
        assert_eq!(values["personalizeValues"]["ColorPrevalence"], 0);
        let table = console(&t).unwrap();
        assert_eq!(table["ColorTable00"], 0);
        assert_eq!(table["ColorTable07"], 0xefcdab);
        assert!(rgb(&json!("ézzzz")).is_err());
    }

    #[test]
    fn bundled_desktop_assets_and_office_restore() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        for t in crate::themes(root)? {
            let name = t["name"].as_str().unwrap();
            if !root
                .join("icons")
                .join(format!("{name}-folder.ico"))
                .exists()
                && t["managed"] == true
            {
                continue;
            }
            for path in theme_icons(root, name) {
                assert!(
                    std::fs::read(&path)?.starts_with(&[0, 0, 1, 0]),
                    "{}",
                    path.display()
                );
            }
            let values = colors(&t)?;
            assert_eq!(
                values["accentValues"]["AccentPalette"]
                    .as_array()
                    .unwrap()
                    .len(),
                32
            );
        }
        let saved = json!({"observedOriginals":{"officeUiTheme":4}});
        assert_eq!(office_theme(false, &saved), 6);
        assert_eq!(office_theme(true, &saved), 4);
        assert!(office_theme(true, &json!({})).is_null());
        Ok(())
    }

    #[test]
    fn webp_becomes_png_and_other_images_stay() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let webp = tmp.path().join("a.webp");
        image::RgbImage::from_pixel(3, 2, image::Rgb([1, 2, 3])).save(&webp)?;
        let out = png_copy(webp.clone(), tmp.path())?;
        let image = image::open(&out)?.into_rgb8();
        assert_eq!((image.dimensions(), image[(0, 0)].0), ((3, 2), [1, 2, 3]));
        assert_eq!(png_copy(webp, tmp.path())?, out);
        assert_eq!(png_copy("b.jpg".into(), tmp.path())?, Path::new("b.jpg"));
        Ok(())
    }

    #[test]
    fn wallpaper_order_keep_and_override() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("themes/test/backgrounds");
        std::fs::create_dir_all(dir.join("ignored"))?;
        let a = dir.join("a.png");
        let b = dir.join("B.webp");
        std::fs::write(&b, [])?;
        std::fs::write(&a, [])?;
        std::fs::write(dir.join("0-credits.txt"), [])?;
        assert_eq!(images(root.path(), "test", "")?, [a, b.clone()]);
        assert!(images(root.path(), "test", "KEEP")?.is_empty());
        assert_eq!(images(root.path(), "test", b.to_str().unwrap())?, [b]);
        assert!(images(root.path(), "missing", "")?.is_empty());
        Ok(())
    }
}
