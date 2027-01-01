use super::*;
pub const ANSI: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightMagenta",
    "brightCyan",
    "brightWhite",
];
pub fn rgb(s: &str) -> [u8; 3] {
    let n = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or_default();
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}
pub fn blend(a: &str, b: &str, p: f64) -> String {
    let mut s = String::from("#");
    for (x, y) in rgb(a).into_iter().zip(rgb(b)) {
        s.push_str(&format!(
            "{:02x}",
            (x as f64 * (1. - p) + y as f64 * p).round_ties_even() as u8
        ));
    }
    s
}
fn lum(s: &str) -> f64 {
    rgb(s)
        .into_iter()
        .zip([0.2126, 0.7152, 0.0722])
        .map(|(v, w)| {
            let x = v as f64 / 255.;
            w * if x <= 0.03928 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        })
        .sum::<f64>()
        + 0.05
}
fn contrast(a: &Value, b: &Value) -> f64 {
    let (a, b) = (lum(a.as_str().unwrap()), lum(b.as_str().unwrap()));
    a.max(b) / a.min(b)
}
fn darker(t: &Value) -> Value {
    let back = t["background"].as_str().unwrap_or_default();
    json!(blend(back, "#000000", 0.25))
}
// Comments have to be dimmer than the text and still readable. Themes without such a grey
// get their text color faded toward the background.
fn muted(t: &Value) -> Value {
    let (text, back) = (&t["foreground"], &t["background"]);
    let most = contrast(text, back) * 0.75;
    let faded = |i: i32| {
        let part = f64::from(i) / 10.;
        json!(blend(text.as_str().unwrap(), back.as_str().unwrap(), part))
    };
    ["brightBlack", "white"]
        .iter()
        .map(|k| t[*k].clone())
        .find(|v| (3. ..=most).contains(&contrast(v, back)))
        .or_else(|| (1..=4).rev().map(faded).find(|v| contrast(v, back) >= 3.))
        .unwrap_or_else(|| text.clone())
}
/// Works out the colors that follow from the others, after an edit.
pub fn shades(t: &mut Value) {
    t["backgroundDark"] = darker(t);
    t["muted"] = muted(t);
}
/// Whether this is a color exactly like #1a2b3c.
pub fn is_color(s: &str) -> bool {
    s.strip_prefix('#').is_some_and(|hex| {
        hex.len() == 6 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}
pub fn is_light(t: &Value) -> bool {
    lum(t["background"].as_str().unwrap()) > lum(t["foreground"].as_str().unwrap())
}
/// Whether text is easy to read on the background.
pub fn readable(t: &Value) -> bool {
    contrast(&t["foreground"], &t["background"]) >= 4.5
}
pub fn load(dir: &Path) -> Result<Value> {
    let name = dir.file_name().unwrap().to_string_lossy();
    ensure!(
        name.chars()
            .all(|ch| ch.is_alphanumeric() || "-_ .".contains(ch))
            && !name.starts_with('.'),
        "Invalid theme folder"
    );
    let title = name
        .split('-')
        .map(|w| {
            let mut chars = w.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut t = json!({});
    let mut section = "";
    let mut light = dir.join("light.mode").exists();
    for line in read(dir.join("colors.toml"))?.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            section = line.split(']').next().unwrap().trim_start_matches('[');
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let key = match (section, key) {
            ("colors.bright", _) => format!("bright_{key}"),
            ("colors.selection", "text") => "selection_foreground".into(),
            ("colors.selection", "background") => "selection_background".into(),
            ("" | "colors" | "colors.primary" | "colors.normal", _)
            | ("colors.cursor", "cursor") => key.to_owned(),
            _ => continue,
        };
        let value = value.trim().trim_start_matches(['"', '\'']);
        light |= key == "mode" && value.starts_with("light");
        if let Some(hex) = value
            .strip_prefix('#')
            .or_else(|| value.strip_prefix("0x"))
            .and_then(|v| v.get(..6))
            .filter(|v| v.bytes().all(|x| x.is_ascii_hexdigit()))
        {
            t[key] = json!(format!("#{}", hex.to_ascii_lowercase()));
        }
    }
    for (i, k) in ANSI.iter().enumerate() {
        let num = format!("color{i}");
        if t[&num].is_null() {
            let alias = if i < 8 {
                k.to_string()
            } else {
                format!("bright_{}", ANSI[i - 8])
            };
            t[&num] = t[alias].clone();
        }
    }
    // Omarchy 4 palettes name shades of the background and text instead of black and white.
    for (dst, src) in [
        ("color0", "background"),
        ("color7", "foreground"),
        ("color8", "muted"),
        ("color15", "bright_foreground"),
        ("selection_background", "selection"),
        ("selection_foreground", "bright_foreground"),
        ("cursor", "bright_foreground"),
    ] {
        if t[dst].is_null() {
            t[dst] = t[src].clone();
        }
    }
    for (i, k) in ANSI.iter().enumerate() {
        t[*k] = t[format!("color{i}")].clone();
    }
    for (dst, src) in [
        ("accent", "blue"),
        ("cursor", "foreground"),
        ("selection_foreground", "background"),
        ("selection_background", "foreground"),
    ] {
        if t[dst].is_null() {
            t[dst] = t[src].clone();
        }
    }
    t["selectionForeground"] = t["selection_foreground"].clone();
    t["selectionBackground"] = t["selection_background"].clone();
    t["foregroundBright"] = t["foreground"].clone();
    t["windows"] = json!({"personalizeAppsLight":light as u8,"personalizeSystemLight":light as u8,"colorPrevalence":(!light) as u8});
    t["extra"] = json!({"border":t["color8"],"gutter":t["color8"],"orange":t["color3"],"purple":t["color5"],"teal":t["color6"]});
    if !t["active_border_color"].is_null() {
        t["extra"]["activeBorder"] = t["active_border_color"].clone()
    }
    t["backgroundDark"] = json!(blend(
        t["background"].as_str().unwrap_or_default(),
        "#000000",
        0.25
    ));
    t["displayName"] = json!(title);
    t["section"] = json!("samarchy");
    let mut custom = prefs(dir.join("windows.json"))?;
    // Versions before 2.1 kept everything a linked theme came with, code included.
    let old_import = custom["section"] == "non-omarchy"
        && prefs(dir.with_file_name("bundled.json"))?[format!("{name}/colors.toml")].is_null();
    if old_import {
        custom = json!({"section":"community","source":custom["source"]});
    }
    let linked = old_import || custom["managed"] == true;
    // A theme from a GitHub link can't choose an extension to install.
    if !linked {
        let vs = prefs(dir.join("vscode.json"))?;
        t["vscode"] = json!({"extension":vs["extension"],"colorTheme":vs["name"]});
    }
    for (k, v) in custom.as_object().unwrap() {
        if let (Some(orig), Some(over)) = (t[k].as_object_mut(), v.as_object()) {
            orig.extend(over.clone())
        } else {
            t[k] = v.clone()
        }
    }
    t["name"] = json!(name);
    t["linked"] = json!(linked);
    // Old installs stamped "omarchy"/"non-omarchy"; fold those into the new names.
    t["section"] = json!(match t["section"].as_str() {
        Some("community") | Some("non-omarchy") => "community",
        Some("mine") => "mine",
        _ => "samarchy",
    });
    ensure!(
        t["displayName"].is_string()
            && ANSI
                .iter()
                .chain(
                    [
                        "background",
                        "foreground",
                        "accent",
                        "cursor",
                        "selectionForeground",
                        "selectionBackground",
                        "backgroundDark",
                        "foregroundBright"
                    ]
                    .iter()
                )
                .all(|k| t[*k].as_str().is_some_and(|h| h.len() == 7
                    && h.starts_with('#')
                    && h[1..].bytes().all(|b| b.is_ascii_hexdigit()))),
        "Incomplete palette {name}"
    );
    t["muted"] = muted(&t);
    let label = format!("Samarchy {}", t["displayName"].as_str().unwrap());
    if t["windowsTerminal"]["schemeName"].is_null() {
        t["windowsTerminal"] = json!({"schemeName":label})
    }
    if t["vscode"]["colorTheme"].is_null() && t["vscode"]["extension"].is_null() {
        t["vscode"] = json!({"extension":"samarchy-local.palette-themes","colorTheme":label})
    }
    Ok(t)
}
/// The collections, in the order they are listed.
pub const SECTIONS: [(&str, &str); 3] = [
    ("samarchy", "Omarchy"),
    ("community", "Community"),
    ("mine", "My themes"),
];
pub fn themes(root: &Path) -> Result<Vec<Value>> {
    let paths = fs::read_dir(root.join("themes"))?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<_>>>()?;
    let load_all = |paths: &[PathBuf]| {
        let mut list = vec![];
        for path in paths {
            if path.join("colors.toml").is_file() {
                match load(path) {
                    Ok(t) => list.push(t),
                    Err(e) => eprintln!("{}: {e}", path.display()),
                }
            }
        }
        list
    };
    // Hundreds of small files, which antivirus checks one by one, so read them side by side.
    let mut list = std::thread::scope(|scope| {
        let jobs: Vec<_> = paths
            .chunks(paths.len().div_ceil(8).max(1))
            .map(|part| scope.spawn(move || load_all(part)))
            .collect();
        jobs.into_iter()
            .flat_map(|job| job.join().unwrap())
            .collect::<Vec<_>>()
    });
    list.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    ensure!(!list.is_empty(), "No valid themes");
    Ok(list)
}
pub fn render(c: &Context, name: &str) -> Result<String> {
    let mut t = c.t.clone();
    t["theme_type"] = json!(if t["windows"]["personalizeAppsLight"] == 1 {
        "light"
    } else {
        "dark"
    });
    for (i, k) in ANSI.iter().enumerate() {
        if i >= 8 {
            t[format!("bright_{}", ANSI[i - 8])] = t[*k].clone();
        }
        for key in [
            format!("color{i}"),
            k.to_lowercase(),
            format!("{k}_foreground"),
        ] {
            t[key] = t[*k].clone()
        }
    }
    let [r, g, b] = rgb(t["background"].as_str().unwrap());
    t["background_rgb"] = json!(format!("{r},{g},{b}"));
    let template = read(c.root.join("templates").join(name))?;
    let mut result = String::new();
    for (i, part) in template.split("{{").enumerate() {
        if i == 0 {
            result.push_str(part);
            continue;
        }
        let (expr, tail) = part.split_once("}}").context("Bad template")?;
        match expr.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["mix", a, b, p] => result.push_str(&blend(
                t[*a].as_str().unwrap_or(a),
                t[*b].as_str().unwrap_or(b),
                p.trim_end_matches('%').parse::<f64>()? / 100.,
            )),
            [k] => result.push_str(
                t[*k]
                    .as_str()
                    .with_context(|| format!("Unknown template variable {k}"))?,
            ),
            _ => anyhow::bail!("Invalid expression {expr}"),
        }
        result.push_str(tail)
    }
    Ok(result)
}
#[test]
fn bundled() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let all = themes(root).unwrap();
    let folders = fs::read_dir(root.join("themes")).unwrap().count();
    assert_eq!(all.len(), folders, "a theme folder failed to load");
    for t in &all {
        let name = &t["name"];
        assert!(
            contrast(&t["foreground"], &t["background"]) >= 4.5,
            "{name}"
        );
        assert!(
            contrast(&t["muted"], &t["background"]) >= 3.,
            "{name} muted"
        );
        assert!(
            contrast(&t["muted"], &t["background"]) < contrast(&t["foreground"], &t["background"]),
            "{name} comments are as bright as the text"
        );
        assert!(t["vscode"]["colorTheme"].is_string(), "{name} editor theme");
        assert!(
            ["samarchy", "community"].contains(&t["section"].as_str().unwrap()),
            "{name} section"
        );
    }
    assert_eq!(
        all.iter().find(|t| t["name"] == "nord").unwrap()["background"],
        "#2e3440"
    );
}

#[test]
fn old_imports_only_bring_colors() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let dir = tmp.path().join("old");
    let colors = root.join("themes/nord/colors.toml");
    write(dir.join("colors.toml"), fs::read(colors)?)?;
    write(dir.join("vscode.json"), r#"{"extension":"a.b","name":"B"}"#)?;
    write(
        dir.join("windows.json"),
        r##"{"section":"non-omarchy","source":"x","selectionBackground":"#123456"}"##,
    )?;
    let t = load(&dir)?;
    assert_eq!(t["linked"], true);
    assert_eq!(t["vscode"]["extension"], "samarchy-local.palette-themes");
    assert_ne!(t["selectionBackground"], "#123456");
    assert_eq!(
        (&t["section"], &t["source"]),
        (&json!("community"), &json!("x"))
    );
    // Themes that came with those versions have the same mark, but are in the list.
    write(
        tmp.path().join("bundled.json"),
        r#"{"old/colors.toml":"1"}"#,
    )?;
    let t = load(&dir)?;
    assert_eq!(t["linked"], false);
    assert_eq!(t["vscode"]["extension"], "a.b");
    Ok(())
}

#[test]
fn omarchy_4_palettes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("sample");
    let mut text = String::from(
        "mode = \"light\"\n\naccent = \"#1e66f5\"\nselection = \"#ccd0da\"\nmuted = \"#acb0be\"\n\
         background = \"#eff1f5\"\nforeground = \"#4c4f69\"\nbright_foreground = \"#111111\"\n",
    );
    for (i, key) in ANSI[1..7].iter().enumerate() {
        text.push_str(&format!(
            "{key} = \"#11000{i}\"\nbright_{key} = \"#22000{i}\"\n"
        ));
    }
    write(dir.join("colors.toml"), text)?;
    let t = load(&dir)?;
    for (key, want) in [
        ("black", "#eff1f5"),
        ("white", "#4c4f69"),
        ("brightBlack", "#acb0be"),
        ("brightWhite", "#111111"),
        ("brightRed", "#220000"),
        ("selectionBackground", "#ccd0da"),
        ("selectionForeground", "#111111"),
        ("cursor", "#111111"),
    ] {
        assert_eq!(t[key], want, "{key}");
    }
    assert_eq!(t["windows"]["personalizeAppsLight"], 1);
    Ok(())
}

#[test]
fn named_and_alacritty_palettes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("sample");
    let mut named = String::from("foreground = '#abcdef'\nbackground = '0x000012'\n");
    let mut alacritty = format!(
        "[colors.primary]\n{named}[colors.selection]\nbackground = '#cccccc'\n[colors.normal]\n"
    );
    for (i, key) in ANSI[..8].iter().enumerate() {
        named.push_str(&format!(
            "{key} = '#11000{i}'\nbright_{key} = '#22000{i}'\n"
        ));
        alacritty.push_str(&format!("{key} = '#11000{i}'\n"));
    }
    write(dir.join("colors.toml"), &alacritty)?;
    assert!(load(&dir).is_err());
    alacritty.push_str("[colors.bright]\n");
    for (i, key) in ANSI[..8].iter().enumerate() {
        alacritty.push_str(&format!("{key} = '#22000{i}'\n"));
    }
    for text in [named, alacritty] {
        write(dir.join("colors.toml"), &text)?;
        let t = load(&dir)?;
        assert_eq!(t["background"], "#000012");
        assert_eq!(t["accent"], "#110004");
        assert_eq!(t["cursor"], "#abcdef");
        assert_eq!(t["brightRed"], "#220001");
        assert_eq!(t["color15"], "#220007");
        if text.starts_with('[') {
            assert_eq!(t["selectionBackground"], "#cccccc");
        }
    }
    Ok(())
}
