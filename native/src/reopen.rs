//! Restarts an open browser so it loads the new theme. Its windows and tabs come back.
use super::*;
use std::process::{Command, Stdio};
use windows_sys::Win32::{Foundation::FILETIME, System::RestartManager::*};

/// Browsers that bring back their windows and tabs, with the file each one runs from.
const MOZILLA: [(&str, &str); 5] = [
    ("zen", "zen.exe"),
    ("firefox", "firefox.exe"),
    ("librewolf", "librewolf.exe"),
    ("waterfox", "waterfox.exe"),
    ("floorp", "floorp.exe"),
];

fn program(key: &str) -> Option<PathBuf> {
    let mozilla = MOZILLA.iter().find(|app| app.0 == key);
    mozilla
        .map(|app| app.1.into())
        .or_else(|| web::chromium_exe(key))
}

/// Whether Samarchy can restart this app.
pub fn can(key: &str) -> bool {
    MOZILLA.iter().any(|app| app.0 == key) || ["chrome", "chromium", "brave"].contains(&key)
}

/// Seconds since 1970, like the time of a theme change.
fn seconds(time: FILETIME) -> i64 {
    let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    (ticks / 10_000_000) as i64 - 11_644_473_600
}

/// Whether this program has been open since before the change, so it can still show the old theme.
pub fn open_since(exe: &Path, changed: i64) -> bool {
    web::main_processes(exe)
        .unwrap_or_default()
        .iter()
        .any(|p| seconds(p.started) < changed)
}

/// The apps of the last change that only show it after a restart.
pub fn waiting(state: &Value) -> Vec<(String, String)> {
    let changed = state["changed"].as_i64().unwrap_or_default();
    let mut found = vec![];
    for def in apps() {
        let key = def["key"].as_str().unwrap();
        let result = &state["health"][key];
        // Chrome and the like change by themselves, unless the double-check says otherwise.
        let needed = def["restart"] == true || result["problem"].is_string();
        if result["status"] == "ok"
            && needed
            && can(key)
            && program(key).is_some_and(|exe| open_since(&exe, changed))
        {
            found.push((key.to_owned(), def["label"].as_str().unwrap().to_owned()));
        }
    }
    found
}

/// Closes the app the way Windows does for an update, never by force, and opens it again.
pub fn restart(key: &str, label: &str) -> Result<()> {
    let exe = program(key).with_context(|| format!("Samarchy can't restart {label}"))?;
    let open = web::main_processes(&exe)?;
    let Some(app) = open.first() else {
        return Ok(());
    };
    // Each copy has its own profile, and only one of them would come back.
    ensure!(
        open.len() == 1,
        "{label} is open more than once. Close every copy and open it again."
    );
    let args: &[&str] = if MOZILLA.iter().any(|m| m.0 == key) {
        &[]
    } else {
        &["--restore-last-session"]
    };
    close_and_open(app, args).with_context(|| {
        format!("{label} did not restart. Close all its windows and open it again.")
    })
}

struct Session(u32);

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { RmEndSession(self.0) };
    }
}

fn close_and_open(app: &web::Running, args: &[&str]) -> Result<()> {
    let done = |code: u32| match code {
        0 => Ok(()),
        code => Err(std::io::Error::from_raw_os_error(code as i32)),
    };
    let process = RM_UNIQUE_PROCESS {
        dwProcessId: app.id,
        ProcessStartTime: app.started,
    };
    let (mut handle, mut name) = (0, [0; CCH_RM_SESSION_KEY as usize + 1]);
    unsafe {
        done(RmStartSession(&mut handle, 0, name.as_mut_ptr()))?;
        let session = Session(handle);
        done(RmRegisterResources(
            session.0,
            0,
            std::ptr::null(),
            1,
            &process,
            0,
            std::ptr::null(),
        ))?;
        let (mut needed, mut count, mut reasons) = (0, 1, 0);
        let mut info = RM_PROCESS_INFO::default();
        done(RmGetList(
            session.0,
            &mut needed,
            &mut count,
            &mut info,
            &mut reasons,
        ))?;
        done(RmShutdown(session.0, 0, None))?;
        if info.bRestartable != 0 && RmRestart(session.0, 0, None) == 0 {
            return Ok(());
        }
    }
    Command::new(&app.exe)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_was_open_before_a_change() -> Result<()> {
        let exe = env::current_exe()?;
        let now = chrono::Utc::now().timestamp();
        assert!(open_since(&exe, now + 5));
        assert!(!open_since(&exe, now - 24 * 60 * 60));
        assert!(!open_since(&exe.with_file_name("closed.exe"), now + 5));
        Ok(())
    }

    #[test]
    fn restarts_only_browsers() {
        // A terminal can have an AI agent at work in it, and OBS can be recording.
        assert!(can("zen") && can("chrome"));
        assert!(!can("edge") && !can("codex") && !can("obs") && !can("thunderbird"));
    }

    /// Needs a browser that is open, so it only runs by hand:
    /// `$env:SAMARCHY_RESTART = "zen"; cargo test --release -- --ignored restarts_an_open_browser`
    #[test]
    #[ignore]
    fn restarts_an_open_browser() -> Result<()> {
        let key = env::var("SAMARCHY_RESTART")?;
        let exe = program(&key).context("Unknown browser")?;
        let before = web::main_processes(&exe)?;
        ensure!(before.len() == 1, "Open it once first");
        restart(&key, &key)?;
        std::thread::sleep(std::time::Duration::from_secs(3));
        let after = web::main_processes(&exe)?;
        ensure!(after.len() == 1 && after[0].id != before[0].id);
        Ok(())
    }

    /// Chrome with two tabs on a local page. Both have to load again after the restart.
    /// Only for GitHub's machines, because it uses the real Chrome profile.
    #[test]
    #[ignore]
    fn chrome_brings_its_tabs_back() -> Result<()> {
        use std::{
            io::{BufRead, BufReader},
            net::TcpListener,
            sync::mpsc,
            time::{Duration, Instant},
        };
        ensure!(
            env::var_os("GITHUB_ACTIONS").is_some(),
            "Only runs on GitHub"
        );
        let exe = program("chrome").context("No Chrome")?;
        // Without this file Chrome acts like a new install and shows its welcome page instead.
        let local = PathBuf::from(env::var("LOCALAPPDATA")?);
        write(local.join(r"Google\Chrome\User Data\First Run"), "")?;
        let server = TcpListener::bind("127.0.0.1:0")?;
        let site = format!("http://{}", server.local_addr()?);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for mut stream in server.incoming().flatten() {
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let mut line = String::new();
                    let _ = BufReader::new(&stream).read_line(&mut line);
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\n\
                          Content-Length: 2\r\nConnection: close\r\n\r\nhi",
                    );
                    let _ = tx.send(line);
                });
            }
        });
        let both_load = || {
            let (start, mut left) = (Instant::now(), vec!["GET /one ", "GET /two "]);
            while !left.is_empty() && start.elapsed() < Duration::from_secs(60) {
                if let Ok(line) = rx.recv_timeout(Duration::from_secs(1)) {
                    left.retain(|page| !line.starts_with(page));
                }
            }
            left.is_empty()
        };
        Command::new(&exe)
            .args(["--no-first-run", "--no-default-browser-check"])
            .args([format!("{site}/one"), format!("{site}/two")])
            .spawn()?;
        ensure!(both_load(), "Chrome did not open");
        // Chrome saves its open tabs every few seconds.
        std::thread::sleep(Duration::from_secs(10));
        while rx.try_recv().is_ok() {}
        // Chrome's short-lived helpers can outlive the process that started them for a moment.
        let mut before = web::main_processes(&exe)?;
        for _ in 0..30 {
            if before.len() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
            before = web::main_processes(&exe)?;
        }
        restart("chrome", "Chrome")?;
        let back = both_load();
        let after = web::main_processes(&exe)?;
        for p in &after {
            let id = p.id.to_string();
            Command::new("taskkill")
                .args(["/F", "/T", "/PID", &id])
                .output()?;
        }
        ensure!(after.len() == 1 && after[0].id != before[0].id);
        ensure!(back, "The tabs did not come back");
        Ok(())
    }
}
