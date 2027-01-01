//! Looks again after a theme change, because some apps put their own settings back or repaint late.
//! Also keeps a short log and fills in the problem report. Nothing here sends anything.
use super::*;
use std::{cell::RefCell, collections::BTreeSet};

const NEW_ISSUE: &str = "https://github.com/SameerJain/samarchy/issues/new?template=problem.yml";
/// Seconds after a change. The first look is for the open window, the others are the tray app's.
/// An open Chrome can take over a minute to repaint, so only the later ones judge browsers.
const LOOKS: [i64; 3] = [5, 180, 900];
const MOST_PIECES: usize = 24;
const LOG_LINES: usize = 200;
/// Windows does not open longer addresses.
const MOST_URL: usize = 2000;

thread_local! {
    /// The files written since the last app, with some of what is new in each. A browser's file
    /// has the color it showed before the change.
    static WRITTEN: RefCell<serde_json::Map<String, Value>> = Default::default();
}

/// The settings in a file, however the app that owns it spaces or orders them.
fn pieces(data: &[u8]) -> BTreeSet<u32> {
    data.split(|b| b"\r\n,;{}".contains(b))
        .map(|piece| piece.iter().filter(|b| !b.is_ascii_whitespace()))
        .filter(|piece| piece.clone().count() > 2)
        // FNV-1a, because these are saved and must mean the same in the next version.
        .map(|piece| {
            piece.fold(0x811c9dc5, |hash: u32, b| {
                (hash ^ u32::from(*b)).wrapping_mul(0x01000193)
            })
        })
        .collect()
}

fn new_pieces(data: &[u8], before: &Path) -> Vec<u32> {
    let before = pieces(&fs::read(before).unwrap_or_default());
    let new = pieces(data);
    new.difference(&before).take(MOST_PIECES).copied().collect()
}

/// Remembers what a write adds, so a later look can tell if the app threw it away.
pub fn wrote(path: &Path, data: &[u8]) {
    if path.extension().is_some_and(|e| e == "bak-samarchy") {
        return;
    }
    let new = new_pieces(data, path);
    WRITTEN.with_borrow_mut(|files| {
        let path = path.to_string_lossy().into_owned();
        // Writing the same thing twice adds nothing the second time.
        if !new.is_empty() || !files.contains_key(&path) {
            files.insert(path, json!(new));
        }
    });
}

/// For settings that already had the theme, so nothing had to be written.
pub fn kept(path: &Path) {
    // Without a backup there is no telling what in there is ours.
    if bak(path).is_file() {
        let path = path.to_string_lossy().into_owned();
        WRITTEN.with_borrow_mut(|files| {
            files.entry(path).or_insert(json!([]));
        });
    }
}

/// Remembers the wrong color an open browser has, so a later look can tell if it changed.
pub fn shows(state: &Path, color: Option<String>) {
    WRITTEN.with_borrow_mut(|files| files.insert(state.to_string_lossy().into(), json!(color)));
}

/// What was written since the last call.
pub fn take() -> Value {
    Value::Object(WRITTEN.take())
}

/// Applying the same theme again changes nothing, so there the notes from the first time count.
pub fn merge(old: &Value, mut new: Value) -> Value {
    for (path, noted) in old.as_object().into_iter().flatten() {
        // Not written this time. What it lost by now, Samarchy took out itself.
        if new.get(path).is_none() && undone(&json!({path: noted})).is_none() {
            new[path] = noted.clone();
        }
    }
    for (path, added) in new.as_object_mut().into_iter().flatten() {
        if !added.as_array().is_some_and(Vec::is_empty) {
            continue;
        }
        let noted = &old[path.as_str()];
        *added = if noted[0].is_number() {
            noted.clone()
        } else {
            // Themed by a version that took no notes, so compare with the original.
            let path = Path::new(path);
            json!(new_pieces(&fs::read(path).unwrap_or_default(), &bak(path)))
        };
    }
    new
}

/// The first file that lost most of what Samarchy put in it.
fn undone(files: &Value) -> Option<&str> {
    files
        .as_object()?
        .iter()
        .find(|(path, added)| {
            let added = added.as_array().map(Vec::as_slice).unwrap_or_default();
            let now = pieces(&fs::read(path).unwrap_or_default());
            let kept = added
                .iter()
                .filter(|piece| piece.as_u64().is_some_and(|n| now.contains(&(n as u32))))
                .count();
            !added.is_empty() && kept * 2 < added.len()
        })
        .map(|(path, _)| path.as_str())
}

fn problem(state: &Value, def: &Value, late: bool) -> Option<String> {
    let key = def["key"].as_str()?;
    let label = def["label"].as_str()?;
    let result = &state["health"][key];
    if result["status"] != "ok" || state["active"][key].is_null() {
        return None;
    }
    if undone(&result["files"]).is_some() {
        return Some(format!(
            "{label} no longer has the theme in its settings. If you did not change that, close {label} and apply the theme again."
        ));
    }
    let changed = state["changed"].as_i64().unwrap_or_default();
    let kept = |(path, color): (&String, &Value)| {
        let color = color.as_str();
        color.is_some_and(|c| web::still_shows(key, Path::new(path), c, changed))
    };
    if late && result["files"].as_object()?.iter().any(kept) {
        return Some(format!(
            "{label} still shows the old color. Press Restart apps in Samarchy, or close {label} and open it again."
        ));
    }
    None
}

/// Looks at every app of the last change and saves what is wrong. Returns only new problems.
fn look(late: bool, looks: Option<usize>) -> Result<Vec<String>> {
    let seen = history::load()?;
    let found: Vec<_> = apps()
        .into_iter()
        .map(|def| {
            let problem = problem(&seen, &def, late);
            (def["key"].as_str().unwrap().to_owned(), problem)
        })
        .collect();
    // Only held for the save, so a click on Apply does not have to wait for the files above.
    let _lock = apply_lock()?;
    let mut state = history::load()?;
    ensure!(
        state["changed"] == seen["changed"],
        "The theme changed again"
    );
    let mut new = vec![];
    for (key, problem) in found {
        let saved = &mut state["health"][&key];
        if saved.is_null() || saved["problem"].as_str() == problem.as_deref() {
            continue;
        }
        saved["problem"] = json!(problem);
        new.extend(problem);
    }
    if let Some(looks) = looks {
        state["looks"] = json!(looks);
    }
    history::save(&state)?;
    for text in &new {
        log(text);
    }
    Ok(new)
}

/// For the App status window, which should show how things are now.
pub fn now() -> Result<Vec<String>> {
    look(
        age(&history::load()?).is_some_and(|age| age >= LOOKS[1]),
        None,
    )
}

fn age(state: &Value) -> Option<i64> {
    Some(chrono::Utc::now().timestamp() - state["changed"].as_i64()?)
}

/// How many of the timed looks are over, and whether that is more than were done.
fn due(age: i64, done: usize) -> Option<usize> {
    let over = LOOKS.iter().filter(|&&at| age >= at).count();
    (over > done).then_some(over)
}

/// Does the next timed look if it is time. Safe to call as often as you like.
pub fn timed() -> Vec<String> {
    let looked = || {
        let state = history::load()?;
        let done = state["looks"].as_u64().unwrap_or(LOOKS.len() as u64) as usize;
        match age(&state).and_then(|age| due(age, done)) {
            Some(over) => look(over > 1, Some(over)),
            None => Ok(vec![]),
        }
    };
    // If a theme change is running, the next call tries again.
    looked().unwrap_or_default()
}

fn log_file() -> PathBuf {
    data_dir().join("log.txt")
}

/// Adds a line to the log and drops the oldest ones.
pub fn log(text: &str) {
    if env::var_os("SAMARCHY_TEST").is_some() || cfg!(test) {
        return;
    }
    let old = read(log_file()).unwrap_or_default();
    let time = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let version = env!("CARGO_PKG_VERSION");
    let _ = write(
        log_file(),
        with_line(&old, &format!("{time} {version} {text}")),
    );
}

fn with_line(old: &str, line: &str) -> String {
    let line = line.replace(['\r', '\n'], " ");
    let lines: Vec<_> = old.lines().chain([line.as_str()]).collect();
    lines[lines.len().saturating_sub(LOG_LINES)..].join("\n") + "\n"
}

/// Takes the names of the person, the PC and their folders out of a text.
fn private(text: &str, home: &str, names: &[String]) -> String {
    let mut text = text.to_owned();
    for home in [home.to_owned(), home.replace('\\', "/")] {
        if !home.is_empty() {
            let home = regex::Regex::new(&format!("(?i){}", regex::escape(&home))).unwrap();
            text = home.replace_all(&text, "~").into_owned();
        }
    }
    for name in names.iter().filter(|n| !n.is_empty()) {
        let name = regex::Regex::new(&format!(r"(?i)\b{}\b", regex::escape(name))).unwrap();
        text = name.replace_all(&text, "(name)").into_owned();
    }
    // Where apps keep their settings is worth knowing, and those folders say nothing about a person.
    let folders = r#"(?i)(?:\b[a-z]:|~)[\\/]+(?:[^\\/:*?"<>|\r\n]+[\\/]+)+"#;
    let short = |found: &regex::Captures| {
        let path = found[0].replace('/', r"\").to_lowercase();
        if path.starts_with(r"~\appdata\") || path.starts_with(r"~\.") {
            found[0].to_owned()
        } else {
            r"(folder)\".to_owned()
        }
    };
    let folders = regex::Regex::new(folders).unwrap();
    folders.replace_all(&text, short).into_owned()
}

fn details(state: &Value, log: &str) -> String {
    let mut out = format!("Theme: {}\n", selected(state));
    let mut bad = vec![];
    let mut good = vec![];
    for def in apps() {
        let key = def["key"].as_str().unwrap();
        let result = &state["health"][key];
        match (result["status"].as_str(), result["problem"].as_str()) {
            (Some("ok"), None) => good.push(key.to_owned()),
            (Some(_), problem) => bad.push(format!(
                "- {key}: {}",
                problem.or(result["message"].as_str()).unwrap_or_default()
            )),
            _ => {}
        }
    }
    out += &format!("Working: {}\n", good.join(", "));
    out += &format!("Needs attention: {}\n{}\n", bad.len(), bad.join("\n"));
    out += "\nLog, newest first:\n";
    for line in log.lines().rev() {
        out += line;
        out.push('\n');
    }
    out
}

/// What a report says about this PC, for the form and for copying.
pub fn report() -> Result<String> {
    let names = ["USERNAME", "COMPUTERNAME"].map(|n| env::var(n).unwrap_or_default());
    Ok(private(
        &details(&history::saved()?, &read(log_file()).unwrap_or_default()),
        &env::var("USERPROFILE").unwrap_or_default(),
        &names,
    ))
}

/// The address of a filled-in form on GitHub. Nothing is sent until the person submits it there.
pub fn report_url(report: &str) -> String {
    let start = format!(
        "{NEW_ISSUE}&version={}&windows={}&details=",
        market::encode(env!("CARGO_PKG_VERSION")),
        market::encode(&desktop::windows_version())
    );
    let mut details = String::new();
    // The oldest log lines are last, so they are what gets left out.
    for line in report.lines() {
        let line = market::encode(&format!("{line}\n"));
        if start.len() + details.len() + line.len() > MOST_URL {
            break;
        }
        details += &line;
    }
    start + &details
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_settings_an_app_put_back() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("settings.json");
        let old = r##"{"size":14,"theme":"Monokai","colors":{"editor":"#000000"}}"##;
        fs::write(&file, old)?;
        take();
        write(
            &file,
            r##"{"size":14,"theme":"Samarchy","colors":{"editor":"#ffffff","bar":"#eeeeee"}}"##,
        )?;
        let files = take();
        assert!(take().as_object().unwrap().is_empty());
        assert_eq!(undone(&files), None);
        // The app saves the same settings in its own order and spacing, with one of its own.
        fs::write(
            &file,
            "{\n  \"colors\": {\n    \"bar\": \"#eeeeee\",\n    \"editor\": \"#ffffff\"\n  },\n  \"theme\": \"Samarchy\",\n  \"size\": 15\n}\n",
        )?;
        assert_eq!(undone(&files), None);
        // The app had the old settings in memory and saved those.
        fs::write(&file, old)?;
        assert_eq!(undone(&files), Some(file.to_str().unwrap()));
        fs::remove_file(&file)?;
        assert!(undone(&files).is_some());
        Ok(())
    }

    #[test]
    fn same_theme_again_keeps_what_to_look_for() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("a.conf");
        take();
        write(&file, "color = red\n")?;
        let first = take();
        write(&file, "color = red\n")?;
        let again = merge(&first, take());
        assert_eq!(again, first);
        fs::write(&file, "color = blue\n")?;
        assert!(undone(&again).is_some());
        write(&file, "color = green\n")?;
        write(&file, "color = green\n")?;
        assert_eq!(undone(&merge(&first, take())), None);
        // Themed by a version that took no notes.
        write(bak(&file), "size = 1\ncolor = red\n")?;
        write(&file, "size = 1\ncolor = green\n")?;
        take();
        write(&file, "size = 1\ncolor = green\n")?;
        let late = merge(&Value::Null, take());
        assert_eq!(undone(&late), None);
        fs::copy(bak(&file), &file)?;
        assert!(undone(&late).is_some());
        // Nothing to write, because the setting is the same for every theme.
        write(&file, "size = 1\ncolor = green\n")?;
        take();
        kept(&file);
        assert_eq!(merge(&Value::Null, take()), late);
        assert_eq!(merge(&late, json!({})), late);
        // A file that Samarchy removed or put back is no longer looked after.
        fs::copy(bak(&file), &file)?;
        assert_eq!(merge(&late, json!({})), json!({}));
        // A browser that already has the new color, or was closed, has nothing to look for.
        let wrong = json!({"Local State":"1a1b26"});
        assert_eq!(merge(&wrong, json!({})), wrong);
        let right = json!({"Local State":null});
        assert_eq!(merge(&wrong, right.clone()), right);
        // The first change ever, of a file that already looked right.
        assert_eq!(undone(&merge(&Value::Null, json!({"x":[]}))), None);
        Ok(())
    }

    #[test]
    fn only_apps_samarchy_changed_can_have_a_problem() {
        let def = json!({"key":"vscode","label":"VS Code"});
        let gone = json!({"C:/not/here.json":[1,2]});
        let state = |status: &str, active: Value| json!({"active":{"vscode":active},"health":{"vscode":{"status":status,"files":gone}}});
        let theme = json!({"theme":"nord"});
        let text = problem(&state("ok", theme.clone()), &def, false).unwrap();
        assert!(text.starts_with("VS Code no longer has the theme"));
        assert_eq!(problem(&state("error", theme), &def, true), None);
        assert_eq!(problem(&state("ok", Value::Null), &def, true), None);
    }

    #[test]
    fn looks_happen_once_each_and_missed_ones_are_joined() {
        assert_eq!(due(2, 0), None);
        assert_eq!(due(6, 0), Some(1));
        assert_eq!(due(60, 1), None);
        assert_eq!(due(200, 1), Some(2));
        assert_eq!(due(5000, 0), Some(3));
        assert_eq!(due(5000, 3), None);
        // The clock went back.
        assert_eq!(due(-50, 0), None);
    }

    #[test]
    fn reports_leave_out_who_you_are() {
        let names = ["jo".to_owned(), "JOS-PC".to_owned(), String::new()];
        let text = private(
            r"c:\users\JO\AppData\x.json and C:/Users/jo/y, jos-pc, jo. Major",
            r"C:\Users\jo",
            &names,
        );
        assert_eq!(text, r"~\AppData\x.json and ~/y, (name), (name). Major");
        for (line, want) in [
            (
                r"Bad JSON in D:\My plans\.obsidian\a.json",
                r"Bad JSON in (folder)\a.json",
            ),
            (
                r"C:\Users\jo\Documents\Work 2027\a.txt: denied",
                r"(folder)\a.txt: denied",
            ),
            (r"C:\Users\jo\.codex\config.toml", r"~\.codex\config.toml"),
            ("https://github.com/a/b/c", "https://github.com/a/b/c"),
        ] {
            assert_eq!(private(line, r"C:\Users\jo", &names), want);
        }
    }

    #[test]
    fn report_has_the_problems_and_fits_in_an_address() {
        let state = json!({"theme":"nord","health":{
            "vscode":{"status":"ok","message":"nord"},
            "chrome":{"status":"ok","message":"nord","problem":"Chrome still shows the old color"},
            "terminal":{"status":"error","message":"Access is denied"}}});
        let log: String = (0..LOG_LINES)
            .map(|i| format!("line {i} with some more words\n"))
            .collect();
        let text = details(&state, &log);
        assert!(text.contains("Working: vscode\n"));
        assert!(text.contains("- chrome: Chrome still shows the old color"));
        assert!(text.contains("- terminal: Access is denied"));
        let url = report_url(&text);
        assert!(url.len() <= MOST_URL && url.len() > MOST_URL - 200);
        assert!(url.contains("line%20199") && !url.contains("line%2050%20"));
    }

    #[test]
    fn log_is_bounded_and_one_line_each() {
        let mut text = String::new();
        for i in 0..LOG_LINES + 5 {
            text = with_line(&text, &format!("{i}\r\nmore"));
        }
        assert_eq!(text.lines().count(), LOG_LINES);
        assert!(text.starts_with("5  more\n") && text.ends_with("204  more\n"));
    }
}
