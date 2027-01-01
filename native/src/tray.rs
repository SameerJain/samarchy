use crate::{
    check, daily, desktop,
    picker::{self, opening_card},
    splash::Splash,
    updates,
};
use anyhow::{Result, ensure};
use chrono::{Local, NaiveDateTime};
use rand::seq::IteratorRandom;
use serde_json::Value;
use std::{
    env,
    ffi::{OsStr, OsString, c_void},
    fs, io,
    os::windows::{ffi::OsStrExt, io::AsRawHandle},
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    thread,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{
            Com::*,
            LibraryLoader::GetModuleHandleW,
            Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE, WaitForInputIdle},
        },
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{GUID, w},
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NAME: &str = "Samarchy";
const ID: &str = "Samarchy";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Samarchy";
const CLASS: *const u16 = w!("SamarchyTray");
// Pre-rebrand registration, cleaned up once by the new app.
const OLD_ID: &str = "OmarchyThemeSystem";
const OLD_UNINSTALL: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\OmarchyThemeSystem";
const OLD_CLASS: *const u16 = w!("OmarchyThemeSystemTray");
const OLD_NAME: &str = "Omarchy Theme System for Windows";
const CALLBACK: u32 = WM_APP + 1;
const UPDATE: u32 = WM_APP + 2;
const INSTALLED: WPARAM = 1;
static INSTALLING: AtomicBool = AtomicBool::new(false);
static NEW_VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
const RANDOM: &str = "randomizeOnStartup";

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn command_line(exe: &Path, flag: &str) -> OsString {
    let mut cmd = OsString::from("\"");
    cmd.push(exe);
    cmd.push("\" ");
    cmd.push(flag);
    cmd
}

fn allow_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The folder this app was last started from, unless it is a source checkout.
pub fn installed() -> Option<PathBuf> {
    for subkey in [UNINSTALL, OLD_UNINSTALL] {
        let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(subkey) else {
            continue;
        };
        let Ok(root) = key.get_value::<OsString, _>("InstallLocation") else {
            continue;
        };
        let root = PathBuf::from(root);
        if root.join("VERSION").is_file() && !root.join(".git").exists() {
            return Some(root);
        }
    }
    None
}

/// Closes a running tray app and picker, then waits for both to exit.
pub fn close() -> Result<()> {
    unsafe {
        for hwnd in [
            FindWindowW(CLASS, null()),
            FindWindowW(OLD_CLASS, null()),
            FindWindowW(null(), wide(NAME).as_ptr()),
            FindWindowW(null(), wide(OLD_NAME).as_ptr()),
        ] {
            if !hwnd.is_null() {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        for _ in 0..100 {
            let mut busy = false;
            for class in [CLASS, OLD_CLASS] {
                let mutex = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, class);
                if !mutex.is_null() {
                    busy = true;
                    CloseHandle(mutex);
                }
            }
            if !busy {
                // The picker can outlive the tray app while its window closes.
                busy = picker::is_open();
            }
            if !busy {
                return Ok(());
            }
            thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    anyhow::bail!("Samarchy is still busy. Exit it from the tray and run the installer again")
}

pub fn startup(on: bool) -> Result<()> {
    if env::var_os("SAMARCHY_TEST").is_some() {
        return Ok(());
    }
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    allow_missing(key.delete_value(OLD_ID))?;
    if on {
        key.set_value(ID, &command_line(&env::current_exe()?, "--startup"))?;
    } else {
        allow_missing(key.delete_value(ID))?;
    }
    Ok(())
}

/// Points an existing startup entry, including one from 2.x, at this exe.
fn migrate_startup(hkcu: &RegKey, exe: &Path) -> Result<()> {
    let (run, _) = hkcu.create_subkey(RUN)?;
    if run.get_raw_value(OLD_ID).is_ok() {
        // Task Manager keeps its on/off choice by entry name, so carry it over.
        let (approved, _) = hkcu.create_subkey(APPROVED)?;
        if let Ok(choice) = approved.get_raw_value(OLD_ID) {
            approved.set_raw_value(ID, &choice)?;
        }
    } else if run.get_raw_value(ID).is_err() {
        return Ok(());
    }
    run.set_value(ID, &command_line(exe, "--startup"))?;
    allow_missing(run.delete_value(OLD_ID))?;
    Ok(())
}

fn shortcut_path() -> Result<PathBuf> {
    Ok(crate::known_folder(CSIDL_PROGRAMS)?.join("Samarchy.lnk"))
}

// windows-sys exposes the ShellLink class but not its COM interface methods.
fn shortcut(exe: &Path) -> Result<()> {
    type Ptr = *mut c_void;
    type SetString = unsafe extern "system" fn(Ptr, *const u16) -> i32;
    #[repr(C)]
    struct Unknown {
        query: unsafe extern "system" fn(Ptr, *const GUID, *mut Ptr) -> i32,
        add_ref: usize,
        release: unsafe extern "system" fn(Ptr) -> u32,
    }
    #[repr(C)]
    struct ShellLinkW {
        base: Unknown,
        get_path_through_get_description: [usize; 4],
        set_description: SetString,
        get_directory: usize,
        set_directory: SetString,
        get_arguments_through_resolve: [usize; 10],
        set_path: SetString,
    }
    #[repr(C)]
    struct PersistFile {
        base: Unknown,
        get_class_id_dirty_load: [usize; 3],
        save: unsafe extern "system" fn(Ptr, *const u16, i32) -> i32,
    }
    const LINK: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
    const FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
    fn check(hr: i32) -> Result<()> {
        ensure!(hr >= 0, "Start menu shortcut failed ({hr:#x})");
        Ok(())
    }
    let path = shortcut_path()?;
    unsafe {
        check(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32))?;
        let mut link = null_mut();
        let mut file = null_mut();
        let result = (|| {
            check(CoCreateInstance(
                &ShellLink,
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &LINK,
                &mut link,
            ))?;
            let v = &**link.cast::<*const ShellLinkW>();
            check((v.set_path)(link, wide(exe).as_ptr()))?;
            check((v.set_directory)(
                link,
                wide(exe.parent().unwrap()).as_ptr(),
            ))?;
            check((v.set_description)(link, wide(NAME).as_ptr()))?;
            check((v.base.query)(link, &FILE, &mut file))?;
            let f = &**file.cast::<*const PersistFile>();
            check((f.save)(file, wide(path).as_ptr(), 1))
        })();
        for obj in [file, link] {
            if !obj.is_null() {
                ((**obj.cast::<*const Unknown>()).release)(obj);
            }
        }
        CoUninitialize();
        result
    }
}

fn register(root: &Path) -> Result<()> {
    let exe = env::current_exe()?;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(UNINSTALL)?;
    let version = crate::read(root.join("VERSION")).unwrap_or_default();
    key.set_value("DisplayName", &NAME)?;
    key.set_value("DisplayIcon", &exe.as_os_str())?;
    key.set_value("Publisher", &NAME)?;
    key.set_value("DisplayVersion", &version.trim().trim_start_matches('v'))?;
    key.set_value("InstallLocation", &root.as_os_str())?;
    key.set_value("UninstallString", &command_line(&exe, "--uninstall"))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    migrate_startup(&RegKey::predef(HKEY_CURRENT_USER), &exe)?;
    shortcut(&exe)?;
    // One-time cleanup of the pre-rebrand registration.
    let _ = allow_missing(RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(OLD_UNINSTALL));
    let _ = allow_missing(fs::remove_file(
        crate::known_folder(CSIDL_PROGRAMS)?.join("Omarchy Theme System.lnk"),
    ));
    Ok(())
}

fn uninstall(root: &Path) -> Result<()> {
    let prompt = w!(
        "Remove Samarchy from the Start menu, startup and Apps & features?\n\nYour current look stays. To put back your original look first, use Restore originals in the picker."
    );
    unsafe {
        if MessageBoxW(null_mut(), prompt, wide(NAME).as_ptr(), MB_OKCANCEL) != IDOK {
            return Ok(());
        }
        let hwnd = FindWindowW(CLASS, null());
        if !hwnd.is_null() {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
    startup(false)?;
    allow_missing(fs::remove_file(shortcut_path()?))?;
    allow_missing(fs::remove_file(
        crate::known_folder(CSIDL_PROGRAMS)?.join("Omarchy Theme System.lnk"),
    ))?;
    allow_missing(RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(UNINSTALL))?;
    allow_missing(RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(OLD_UNINSTALL))?;
    let done = format!("Done. You can now delete the folder:\n{}", root.display());
    unsafe {
        MessageBoxW(null_mut(), wide(done).as_ptr(), wide(NAME).as_ptr(), MB_OK);
    }
    Command::new(
        env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("explorer.exe"),
    )
    .arg(root)
    .spawn()?;
    Ok(())
}

/// Keeps the loading card up until the picker's own process shows its card in the same place.
fn open_picker(_card: Option<Splash>) -> Result<()> {
    let child = Command::new(env::current_exe()?).arg("--picker").spawn()?;
    unsafe { WaitForInputIdle(child.as_raw_handle(), 5000) };
    Ok(())
}

fn current(p: &Value) -> Option<&str> {
    match &p["theme"] {
        Value::Array(a) if a.len() == 1 => a[0].as_str(),
        theme => theme.as_str(),
    }
}

fn random_theme<'a>(themes: &'a [Value], selected: Option<&str>) -> Option<&'a Value> {
    themes
        .iter()
        .filter(|t| t["name"].as_str().is_some_and(|n| Some(n) != selected))
        .choose(&mut rand::thread_rng())
}

fn title(t: &Value) -> &str {
    t["displayName"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| t["name"].as_str().unwrap_or_default())
}

fn due(p: &Value, now: NaiveDateTime, login: bool) -> bool {
    let at_login = login && p[RANDOM] == true && p[daily::ON] != true;
    at_login || daily::due(p, now)
}

enum Job {
    Theme(String, String),
    /// True when the user just asked for it, false when it was scheduled.
    Random(bool),
    Preinstall,
}

fn settings() -> Result<Value> {
    crate::prefs(crate::data_dir().join("app.json"))
}

fn save(p: &Value) -> Result<()> {
    crate::write(
        crate::data_dir().join("app.json"),
        serde_json::to_vec_pretty(p)?,
    )
}

fn schedule(tx: &Sender<Job>, login: bool) -> Result<()> {
    let mut p = settings()?;
    let now = Local::now().naive_local();
    if due(&p, now, login) {
        if p[daily::ON] == true {
            p[daily::LAST] = daily::day(&p, now).into();
            save(&p)?;
        }
        tx.send(Job::Random(false))?;
    }
    Ok(())
}

fn toggle(key: &str, tx: &Sender<Job>) -> Result<()> {
    let mut p = settings()?;
    let on = p[key] != true;
    if on {
        startup(true)?;
    }
    p[key] = on.into();
    if key == daily::ON && on {
        p[daily::LAST] = daily::day(&p, Local::now().naive_local()).into();
    }
    save(&p)?;
    if key == daily::ON && on {
        tx.send(Job::Random(true))?;
    }
    Ok(())
}

fn apply(root: &Path, hwnd: HWND, job: Job) -> Result<()> {
    let preinstall = matches!(job, Job::Preinstall);
    let scheduled = matches!(job, Job::Random(false));
    let (name, label) = match job {
        Job::Theme(name, label) => (name, label),
        _ => {
            let p = crate::prefs(crate::data_dir().join("picker.json"))?;
            let selected = current(&p);
            if preinstall {
                (selected.unwrap_or("tokyo-night").to_owned(), String::new())
            } else {
                let mut themes = crate::themes(root)?;
                let favorites = crate::prefs(crate::data_dir().join("favorites.json"))?;
                if favorites["$random"] == true {
                    themes.retain(|t| favorites[t["name"].as_str().unwrap()] == true);
                    ensure!(
                        !themes.is_empty(),
                        "Star a theme or turn off favorites-only random in Manage"
                    );
                }
                let Some(t) = random_theme(&themes, selected) else {
                    return Ok(());
                };
                (t["name"].as_str().unwrap().to_owned(), title(t).to_owned())
            }
        }
    };
    let mut _splash = None;
    if preinstall {
        notify(hwnd, "Pre-installing all theme assets...");
    } else if scheduled {
        notify(hwnd, &format!("Applying {label}..."));
    } else {
        _splash = Some(Splash::new(&format!("Applying {label}…")));
    }
    crate::apply_saved(root, &name, preinstall)?;
    if preinstall {
        notify(hwnd, "Pre-install finished");
    } else {
        notify(hwnd, &format!("{label} applied"));
    }
    Ok(())
}

fn menu(hwnd: HWND, root: &Path, tx: &Sender<Job>) -> Result<()> {
    let themes = crate::themes(root)?;
    let picker_prefs = crate::prefs(crate::data_dir().join("picker.json")).unwrap_or_default();
    let selected = current(&picker_prefs);
    let p = settings().unwrap_or_default();
    let enabled = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .and_then(|k| k.get_raw_value(ID))
        .is_ok();

    struct Menu(HMENU);
    impl Drop for Menu {
        fn drop(&mut self) {
            unsafe {
                DestroyMenu(self.0);
            }
        }
    }
    fn item(menu: HMENU, id: usize, label: &str, flags: u32) -> Result<()> {
        ensure!(
            unsafe { AppendMenuW(menu, flags, id, wide(label).as_ptr()) } != 0,
            "Cannot append tray menu item"
        );
        Ok(())
    }
    let checked = |on| if on { MF_CHECKED } else { MF_UNCHECKED };
    let m = Menu(unsafe { CreatePopupMenu() });
    item(m.0, 1, "Open picker", 0)?;
    item(m.0, 2, "Random theme", 0)?;
    for (section, label) in crate::palette::SECTIONS {
        let mut sub: HMENU = null_mut();
        for (i, t) in themes.iter().enumerate() {
            if t["section"] != section {
                continue;
            }
            let Some(name) = t["name"].as_str() else {
                continue;
            };
            if sub.is_null() {
                let child = Menu(unsafe { CreatePopupMenu() });
                ensure!(!child.0.is_null(), "Cannot create theme menu");
                item(m.0, child.0 as usize, label, MF_POPUP)?;
                sub = child.0;
                std::mem::forget(child); // Parent now owns this submenu.
            }
            item(
                sub,
                10 + i,
                &title(t).replace('&', "&&"),
                checked(Some(name) == selected),
            )?;
        }
    }
    item(m.0, 0, "", MF_SEPARATOR)?;
    item(m.0, 3, "Start with Windows", checked(enabled))?;
    item(
        m.0,
        4,
        "Random theme at startup",
        checked(p[RANDOM] == true),
    )?;
    item(
        m.0,
        5,
        &format!("Change theme daily at {}", daily::clock(daily::time(&p))),
        checked(p[daily::ON] == true),
    )?;
    item(m.0, 8, "Update automatically", checked(updates::auto(&p)))?;
    item(m.0, 6, "Pre-install all themes", 0)?;
    item(m.0, 9, "Report a problem", 0)?;
    item(m.0, 0, "", MF_SEPARATOR)?;
    item(m.0, 7, "Exit", 0)?;
    let choice = unsafe {
        SetMenuDefaultItem(m.0, 1, 0);
        let mut pos = POINT::default();
        GetCursorPos(&mut pos);
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            m.0,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pos.x,
            pos.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        id
    };
    match choice {
        0 => (),
        1 => open_picker(opening_card())?,
        2 => tx.send(Job::Random(true))?,
        3 => startup(!enabled)?,
        4 => toggle(RANDOM, tx)?,
        5 => toggle(daily::ON, tx)?,
        6 => tx.send(Job::Preinstall)?,
        7 => unsafe { PostQuitMessage(0) },
        8 => updates::set_auto(!updates::auto(&p))?,
        9 => unsafe {
            let url = wide(check::report_url(&check::report()?));
            let (open, none) = (w!("open"), null());
            ShellExecuteW(null_mut(), open, url.as_ptr(), none, none, SW_SHOWNORMAL);
        },
        id => {
            let t = &themes[id as usize - 10];
            tx.send(Job::Theme(
                t["name"].as_str().unwrap().to_owned(),
                title(t).to_owned(),
            ))?;
        }
    }
    Ok(())
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}

fn fill(buf: &mut [u16], text: &str) {
    let n = buf.len() - 1;
    for (dest, ch) in buf[..n].iter_mut().zip(text.encode_utf16()) {
        *dest = ch;
    }
}

fn notify(hwnd: HWND, text: &str) {
    let mut data = icon_data(hwnd);
    data.uFlags = NIF_INFO;
    fill(&mut data.szInfoTitle, "Samarchy");
    fill(&mut data.szInfo, text);
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_CLOSE {
            PostQuitMessage(0);
            return 0;
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

/// Looks for a new version every few hours. Installs it when that is allowed, or else says so once.
fn keep_updated(root: &Path, hwnd: usize) {
    let minutes = |n: u64| std::time::Duration::from_secs(n * 60);
    let post = |what| unsafe { PostMessageW(hwnd as HWND, UPDATE, what, 0) };
    loop {
        let found = updates::available();
        if let Ok(Some(release)) = &found {
            // Never under an open window. It has its own Update button, and a switch for this.
            while picker::is_open() {
                thread::sleep(std::time::Duration::from_secs(5));
            }
            let automatic = updates::auto(&settings().unwrap_or_default())
                && !root.join(".git").exists()
                && !updates::metered();
            let installing = |_, part| INSTALLING.store(part > 0.8, Relaxed);
            let done =
                automatic && updates::update(root, Some(release.clone()), installing).is_ok();
            INSTALLING.store(false, Relaxed);
            if done {
                while picker::is_open() {
                    thread::sleep(std::time::Duration::from_secs(5));
                }
                post(INSTALLED);
                return;
            }
            if NEW_VERSION.set(release.tag.clone()).is_ok() {
                post(0);
            }
        }
        // Right after signing in there is often no internet yet.
        thread::sleep(minutes(if found.is_err() { 10 } else { 6 * 60 }));
    }
}

fn run_tray(root: &Path, login: bool, updated: bool, card: Option<Splash>) -> Result<()> {
    unsafe {
        // Without this Windows stretches the menu and it looks blurry on scaled displays.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: CLASS,
            lpfnWndProc: Some(window_proc),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let hwnd = CreateWindowExW(
            0,
            CLASS,
            // Tells a newer Samarchy that this one is outdated.
            wide(VERSION).as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let mut icon = icon_data(hwnd);
        icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        icon.uCallbackMessage = CALLBACK;
        icon.hIcon = LoadIconW(instance, 1 as *const u16);
        if icon.hIcon.is_null() {
            icon.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        fill(&mut icon.szTip, "Samarchy");
        let taskbar = RegisterWindowMessageW(w!("TaskbarCreated"));
        let result = thread::scope(|scope| -> Result<()> {
            ensure!(
                SetTimer(hwnd, 1, 60_000, None) != 0,
                "Cannot start daily timer"
            );
            let mut visible = Shell_NotifyIconW(NIM_ADD, &icon) != 0;
            let (tx, rx) = mpsc::channel();
            let handle = hwnd as usize;
            // Drain outstanding applies before the window and mutex are released.
            scope.spawn(move || {
                for job in rx {
                    if let Err(e) = apply(root, handle as HWND, job) {
                        notify(handle as HWND, &format!("{e:#}"));
                    }
                }
            });
            let updating = root.to_owned();
            thread::spawn(move || keep_updated(&updating, handle));
            let initial = if updated {
                notify(hwnd, &format!("Updated to {VERSION}"));
                Ok(())
            } else if login {
                schedule(&tx, true)
            } else {
                open_picker(card)
            };
            if let Err(e) = initial {
                notify(hwnd, &format!("{e:#}"));
            }
            let mut msg = MSG::default();
            loop {
                match GetMessageW(&mut msg, null_mut(), 0, 0) {
                    -1 => return Err(io::Error::last_os_error().into()),
                    0 => return Ok(()),
                    _ => (),
                }
                let result = match msg.message {
                    CALLBACK if msg.lParam as u32 == WM_LBUTTONDBLCLK => {
                        open_picker(opening_card())
                    }
                    CALLBACK if msg.lParam as u32 == WM_RBUTTONUP => menu(hwnd, root, &tx),
                    WM_TIMER if msg.wParam == 1 => {
                        if !visible {
                            visible = Shell_NotifyIconW(NIM_ADD, &icon) != 0;
                        }
                        thread::spawn(move || {
                            let problems = check::timed();
                            if !problems.is_empty() {
                                notify(handle as HWND, &problems.join("\n"));
                            }
                        });
                        schedule(&tx, false)
                    }
                    UPDATE if msg.wParam == INSTALLED => {
                        // The new version closes this one.
                        Command::new(root.join(updates::EXE))
                            .arg("--updated")
                            .spawn()
                            .map(|_| ())
                            .map_err(Into::into)
                    }
                    UPDATE => {
                        let tag = NEW_VERSION.get().map_or("", |s| s);
                        notify(
                            hwnd,
                            &format!("{tag} is available. Open the picker and press Update found."),
                        );
                        Ok(())
                    }
                    id if taskbar != 0 && id == taskbar => {
                        visible = Shell_NotifyIconW(NIM_ADD, &icon) != 0;
                        Ok(())
                    }
                    _ => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                        Ok(())
                    }
                };
                if let Err(e) = result {
                    notify(hwnd, &format!("{e:#}"));
                }
            }
        });
        Shell_NotifyIconW(NIM_DELETE, &icon);
        // Stopping halfway would leave a mix of two versions.
        while INSTALLING.load(Relaxed) {
            thread::sleep(std::time::Duration::from_millis(50));
        }
        DestroyWindow(hwnd);
        UnregisterClassW(CLASS, instance);
        result
    }
}

/// An update can replace the exe while the old tray app keeps running.
fn outdated_tray() -> bool {
    let mut title = [0; 32];
    unsafe {
        let hwnd = FindWindowW(CLASS, null());
        let length = GetWindowTextW(hwnd, title.as_mut_ptr(), 32) as usize;
        !hwnd.is_null() && String::from_utf16_lossy(&title[..length]) != VERSION
    }
}

pub fn start(root: &Path, mut card: Option<Splash>) -> Result<()> {
    if env::var_os("SAMARCHY_TEST").is_some() {
        return Ok(());
    }
    if env::args_os().skip(1).any(|a| a == "--uninstall") {
        return uninstall(root);
    }
    let login = env::args_os().skip(1).any(|a| a == "--startup");
    let restart = env::args_os().skip(1).any(|a| a == "--restart");
    // After an automatic update only the tray app restarts, without opening anything.
    let updated = env::args_os().skip(1).any(|a| a == "--updated");
    if updated {
        // The old one first finishes the theme change it is working on.
        let _ = (0..12).any(|_| close().is_ok());
    } else if restart || !login && outdated_tray() {
        card = card.or_else(|| Some(Splash::new("Restarting Samarchy…")));
        // If the old app hangs, still open the picker.
        let _ = close();
    }
    let mutex = unsafe { CreateMutexW(null(), 0, CLASS) };
    if mutex.is_null() {
        return Err(io::Error::last_os_error().into());
    }
    let result = if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if login || updated {
            Ok(())
        } else {
            open_picker(card)
        }
    } else {
        // In the background, so the picker does not wait for the Start menu and registry.
        let registered = root.to_owned();
        thread::spawn(move || {
            if let Err(e) = register(&registered) {
                eprintln!("Samarchy registration failed: {e:#}");
            }
            if let Err(e) = desktop::follow_renamed_wallpaper(&registered) {
                eprintln!("Cannot update the wallpaper: {e:#}");
            }
        });
        run_tray(root, login, updated, card)
    };
    unsafe {
        CloseHandle(mutex);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn daily_wins_over_login() {
        let now: NaiveDateTime = "2026-12-31T12:00:00".parse().unwrap();
        let p =
            json!({"changeDaily": true, "randomizeOnStartup": true, "lastDailyDate": "2026-12-31"});
        assert!(!due(&p, now, true));
        let login = json!({"randomizeOnStartup": true});
        assert!(!due(&login, now, false));
        assert!(due(&login, now, true));
        assert!(!due(&json!({}), now, true));
    }

    #[test]
    fn random_excludes_legacy_selection_and_handles_no_alternative() {
        let p = json!({"theme": ["tokyo-night"]});
        let themes = [
            json!({"name":"tokyo-night"}),
            json!({"name":"ibm", "displayName":"IBM"}),
        ];
        assert_eq!(current(&p), Some("tokyo-night"));
        assert_eq!(current(&json!({"theme":"ibm"})), Some("ibm"));
        assert_eq!(current(&json!({"theme":["a","b"]})), None);
        assert!(random_theme(&themes[..1], current(&p)).is_none());
        assert_eq!(title(random_theme(&themes, current(&p)).unwrap()), "IBM");
    }

    #[test]
    fn startup_entry_follows_the_app_only_when_there_is_one() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let hkcu = RegKey::load_app_key(tmp.path().join("hive"), true)?;
        let exe = Path::new(r"C:\Samarchy\Samarchy.exe");
        let entry = r#""C:\Samarchy\Samarchy.exe" --startup"#;
        let run = hkcu.create_subkey(RUN)?.0;
        let approved = hkcu.create_subkey(APPROVED)?.0;

        migrate_startup(&hkcu, exe)?;
        assert!(run.get_raw_value(ID).is_err());

        run.set_value(OLD_ID, &r#""C:\Old\OmarchyThemeSystem.exe" --startup"#)?;
        approved.set_value(OLD_ID, &"off in Task Manager")?;
        migrate_startup(&hkcu, exe)?;
        assert_eq!(run.get_value::<String, _>(ID)?, entry);
        assert!(run.get_raw_value(OLD_ID).is_err());
        assert_eq!(approved.get_value::<String, _>(ID)?, "off in Task Manager");

        run.set_value(ID, &r#""C:\Moved\OmarchyThemeSystem.exe" --startup"#)?;
        migrate_startup(&hkcu, exe)?;
        assert_eq!(run.get_value::<String, _>(ID)?, entry);
        Ok(())
    }

    #[test]
    fn registry_commands_quote_only_the_executable() {
        let exe = Path::new(r"C:\My Apps\Samarchy.exe");
        assert_eq!(
            command_line(exe, "--startup"),
            r#""C:\My Apps\Samarchy.exe" --startup"#
        );
        assert_eq!(
            command_line(exe, "--uninstall"),
            r#""C:\My Apps\Samarchy.exe" --uninstall"#
        );
    }
}
