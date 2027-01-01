use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    os::windows::process::CommandExt,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

pub(crate) fn download(url: &str, out: &Path) -> Result<()> {
    watch_download(url, out, 512 * 1024 * 1024, |_| ())
}

pub(crate) fn download_up_to(url: &str, out: &Path, bytes: u64) -> Result<()> {
    watch_download(url, out, bytes, |_| ())
}

fn watch_download(url: &str, out: &Path, most: u64, progress: impl Fn(u64)) -> Result<()> {
    let mut curl = Command::new(PathBuf::from(env::var("SystemRoot")?).join("System32/curl.exe"))
        .creation_flags(0x08000000)
        .args([
            "-q",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "-fsSL",
            "--connect-timeout",
            "30",
            "--speed-limit",
            "1024",
            "--speed-time",
            "60",
            "--max-filesize",
            &most.to_string(),
            "-o",
        ])
        .arg(out)
        .arg(url)
        .spawn()?;
    let status = loop {
        if let Some(status) = curl.try_wait()? {
            break status;
        }
        progress(fs::metadata(out).map_or(0, |file| file.len()));
        sleep(Duration::from_millis(50));
    };
    ensure!(
        status.success(),
        "Download failed. Check the repository and connection."
    );
    Ok(())
}
pub(crate) fn unpack(archive: &Path, dir: &Path) -> Result<()> {
    let mut z = zip::ZipArchive::new(fs::File::open(archive)?)?;
    ensure!(z.len() < 20000, "Too many files");
    let mut remaining = 1024_u64 * 1024 * 1024;
    for i in 0..z.len() {
        let file = z.by_index(i)?;
        if file.is_dir() {
            continue;
        }
        // enclosed_name drops a leading drive letter instead of refusing it
        ensure!(!file.name()?.contains(':'), "Unsafe archive path");
        let name = file.enclosed_name().context("Invalid archive path")?;
        let dest = dir.join(name);
        fs::create_dir_all(dest.parent().unwrap())?;
        let mut out = fs::File::create_new(&dest)?;
        let size = std::io::copy(&mut file.take(remaining + 1), &mut out)?;
        remaining = remaining.checked_sub(size).context("Archive too large")?;
    }
    Ok(())
}
fn version(s: &str) -> Result<Vec<u32>> {
    s.trim()
        .trim_start_matches('v')
        .split('.')
        .map(|n| Ok(n.parse()?))
        .collect()
}

const PACKAGE: &str = "Samarchy-win-x64.zip";

#[derive(Clone)]
pub struct Release {
    pub tag: String,
    pub size: u64,
}

/// The latest release, when it is newer than this build.
pub fn available() -> Result<Option<Release>> {
    let tmp = tempfile::tempdir()?;
    let api = tmp.path().join("release.json");
    download(
        "https://api.github.com/repos/SameerJain/samarchy/releases/latest",
        &api,
    )?;
    let release = prefs(api)?;
    let tag = release["tag_name"].as_str().context("No release tag")?;
    if version(tag)? <= version(env!("CARGO_PKG_VERSION"))? {
        return Ok(None);
    }
    let mut files = release["assets"].as_array().into_iter().flatten();
    let package = files.find(|file| file["name"] == PACKAGE);
    let size = package.and_then(|file| file["size"].as_u64());
    Ok(Some(Release {
        tag: tag.to_owned(),
        size: size.context("The new release is still being built. Try again soon.")?,
    }))
}

const AUTO: &str = "autoUpdate";

/// On unless it was turned off.
pub fn auto(settings: &Value) -> bool {
    settings[AUTO] != false
}

pub fn set_auto(on: bool) -> Result<()> {
    let path = data_dir().join("app.json");
    let mut p = prefs(&path)?;
    p[AUTO] = json!(on);
    write(path, serde_json::to_vec_pretty(&p)?)
}

/// Whether Windows says this connection has a data limit, like a phone hotspot.
pub fn metered() -> bool {
    use std::{ffi::c_void, ptr::null};
    use windows_sys::{Win32::System::Com::*, core::GUID};
    // windows-sys does not have this COM interface.
    #[repr(C)]
    struct CostManager {
        query_and_add_ref: [usize; 2],
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_cost: unsafe extern "system" fn(*mut c_void, *mut u32, *const c_void) -> i32,
    }
    const NETWORKS: GUID = GUID::from_u128(0xdcb00c01_570f_4a9b_8d69_199fdba5723b);
    const COSTS: GUID = GUID::from_u128(0xdcb00008_570f_4a9b_8d69_199fdba5723b);
    const FIXED_VARIABLE_OR_ROAMING: u32 = 0x2 | 0x4 | 0x40000;
    let mut cost = 0;
    unsafe {
        if CoInitializeEx(null(), COINIT_MULTITHREADED as u32) < 0 {
            return false;
        }
        let mut obj = std::ptr::null_mut();
        if CoCreateInstance(
            &NETWORKS,
            std::ptr::null_mut(),
            CLSCTX_ALL,
            &COSTS,
            &mut obj,
        ) >= 0
        {
            let table = &**obj.cast::<*const CostManager>();
            (table.get_cost)(obj, &mut cost, null());
            (table.release)(obj);
        }
        CoUninitialize();
    }
    cost & FIXED_VARIABLE_OR_ROAMING != 0
}

/// Reports what it is doing and how much is done, from 0 to 1.
pub fn update(root: &Path, found: Option<Release>, report: impl Fn(String, f32)) -> Result<String> {
    report("Looking for an update…".into(), 0.);
    let release = match found {
        Some(release) => Some(release),
        None => available()?,
    };
    let Some(Release { tag, size }) = release else {
        return Ok("You have the latest version".into());
    };
    ensure!(
        !root.join(".git").exists(),
        "Update this checkout with git pull --ff-only and rebuild"
    );
    let tmp = tempfile::tempdir_in(root)?;
    let url = format!("https://github.com/SameerJain/samarchy/releases/download/{tag}/{PACKAGE}");
    let zip = tmp.path().join("release.zip");
    let checksum = tmp.path().join("sha256");
    download(&format!("{url}.sha256"), &checksum)?;
    watch_download(&url, &zip, 512 * 1024 * 1024, |done| {
        let part = done as f32 / size.max(1) as f32;
        report(format!("{tag} found. Downloading…"), part.min(1.) * 0.8);
    })?;
    report("Checking the download…".into(), 0.8);
    let stage = verify(tmp.path(), &tag)?;
    let _lock = apply_lock()?;
    ensure!(
        version(&read(root.join("VERSION"))?)? == version(env!("CARGO_PKG_VERSION"))?,
        "Restart Samarchy before updating again"
    );
    install_release(root, &stage, |part| {
        report("Installing…".into(), 0.85 + part * 0.15);
    })?;
    Ok(format!("Updated to {tag}. Open Samarchy again to finish."))
}

pub const EXE: &str = "dist/Samarchy.exe";
const MANIFEST: &str = "themes/bundled.json";

/// The 2.x updater installs this app under its old name, which later updates never replace.
/// Returns the exe to run instead.
pub fn renamed(exe: &Path) -> Result<Option<PathBuf>> {
    if !exe
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("OmarchyThemeSystem.exe"))
    {
        return Ok(None);
    }
    let new = exe.with_file_name("Samarchy.exe");
    if !new.try_exists()? {
        write(&new, fs::read(exe)?)?;
    }
    Ok(Some(new))
}

fn sha256(path: &Path) -> Result<String> {
    let mut hasher = Sha256::new();
    std::io::copy(&mut fs::File::open(path)?, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()))
}

fn verify(tmp: &Path, tag: &str) -> Result<PathBuf> {
    let zip = tmp.join("release.zip");
    let digest = sha256(&zip)?;
    ensure!(
        read(tmp.join("sha256"))?.split_whitespace().next() == Some(digest.as_str()),
        "Checksum mismatch"
    );
    unpack(&zip, &tmp.join("extracted"))?;
    let stage = tmp.join("extracted/Samarchy");
    ensure!(
        version(&read(stage.join("VERSION"))?)? == version(tag)?
            && stage.join(EXE).is_file()
            && stage.join(MANIFEST).is_file(),
        "Unexpected package"
    );
    Ok(stage)
}

fn check_path(path: &Path) -> Result<()> {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    ensure!(
        fs::symlink_metadata(path)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "Linked destination: {}",
        path.display()
    );
    Ok(())
}

// A missing, extra or edited file makes the entire theme local.
fn unchanged(dir: &Path, name: &str, manifest: &Value) -> Result<bool> {
    let prefix = format!("{name}/");
    let mut expected = manifest
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| k.starts_with(&prefix))
        .count();
    if expected == 0 {
        return Ok(false);
    }
    let mut dirs = vec![dir.to_owned()];
    while let Some(folder) = dirs.pop() {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            check_path(&path)?;
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let key =
                prefix.clone() + &path.strip_prefix(dir)?.to_string_lossy().replace('\\', "/");
            if manifest[key] != sha256(&path)? {
                return Ok(false);
            }
            expected -= 1;
        }
    }
    Ok(expected == 0)
}

const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });

/// Antivirus can hold new files for a moment, so a move that fails is tried again.
pub fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let start = Instant::now();
    loop {
        match fs::rename(from, to) {
            Err(_) if start.elapsed() < PATIENCE => sleep(Duration::from_millis(100)),
            result => return result,
        }
    }
}

fn previous(root: &Path) -> PathBuf {
    root.join(EXE)
        .with_extension(format!("previous-{}", env!("CARGO_PKG_VERSION")))
}

/// Reports how much is done, from 0 to 1.
pub fn install_release(root: &Path, stage: &Path, report: impl Fn(f32)) -> Result<()> {
    for dir in ["themes", "templates", "icons", "dist"] {
        check_path(&root.join(dir))?;
    }
    let old = prefs(root.join(MANIFEST))?;
    let new = prefs(stage.join(MANIFEST))?;
    let backup = tempfile::tempdir_in(root)?;
    let mut moves = Vec::new();
    let mut theme_count = 0;
    let themes = fs::read_dir(stage.join("themes"))?.count();
    for dir in ["themes", "templates", "icons"] {
        let saved = backup.path().join(dir);
        fs::create_dir(&saved)?;
        let start = moves.len();
        for entry in fs::read_dir(stage.join(dir))? {
            let entry = entry?;
            let dest = root.join(dir).join(entry.file_name());
            let exists = dest.try_exists()?;
            if exists {
                check_path(&dest)?;
                ensure!(
                    entry.path().is_dir() == dest.is_dir(),
                    "Unexpected destination"
                );
            }
            if dir == "themes" && dest != root.join(MANIFEST) {
                report(theme_count as f32 / themes as f32);
                theme_count += 1;
                let name = entry.file_name();
                let name = name.to_str().context("Invalid theme name")?;
                ensure!(
                    entry.path().join("colors.toml").is_file()
                        && new[format!("{name}/colors.toml")].is_string(),
                    "Invalid bundled theme {name}"
                );
                if exists && !unchanged(&dest, name, &old)? {
                    continue;
                }
            } else {
                ensure!(entry.path().is_file(), "Unexpected package directory");
            }
            if exists {
                moves.push((dest.clone(), saved.join(entry.file_name())));
            }
            moves.push((entry.path(), dest));
        }
        ensure!(moves.len() > start, "Empty {dir}");
    }
    ensure!(theme_count > 0, "Missing bundled themes");
    let exe = root.join(EXE);
    check_path(&root.join("VERSION"))?;
    // A repair may have only the backup left. Keep it until there is an exe to rotate.
    if exe.try_exists()? {
        check_path(&exe)?;
        ensure!(exe.is_file(), "Expected an executable file");
        let previous = previous(root);
        if previous.try_exists()? {
            check_path(&previous)?;
            ensure!(previous.is_file(), "Unexpected backup directory");
            moves.push((previous.clone(), backup.path().join("previous.exe")));
        }
        moves.push((exe.clone(), previous));
    }
    moves.push((stage.join(EXE), exe));
    // The final rename replaces VERSION atomically. Nothing that can fail the update follows it.
    moves.push((stage.join("VERSION"), root.join("VERSION")));
    for (i, (from, to)) in moves.iter().enumerate() {
        if let Err(error) = rename(from, to) {
            let mut failures = Vec::new();
            for (src, dst) in moves[..i].iter().rev() {
                if let Err(e) = rename(dst, src) {
                    failures.push(format!("{}: {e}", src.display()));
                }
            }
            ensure!(
                failures.is_empty(),
                "Update failed ({error}). Restore from {}: {}",
                backup.keep().display(),
                failures.join(", ")
            );
            return Err(error).with_context(|| {
                format!(
                    "Nothing was changed. If you have antivirus, allow Samarchy in it and try again. Could not replace {}",
                    to.display()
                )
            });
        }
    }
    // The version just replaced is enough to go back to. Older ones only take up space.
    let saved = previous(root);
    if saved.is_file() {
        for entry in fs::read_dir(root.join("dist"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path();
            let name = entry.file_name();
            if path != saved && name.to_string_lossy().starts_with("Samarchy.previous-") {
                let _ = fs::remove_file(path);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_update_is_on_until_turned_off() {
        assert!(auto(&json!({})));
        assert!(auto(&json!({"changeDaily": true})));
        assert!(!auto(&json!({"autoUpdate": false})));
        // Only checks that asking Windows works. The answer depends on the network.
        metered();
    }

    #[test]
    fn old_named_exe_hands_over_to_the_one_updates_replace() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let old = tmp.path().join("dist/OmarchyThemeSystem.exe");
        let new = tmp.path().join(EXE);
        write(&old, "3.0")?;
        assert_eq!(renamed(&old)?, Some(new.clone()));
        assert_eq!(read(&new)?, "3.0");
        // A later update replaced only the new name.
        write(&new, "3.1")?;
        assert_eq!(renamed(&old)?, Some(new.clone()));
        assert_eq!(read(&new)?, "3.1");
        assert_eq!(renamed(&new)?, None);
        Ok(())
    }

    #[test]
    fn extra_or_deleted_wallpapers_protect_a_theme_even_if_colors_match() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        write(dir.join("colors.toml"), "stock")?;
        let hash = sha256(&dir.join("colors.toml"))?;
        let mut manifest = json!({"theme/colors.toml":hash});
        assert!(!unchanged(dir, "theme", &json!({}))?);
        write(dir.join("backgrounds/extra.jpg"), "stock")?;
        assert!(!unchanged(dir, "theme", &manifest)?);
        manifest["theme/backgrounds/extra.jpg"] = json!(hash);
        assert!(unchanged(dir, "theme", &manifest)?);
        fs::remove_file(dir.join("backgrounds/extra.jpg"))?;
        assert!(!unchanged(dir, "theme", &manifest)?);
        Ok(())
    }

    #[test]
    fn verified_update_rolls_back_on_locked_version_then_preserves_local_themes() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;

        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("install");
        let files = [
            EXE,
            "templates/test.tpl",
            "icons/test.ico",
            "themes/stock/colors.toml",
        ];
        for path in files {
            write(root.join(path), "old")?;
        }
        write(root.join("VERSION"), "v2.1.0")?;
        let hash = sha256(&root.join(EXE))?;
        let old = json!({"stock/colors.toml":hash, "edited/colors.toml":hash});
        write(root.join(MANIFEST), old.to_string())?;
        write(root.join("themes/edited/colors.toml"), "my edits")?;
        write(root.join("themes/community/colors.toml"), "custom")?;
        write(
            root.join("themes/community/windows.json"),
            r#"{"source":"github"}"#,
        )?;

        let zip = tmp.path().join("release.zip");
        let mut z = zip::ZipWriter::new(fs::File::create(&zip)?);
        let hash = format!("{:x}", Sha256::digest(b"new"));
        let new = json!({"stock/colors.toml":hash, "edited/colors.toml":hash,
            "community/colors.toml":hash, "fresh/colors.toml":hash});
        for path in files.into_iter().chain([
            "themes/edited/colors.toml",
            "themes/community/colors.toml",
            "themes/fresh/colors.toml",
            MANIFEST,
            "VERSION",
        ]) {
            z.start_file(
                format!("Samarchy/{path}"),
                zip::write::SimpleFileOptions::default(),
            )?;
            match path {
                MANIFEST => z.write_all(new.to_string().as_bytes())?,
                "VERSION" => z.write_all(b"v2.2.0")?,
                _ => z.write_all(b"new")?,
            }
        }
        drop(z.finish()?);
        let checksum = tmp.path().join("sha256");
        write(&checksum, "wrong")?;
        assert!(
            verify(tmp.path(), "v2.2.0")
                .unwrap_err()
                .to_string()
                .contains("Checksum mismatch")
        );
        assert!(!tmp.path().join("extracted").exists());
        write(&checksum, format!("{}  release.zip", sha256(&zip)?))?;
        let stage = verify(tmp.path(), "v2.2.0")?;

        // A same-version reinstall already saved a previous executable.
        write(previous(&root), "older")?;
        let ancient = root.join("dist/Samarchy.previous-3.0.1");
        write(&ancient, "ancient")?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(root.join("VERSION"))?;
        let error = install_release(&root, &stage, |_| ()).unwrap_err();
        assert!(
            error.to_string().contains("antivirus") && error.to_string().ends_with("VERSION"),
            "{error:#}"
        );
        for path in files {
            assert_eq!(read(root.join(path))?, "old");
        }
        assert_eq!(read(previous(&root))?, "older");
        assert!(ancient.is_file());
        assert_eq!(read(root.join("VERSION"))?, "v2.1.0");
        assert_eq!(prefs(root.join(MANIFEST))?, old);
        assert!(!root.join("themes/fresh").exists());

        // Antivirus lets go of a new file after a moment.
        let held = std::thread::spawn(move || {
            sleep(PATIENCE / 2);
            drop(lock)
        });
        install_release(&root, &stage, |_| ())?;
        held.join().unwrap();
        for path in files {
            assert_eq!(read(root.join(path))?, "new");
        }
        assert_eq!(read(previous(&root))?, "old");
        assert!(!ancient.exists());
        assert_eq!(read(root.join("VERSION"))?, "v2.2.0");
        assert_eq!(prefs(root.join(MANIFEST))?, new);
        assert_eq!(read(root.join("themes/fresh/colors.toml"))?, "new");
        assert_eq!(read(root.join("themes/edited/colors.toml"))?, "my edits");
        assert_eq!(read(root.join("themes/community/colors.toml"))?, "custom");
        assert!(root.join("themes/community/windows.json").is_file());

        // Reinstall after a missing executable without losing the existing backup.
        fs::remove_file(root.join(EXE))?;
        let repair = tmp.path().join("repair");
        unpack(&zip, &repair)?;
        install_release(&root, &repair.join("Samarchy"), |_| ())?;
        assert_eq!(read(root.join(EXE))?, "new");
        assert_eq!(read(previous(&root))?, "old");
        Ok(())
    }

    #[test]
    #[ignore = "requires the packaged Windows release"]
    fn packaged_release_installs_in_sandbox() -> Result<()> {
        let zip =
            PathBuf::from(env::var_os("SAMARCHY_RELEASE_ZIP").context("Missing release ZIP")?);
        let tmp = tempfile::tempdir()?;
        fs::copy(&zip, tmp.path().join("release.zip"))?;
        fs::copy(zip.with_extension("zip.sha256"), tmp.path().join("sha256"))?;
        let stage = verify(tmp.path(), env!("CARGO_PKG_VERSION"))?;
        let root = tmp.path().join("installed");
        for path in [
            EXE,
            "VERSION",
            "themes/local/colors.toml",
            "templates/test.tpl",
            "icons/test.ico",
        ] {
            write(root.join(path), "old")?;
        }
        // Updates trust this list to tell which themes someone edited.
        let manifest = prefs(stage.join(MANIFEST))?;
        for entry in fs::read_dir(stage.join("themes"))? {
            let dir = entry?.path();
            let name = dir.file_name().unwrap().to_string_lossy();
            assert!(
                dir.is_file() || unchanged(&dir, &name, &manifest)?,
                "{name}"
            );
        }
        install_release(&root, &stage, |_| ())?;
        assert_eq!(read(root.join("themes/local/colors.toml"))?, "old");
        assert_eq!(
            read(root.join("VERSION"))?.trim_start_matches('v'),
            env!("CARGO_PKG_VERSION")
        );
        assert!(root.join(EXE).metadata()?.len() > 0);
        assert_eq!(
            palette::load(&root.join("themes/nord"))?["background"],
            "#2e3440"
        );
        Ok(())
    }

    fn archive(dir: &Path, names: &[&str]) -> Result<PathBuf> {
        let path = dir.join("a.zip");
        let mut z = zip::ZipWriter::new(fs::File::create(&path)?);
        for name in names {
            z.start_file(*name, zip::write::SimpleFileOptions::default())?;
            z.write_all(b"x")?;
        }
        z.finish()?;
        Ok(path)
    }

    #[test]
    fn unpack_rejects_escapes() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let out = tmp.path().join("out");
        let zip = archive(tmp.path(), &["r/old/colors.toml", "r/colors.toml"])?;
        unpack(&zip, &out)?;
        assert!(out.join("r/colors.toml").is_file());
        for bad in ["../colors.toml", "a:b/colors.toml", "C:/colors.toml"] {
            let zip = archive(tmp.path(), &[bad])?;
            assert!(unpack(&zip, &tmp.path().join("bad")).is_err(), "{bad}");
        }
        assert!(!tmp.path().join("colors.toml").exists());
        assert!(version("v2.10.0")? > version("2.9.9\n")?);
        Ok(())
    }
}
