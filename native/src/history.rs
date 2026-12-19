use super::*;

pub fn wallpaper(p: &Value, name: &str) -> String {
    match p["wallpapers"][name].as_str() {
        Some(w) if w.eq_ignore_ascii_case("keep") => "keep".into(),
        Some(w) if Path::new(w).is_file() => w.into(),
        _ => String::new(),
    }
}

pub fn load() -> Result<Value> {
    let mut p = prefs(data_dir().join("picker.json"))?;
    for field in ["wallpapers", "health", "active"] {
        ensure!(
            p[field].is_null() || p[field].is_object(),
            "Invalid picker {field}"
        );
    }
    // Older pickers saved just one selection for all apps.
    if p["active"].is_null() {
        p["active"] = json!({});
        if !p["theme"].is_null()
            && let Ok(keys) = chosen(&p)
        {
            for key in keys {
                p["active"][key] = json!({"theme":selected(&p),"wallpaper":""});
            }
        }
    }
    Ok(p)
}

pub fn save(p: &Value) -> Result<()> {
    if env::var_os("SAMARCHY_TEST").is_some() && env::var_os("SAMARCHY_TEST_HISTORY").is_none() {
        return Ok(());
    }
    write(data_dir().join("picker.json"), p.to_string())
}

pub fn is_active_or_undo(name: &str) -> Result<bool> {
    let p = load()?;
    Ok(p["theme"] == name
        || p["undo"]["theme"] == name
        || [&p["active"], &p["undo"]["targets"]].iter().any(|v| {
            v.as_object()
                .is_some_and(|map| map.values().any(|v| v["theme"] == name))
        }))
}

pub fn capture_kept_wall(p: &mut Value, path: &str) {
    if p["active"]["windows"]["wallpaper"] == "keep" && Path::new(path).is_file() {
        p["active"]["windows"]["wallpaper"] = json!(path);
    }
}

pub fn result(
    p: &mut Value,
    key: &str,
    outcome: Result<()>,
    success: &str,
    progress: &impl Fn(&str),
) -> Result<(), String> {
    let (status, message) = match outcome {
        Ok(()) => ("ok", success.to_owned()),
        Err(e) => ("error", format!("{e:#}")),
    };
    let line = format!("{key}: {status} - {message}");
    progress(&line);
    p["health"][key] = json!({"status":status,"message":message});
    if status == "ok" { Ok(()) } else { Err(line) }
}

pub fn record(
    p: &mut Value,
    theme: &str,
    keys: &[String],
    wall: &str,
    restore: bool,
    done: &[&str],
) {
    if done.is_empty() {
        return;
    }
    let mut undo = json!({"theme":p["theme"],"apps":p["apps"],"targets":{}});
    for &key in done {
        undo["targets"][key] = p["active"][key].clone();
        p["active"][key] = if restore {
            Value::Null
        } else {
            json!({"theme":theme,"wallpaper":if key=="windows"{wall}else{""}})
        };
    }
    p["undo"] = undo;
    p["apps"] = json!(keys);
    if restore {
        return;
    }
    p["theme"] = json!(theme);
    p["wallpapers"][theme] = json!(wall);
    let now = chrono::Local::now();
    let entry = json!({"theme":theme,"apps":done,"wallpaper":wall,
        "date":now.format("%Y-%m-%d").to_string(),"time":now.format("%H:%M:%S").to_string()});
    if !p["history"].is_array() {
        p["history"] = json!([]);
    }
    let rows = p["history"].as_array_mut().unwrap();
    rows.insert(0, entry);
    rows.truncate(20);
}

pub fn undo(root: &Path, expected: Option<Value>, progress: impl Fn(&str)) -> Result<String> {
    let _lock = apply_lock()?;
    let mut p = load()?;
    ensure!(
        expected.is_none_or(|v| v == p["undo"]),
        "Another theme change occurred. Reopen Undo to review the new selection."
    );
    let palettes = themes(root)?;
    let kept_wall = p["active"]["windows"]["wallpaper"]
        .as_str()
        .is_some_and(|v| v.eq_ignore_ascii_case("keep"));
    let errors = revert(&mut p, progress, |key, target| {
        let t = if target.is_null() {
            &palettes[0]
        } else {
            palettes
                .iter()
                .find(|t| t["name"] == target["theme"])
                .context("Previous theme unavailable")?
        };
        let wall = if key == "windows" && kept_wall {
            "keep"
        } else {
            target["wallpaper"].as_str().unwrap_or_default()
        };
        run(
            &context(root, t.clone(), wall, target.is_null(), false)?,
            key,
        )
    })?;
    save(&p)?;
    check_errors(errors)?;
    Ok("Undid last change".into())
}

fn revert(
    p: &mut Value,
    progress: impl Fn(&str),
    mut restore: impl FnMut(&str, &Value) -> Result<()>,
) -> Result<Vec<String>> {
    let targets = p["undo"]["targets"]
        .as_object()
        .filter(|m| !m.is_empty())
        .context("No change to undo")?
        .clone();
    let defs = apps();
    ensure!(
        targets.keys().all(|k| defs.iter().any(|d| d["key"] == *k)),
        "Invalid undo selection"
    );
    let mut errors = vec![];
    for (key, target) in targets {
        progress(&format!("Undoing {key}"));
        let outcome = restore(&key, &target);
        match result(
            p,
            &key,
            outcome,
            target["theme"].as_str().unwrap_or("Restored"),
            &progress,
        ) {
            Ok(()) => {
                p["active"][&key] = target;
                p["undo"]["targets"].as_object_mut().unwrap().remove(&key);
            }
            Err(e) => errors.push(e),
        }
    }
    if errors.is_empty() {
        p["theme"] = p["undo"]["theme"].take();
        if p["undo"]["apps"].is_array() {
            p["apps"] = p["undo"]["apps"].take();
        }
        p["undo"] = Value::Null;
    }
    Ok(errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_changes_and_retry() -> Result<()> {
        let mut p = json!({});
        record(
            &mut p,
            "nord",
            &["windows".into()],
            "keep",
            false,
            &["windows"],
        );
        record(
            &mut p,
            "rose",
            &["terminal".into()],
            "",
            false,
            &["terminal"],
        );
        let image = tempfile::NamedTempFile::new()?;
        let path = image.path().to_str().unwrap();
        capture_kept_wall(&mut p, path);
        let keys = [
            "windows".into(),
            "terminal".into(),
            "office".into(),
            "flow".into(),
        ];
        record(
            &mut p,
            "light",
            &keys,
            "",
            false,
            &["windows", "terminal", "office"],
        );
        assert_eq!(
            p["history"][0]["apps"],
            json!(["windows", "terminal", "office"])
        );
        assert_eq!(wallpaper(&p, "nord"), "keep");
        let errors = revert(
            &mut p,
            |_| {},
            |key, target| {
                match key {
                    "windows" => assert_eq!(*target, json!({"theme":"nord","wallpaper":path})),
                    "terminal" => anyhow::bail!("busy"),
                    "office" => assert!(target.is_null()),
                    _ => panic!("failed app should not be undone"),
                }
                Ok(())
            },
        )?;
        assert_eq!(errors.len(), 1);
        assert_eq!(p["health"]["terminal"]["message"], "busy");
        assert_eq!(p["active"]["terminal"]["theme"], "light");
        assert_eq!(p["undo"]["targets"].as_object().unwrap().len(), 1);
        assert!(
            revert(
                &mut p,
                |_| {},
                |key, target| {
                    assert_eq!(key, "terminal");
                    assert_eq!(target["theme"], "rose");
                    Ok(())
                }
            )?
            .is_empty()
        );
        assert!(p["undo"].is_null());
        assert_eq!(p["theme"], "rose");
        assert_eq!(p["apps"], json!(["terminal"]));
        assert_eq!(p["health"]["terminal"]["status"], "ok");
        Ok(())
    }

    #[test]
    fn history_is_bounded_and_failure_preserves_undo() {
        let mut p = json!({});
        for i in 0..25 {
            record(
                &mut p,
                &i.to_string(),
                &["terminal".into()],
                "",
                false,
                &["terminal"],
            );
        }
        record(&mut p, "failed", &["terminal".into()], "", false, &[]);
        assert_eq!(p["history"].as_array().unwrap().len(), 20);
        assert_eq!(p["history"][0]["theme"], "24");
        assert_eq!(p["undo"]["theme"], "23");
    }
}
