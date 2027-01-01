use super::*;
use crate::updates::{download, unpack};

struct Source {
    url: String,
    archive: String,
    folder: PathBuf,
    name: String,
}

fn source(url: &str) -> Result<Source> {
    let url = url
        .trim()
        .split(['?', '#'])
        .next()
        .unwrap()
        .trim_end_matches('/');
    let re = regex::Regex::new(
        r"(?-u)^https://github\.com/([\w-]+)/([\w-][\w.-]*?)(?:\.git)?(?:/tree/([\w.-]+)((?:/[\w.-]+)*))?$",
    )?;
    let parts = re
        .captures(url)
        .context("Enter a GitHub repository or /tree/branch/folder URL")?;
    ensure!(
        !parts[2].ends_with('.') && url.split('/').all(|s| !s.ends_with('.') && s != ".."),
        "Invalid GitHub path"
    );
    let repo = &parts[2];
    let branch = parts.get(3).map_or("HEAD", |m| m.as_str());
    let folder = PathBuf::from(
        parts
            .get(4)
            .map_or("", |m| m.as_str().trim_start_matches('/')),
    );
    let slug = folder
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(repo)
        .to_ascii_lowercase();
    let name = slug
        .trim_start_matches("samarchy-")
        .trim_start_matches("omarchy-")
        .trim_end_matches("-theme")
        .trim_end_matches(".theme");
    let device = regex::Regex::new(r"^(con|prn|aux|nul|com[0-9]|lpt[0-9])(\.|$)")?;
    ensure!(
        !name.is_empty()
            && !name.starts_with('.')
            && !name.ends_with('.')
            && !device.is_match(name),
        "Invalid theme name"
    );
    Ok(Source {
        url: url.to_owned(),
        archive: format!(
            "https://github.com/{}/{repo}/archive/{branch}.zip",
            &parts[1]
        ),
        folder,
        name: name.to_owned(),
    })
}

fn palette_file(base: &Path, explicit: bool) -> Result<PathBuf> {
    let mut pending = vec![base.to_owned()];
    let mut found = None;
    while let Some(dir) = pending.pop() {
        if let Some(file) = ["colors.toml", "alacritty.toml"]
            .map(|f| dir.join(f))
            .into_iter()
            .find(|f| f.is_file())
        {
            if dir == base {
                return Ok(file);
            }
            ensure!(
                found.is_none(),
                "Multiple themes found. Paste a GitHub /tree/branch/folder URL."
            );
            found = Some(file);
        } else if !explicit {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    pending.push(entry.path());
                }
            }
        }
    }
    found.context("No colors.toml or alacritty.toml in the selected theme")
}

/// A tiny file can unpack to a huge picture. An 8K wallpaper is 33 million pixels.
fn check_image(path: &Path) -> Result<()> {
    let size = image::ImageReader::open(path)?
        .with_guessed_format()?
        .into_dimensions();
    let fits = match size {
        Ok((w, h)) => u64::from(w) * u64::from(h) <= 50_000_000,
        // Damaged ones are left out later, and BMP files are never opened here.
        Err(e) => !matches!(e, image::ImageError::Limits(_)),
    };
    ensure!(
        fits && path.metadata()?.len() <= 64 * 1024 * 1024,
        "The picture {} is too large",
        path.file_name().unwrap_or_default().to_string_lossy()
    );
    Ok(())
}

fn stage(dir: &Path, src: &Source) -> Result<PathBuf> {
    let mut entries = fs::read_dir(dir.join("extracted"))?;
    let repo = entries.next().context("Empty archive")??.path();
    ensure!(
        repo.is_dir() && entries.next().is_none(),
        "Expected a single repository"
    );
    let file = palette_file(&repo.join(&src.folder), !src.folder.as_os_str().is_empty())?;
    let from = file.parent().unwrap();
    let dest = dir.join("ready").join(&src.name);
    fs::create_dir_all(&dest)?;
    ensure!(file.metadata()?.len() <= 1024 * 1024, "Palette too large");
    fs::copy(&file, dest.join("colors.toml"))?;
    // neovim.lua is code and vscode.json picks an extension to install, so both stay behind.
    for item in ["light.mode", "preview.png", "chromium.theme", "btop.theme"] {
        if from.join(item).is_file() {
            if item == "preview.png" {
                check_image(&from.join(item))?;
            } else {
                ensure!(
                    from.join(item).metadata()?.len() <= 1024 * 1024,
                    "{item} too large"
                );
            }
            fs::rename(from.join(item), dest.join(item))?;
        }
    }
    if from.join("backgrounds").is_dir() {
        for entry in fs::read_dir(from.join("backgrounds"))? {
            let path = entry?.path();
            let ext = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            if path.is_file() && matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp") {
                check_image(&path)?;
                fs::create_dir_all(dest.join("backgrounds"))?;
                fs::rename(
                    &path,
                    dest.join("backgrounds").join(path.file_name().unwrap()),
                )?;
            }
        }
    }
    write(
        dest.join("windows.json"),
        json!({"section":"community", "managed":true, "source":src.url}).to_string(),
    )?;
    palette::load(&dest)?;
    Ok(dest)
}

fn managed(root: &Path, name: &str) -> Result<Source> {
    ensure!(
        Path::new(name).file_name() == Some(name.as_ref()) && !name.contains(':'),
        "Invalid theme name"
    );
    let dir = root.join("themes").join(name);
    let meta = prefs(dir.join("windows.json"))?;
    ensure!(
        meta["managed"] == true && !dir.is_symlink(),
        "Only managed community themes can be changed"
    );
    let src = source(meta["source"].as_str().context("Missing theme source")?)?;
    ensure!(src.name == name, "Theme source does not match folder");
    Ok(src)
}

fn archive(root: &Path, name: &str, expected: Option<&str>) -> Result<PathBuf> {
    let src = managed(root, name)?;
    ensure!(
        expected.is_none_or(|url| url == src.url),
        "Theme source changed"
    );
    set_aside(root, name)
}

/// A new folder in theme-backups.
pub fn backup_dir(root: &Path) -> Result<PathBuf> {
    let backups = root.join("theme-backups");
    fs::create_dir_all(&backups)?;
    Ok(tempfile::tempdir_in(backups)?.keep())
}

/// Moves a theme to theme-backups, unless it's in use.
pub fn set_aside(root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        !history::is_active_or_undo(name)?,
        "Theme is active or needed for Undo"
    );
    let backup = backup_dir(root)?;
    let target = backup.join(name);
    if let Err(e) = fs::rename(root.join("themes").join(name), &target) {
        let _ = fs::remove_dir(backup);
        return Err(e.into());
    }
    Ok(target)
}

fn fetch(root: &Path, src: Source, replace: bool) -> Result<String> {
    let name = &src.name;
    let dest = root.join("themes").join(name);
    ensure!(
        replace || !dest.try_exists()?,
        "Theme {name} already exists"
    );
    let tmp = tempfile::tempdir_in(root)?;
    let zip = tmp.path().join("theme.zip");
    download(&src.archive, &zip)?;
    unpack(&zip, &tmp.path().join("extracted"))?;
    let staged = stage(tmp.path(), &src)?;
    let _lock = apply_lock()?;
    if replace {
        let backup = archive(root, name, Some(&src.url))?;
        if let Err(err) = fs::rename(staged, &dest) {
            fs::rename(&backup, dest)
                .with_context(|| format!("Recover {name} from {}", backup.display()))?;
            return Err(err.into());
        }
        Ok(format!("Updated {name}"))
    } else {
        ensure!(!dest.try_exists()?, "Theme {name} already exists");
        fs::rename(staged, dest)?;
        Ok(format!("Installed {name}"))
    }
}

pub fn install(root: &Path, url: &str) -> Result<String> {
    fetch(root, source(url)?, false)
}

pub fn refresh(root: &Path, name: &str) -> Result<String> {
    fetch(root, managed(root, name)?, true)
}

pub fn remove(root: &Path, name: &str) -> Result<String> {
    let _lock = apply_lock()?;
    let backup = archive(root, name, None)?;
    Ok(format!("Removed {name}. Saved in {}", backup.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huge_pictures_are_refused() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("bomb.png");
        // The start of an empty 11000 x 11000 picture, which would need 460 MB once opened.
        let mut bomb = b"\x89PNG\r\n\x1a\n".to_vec();
        bomb.extend([
            0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0x2a, 0xf8, 0, 0, 0x2a, 0xf8, 1, 0, 0, 0, 0,
            0xe6, 0x54, 0xa7, 0x27,
        ]);
        bomb.extend(*b"\0\0\0\0IDAT\x35\xaf\x06\x1e");
        fs::write(&file, bomb)?;
        let error = check_image(&file).unwrap_err().to_string();
        assert_eq!(error, "The picture bomb.png is too large");
        image::RgbImage::new(64, 64).save(&file)?;
        check_image(&file)?;
        fs::write(&file, "damaged")?;
        check_image(&file)?;
        Ok(())
    }

    #[test]
    fn github_paths_are_scoped_to_one_repo() -> Result<()> {
        let src = source(" https://github.com/O/Samarchy-Moon-theme.git/?tab=readme#install ")?;
        assert_eq!(src.name, "moon");
        assert_eq!(
            src.archive,
            "https://github.com/O/Samarchy-Moon-theme/archive/HEAD.zip"
        );
        assert!(!src.url.contains('?'));
        for bad in [
            "http://github.com/a/b",
            "https://github.com.evil/a/b",
            "https://github.com/a/b/tree/main/../bad",
            "https://github.com/a/b/tree/../bad",
            "https://github.com/a/b/tree/main/./bad",
            "https://github.com/a/b/tree/main/c:bad",
            "https://github.com/a/b/tree/main/%2e%2e",
            "https://github.com/a/b/issues",
            "https://github.com/a/...git/tree/main/ok",
            "https://github.com/a/samarchy-NUL-theme",
        ] {
            assert!(source(bad).is_err(), "{bad}");
        }
        Ok(())
    }

    #[test]
    fn explicit_folder_wins_and_metadata_cannot_override_installer() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let repo = root.join("extracted/themes-dev");
        let src = source("https://github.com/o/themes/tree/dev/set/Moon")?;
        assert_eq!(src.archive, "https://github.com/o/themes/archive/dev.zip");
        write(repo.join("set/other/colors.toml"), "invalid")?;
        assert!(stage(root, &src).is_err());
        let folder = repo.join("set/Moon");
        write(
            folder.join("windows.json"),
            r#"{"managed":false,"section":"samarchy","name":"fake"}"#,
        )?;
        write(folder.join("backgrounds/test.exe"), "bad")?;
        write(folder.join("neovim.lua"), "os.execute('bad')")?;
        write(
            folder.join("vscode.json"),
            r#"{"name":"X","extension":"bad.bad"}"#,
        )?;
        write(folder.join("backgrounds/wall.jpg"), "image")?;
        write(
            folder.join("colors.toml"),
            include_str!("../../themes/nord/colors.toml"),
        )?;
        assert!(palette_file(&repo, false).is_err());
        let staged = stage(root, &src)?;
        assert!(staged.join("backgrounds/wall.jpg").exists());
        assert!(!staged.join("backgrounds/test.exe").exists());
        assert!(!staged.join("neovim.lua").exists());
        assert!(!staged.join("vscode.json").exists());
        // Themes installed by an older version still have them.
        write(
            staged.join("vscode.json"),
            r#"{"name":"X","extension":"bad.bad"}"#,
        )?;
        let t = palette::load(&staged)?;
        assert_eq!(t["vscode"]["extension"], "samarchy-local.palette-themes");
        assert_eq!(t["section"], "community");
        assert_eq!(t["name"], "moon");
        fs::create_dir(root.join("themes"))?;
        fs::rename(staged, root.join("themes/moon"))?;
        assert_eq!(managed(root, "moon")?.url, src.url);
        assert!(install(root, &src.url).is_err());
        assert!(managed(root, "../moon").is_err());
        write(
            root.join("themes/moon/windows.json"),
            json!({"source":src.url}).to_string(),
        )?;
        assert!(managed(root, "moon").is_err());
        Ok(())
    }
}
