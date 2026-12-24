//! Setup.exe is this app with the release zip appended. It installs for the current user.
use super::*;
use eframe::egui;
use std::{
    io::{Read, Seek, SeekFrom},
    process::Command,
    thread::{self, JoinHandle, sleep},
    time::Duration,
};

const FOLDER: &str = "Samarchy";

// The release zip has no comment, so its end record is the last 22 bytes.
fn bundled(exe: &Path) -> Result<bool> {
    let mut file = fs::File::open(exe)?;
    let mut mark = [0; 4];
    file.seek(SeekFrom::End(-22))?;
    file.read_exact(&mut mark)?;
    Ok(mark == *b"PK\x05\x06")
}

fn install(exe: &Path, root: &Path) -> Result<()> {
    let parent = root.parent().context("Invalid install folder")?;
    fs::create_dir_all(parent)?;
    let tmp = tempfile::tempdir_in(parent)?;
    updates::unpack(exe, tmp.path())?;
    let stage = tmp.path().join(FOLDER);
    if root.join("VERSION").is_file() {
        let _lock = apply_lock()?;
        return updates::install_release(root, &stage, |_| ());
    }
    // Antivirus can briefly hold new files open.
    let mut tries = 0;
    while let Err(e) = fs::rename(&stage, root) {
        tries += 1;
        if tries == 20 {
            return Err(e).with_context(|| format!("Cannot create {}", root.display()));
        }
        sleep(Duration::from_millis(500));
    }
    Ok(())
}

fn run(exe: &Path) -> Result<PathBuf> {
    let test = env::var_os("SAMARCHY_TEST").is_some();
    let mut root = match tray::installed() {
        Some(root) if !test => root,
        _ => PathBuf::from(env::var("LOCALAPPDATA")?)
            .join("Programs")
            .join(FOLDER),
    };
    if !test {
        tray::close()?;
        // Move a pre-rebrand install folder to the new name, when it is the
        // default Programs folder. If the move fails, install in place.
        if root.file_name().is_some_and(|n| n == "OmarchyThemeSystem") {
            if let Some(target) = root.parent().map(|p| p.join(FOLDER)) {
                if !target.exists() && fs::rename(&root, &target).is_ok() {
                    root = target;
                }
            }
        }
    }
    install(exe, &root)?;
    Ok(root)
}

struct Setup {
    job: Option<JoinHandle<Result<PathBuf>>>,
    error: String,
}
impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            let result = self
                .job
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Installer stopped")))
                .and_then(|root| Ok(Command::new(root.join(updates::EXE)).spawn()?));
            match result {
                Ok(_) => ui.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => self.error = format!("{e:#}"),
            }
        }
        // Closing now would leave the window gone while files are still moving.
        if self.job.is_some() && ui.input(|i| i.viewport().close_requested()) {
            ui.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        egui::CentralPanel::default()
            .frame(picker::frame())
            .show(ui, |ui| {
                ui.heading("Samarchy");
                ui.add_space(8.);
                if self.error.is_empty() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Installing. Samarchy opens when it's done.");
                    });
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                } else {
                    ui.label("Could not install Samarchy.");
                    egui::ScrollArea::vertical()
                        .max_height(70.)
                        .show(ui, |ui| ui.label(&self.error));
                    if ui.button("Close").clicked() {
                        ui.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
    }
}

/// Returns false when this is the plain app.
pub fn start(quiet: bool) -> Result<bool> {
    let exe = env::current_exe()?;
    if !bundled(&exe)? {
        return Ok(false);
    }
    if quiet {
        return run(&exe).map(|_| true);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(picker::icon()?)
            .with_inner_size([440., 170.])
            .with_resizable(false),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Install Samarchy",
        options,
        Box::new(move |cc| {
            picker::style(&cc.egui_ctx);
            Ok(Box::new(Setup {
                job: Some(thread::spawn(move || run(&exe))),
                error: String::new(),
            }))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_from_a_zip_appended_to_the_app() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let exe = tmp.path().join("Setup.exe");
        write(&exe, [7; 5000])?;
        assert!(!bundled(&exe)?);
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for name in ["VERSION", updates::EXE] {
            z.start_file(
                format!("{FOLDER}/{name}"),
                zip::write::SimpleFileOptions::default(),
            )?;
            z.write_all(name.as_bytes())?;
        }
        fs::OpenOptions::new()
            .append(true)
            .open(&exe)?
            .write_all(z.finish()?.get_ref())?;
        assert!(bundled(&exe)?);
        let root = tmp.path().join("Programs/Samarchy");
        fs::create_dir_all(&root)?;
        install(&exe, &root)?;
        assert_eq!(read(root.join(updates::EXE))?, updates::EXE);
        assert_eq!(fs::read_dir(root.parent().unwrap())?.count(), 1);
        Ok(())
    }
}
