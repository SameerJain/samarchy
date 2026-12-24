//! Notepad++ colors: a style file for the text and custom dark mode colors for the window.
use crate::{
    Context, backup, clients, original,
    palette::{blend, rgb},
    read, write,
};
use anyhow::{Context as _, Result, ensure};
use regex::{Captures, Regex};
use serde_json::Value;
use std::fs;

const FILE: &str = "Samarchy.xml";

pub fn run(c: &Context) -> Result<()> {
    let dir = c.roaming.join("Notepad++");
    let config = dir.join("config.xml");
    let styles = dir.join("stylers.xml");
    let theme = dir.join("themes").join(FILE);
    if c.preinstall || !config.is_file() || !styles.is_file() {
        return Ok(());
    }
    if !c.restore {
        write(&theme, recolor(&c.t, &read(styles)?)?)?;
    }
    let raw = read(&config)?;
    let dark_mode = Regex::new(r#"<GUIConfig name="DarkMode"[^>]*>"#)?;
    // Versions before 8.0 have no such setting and can't follow a theme.
    let Some(current) = dark_mode.find(&raw) else {
        return Ok(());
    };
    let wanted = if !c.restore {
        themed(&c.t, current.as_str())
    } else if current.as_str().contains(FILE) {
        let saved = original(&config)?.unwrap_or_default();
        let saved = dark_mode.find(&saved).context("No Notepad++ backup")?;
        saved.as_str().to_owned()
    } else {
        current.as_str().to_owned()
    };
    if wanted != current.as_str() {
        // It saves its settings on exit, which would undo a change made while it is open.
        if clients::is_open(c, &["notepad++.exe"])? {
            ensure!(
                !c.restore && same_mode(current.as_str(), &wanted),
                "Close Notepad++ and retry"
            );
            return Ok(());
        }
        backup(&config)?;
        let mut next = raw.clone();
        next.replace_range(current.range(), &wanted);
        write(&config, next)?;
    }
    if c.restore && theme.is_file() {
        fs::remove_file(theme)?;
    }
    Ok(())
}

/// Only the window shades differ, so the new text colors still load on the next start.
fn same_mode(current: &str, wanted: &str) -> bool {
    let enabled = |tag: &str| tag.contains(r#" enable="yes""#);
    current.contains(FILE) && enabled(current) == enabled(wanted)
}

fn set_attribute(tag: &mut String, name: &str, value: &str) {
    let start = format!(" {name}=\"");
    let attribute = format!("{start}{value}\"");
    if let Some(at) = tag.find(&start) {
        let value_at = at + start.len();
        let length = tag[value_at..].find('"').map_or(0, |quote| quote + 1);
        tag.replace_range(at..value_at + length, &attribute);
    } else {
        let end = tag.trim_end_matches(['>', '/', ' ']).len();
        tag.insert_str(end, &attribute);
    }
}

fn themed(t: &Value, tag: &str) -> String {
    let get = |key: &str| t[key].as_str().unwrap_or_default();
    let (background, foreground) = (get("background"), get("foreground"));
    let shade = |amount| blend(background, foreground, amount);
    let dark = t["windows"]["personalizeAppsLight"] != 1;

    let mut tag = tag.to_owned();
    set_attribute(&mut tag, "enable", if dark { "yes" } else { "no" });
    set_attribute(&mut tag, "enableWindowsMode", "no");
    set_attribute(&mut tag, "darkThemeName", FILE);
    set_attribute(&mut tag, "lightThemeName", FILE);
    if !dark {
        return tag;
    }
    // 32 is Notepad++'s "customized" tone.
    set_attribute(&mut tag, "colorTone", "32");
    for (part, color) in [
        ("Top", background.to_owned()),
        ("Main", background.to_owned()),
        ("Active", shade(0.1)),
        ("MenuHotTrack", shade(0.18)),
        ("Error", blend(background, get("red"), 0.5)),
        ("Text", foreground.to_owned()),
        ("DarkText", shade(0.8)),
        ("DisabledText", get("muted").to_owned()),
        ("LinkText", get("accent").to_owned()),
        ("Edge", shade(0.3)),
        ("HotEdge", get("accent").to_owned()),
        ("DisabledEdge", shade(0.18)),
    ] {
        // Windows stores colors as blue, green, red.
        let [r, g, b] = rgb(&color);
        let value = u32::from_be_bytes([0, b, g, r]);
        set_attribute(&mut tag, &format!("customColor{part}"), &value.to_string());
    }
    tag
}

/// Recolors the user's own style list, so every language in it stays covered.
fn recolor(t: &Value, styles: &str) -> Result<String> {
    let get = |key: &str| t[key].as_str().unwrap_or_default().to_owned();
    let style = Regex::new(r#"<(WordsStyle|WidgetStyle) name="([^"]*)"[^>]*>"#)?;
    let recolored = style.replace_all(styles, |found: &Captures| {
        let name = found[2].to_uppercase();
        let (text, back) = if &found[1] == "WordsStyle" {
            (get(syntax_color(&name)), get("background"))
        } else if name == "CURRENT LINE BACKGROUND COLOUR" {
            let line = blend(&get("background"), &get("foreground"), 0.08);
            (get("foreground"), line)
        } else if let Some((text, back)) = window_colors(&name) {
            (get(text), get(back))
        } else {
            return found[0].to_owned();
        };
        let mut tag = found[0].to_owned();
        for (attribute, color) in [("fgColor", text), ("bgColor", back)] {
            if tag.contains(attribute) {
                set_attribute(&mut tag, attribute, &color[1..].to_uppercase());
            }
        }
        tag
    });
    Ok(recolored.into_owned())
}

/// Each language names its styles differently, so match on the words they share.
fn syntax_color(style: &str) -> &'static str {
    let has = |words: &[&str]| words.iter().any(|word| style.contains(word));
    if has(&["COMMENT"]) {
        "muted"
    } else if has(&["ERROR", "ILLEGAL", "DELETED"]) {
        "red"
    } else if has(&["STRING", "CHARACTER", "REGEX", "VERBATIM", "ADDED"]) {
        "green"
    } else if has(&["NUMBER", "ATTRIBUTE", "VALUE"]) {
        "yellow"
    } else if has(&["TYPE", "CLASS", "PREPROCESSOR", "ENTITY"]) {
        "cyan"
    } else if has(&["FUNC", "METHOD", "COMMAND", "TAG", "SECTION", "HEADER"]) {
        "blue"
    } else if has(&["WORD", "INSTRUCTION"]) {
        "magenta"
    } else {
        "foreground"
    }
}

/// Text and background, or nothing for marks and tab colors that should stand out.
fn window_colors(style: &str) -> Option<(&'static str, &'static str)> {
    let text = match style {
        "DEFAULT STYLE" | "GLOBAL OVERRIDE" | "ACTIVE TAB TEXT" => "foreground",
        "SELECTED TEXT COLOUR" | "MULTI-SELECTED TEXT COLOR" => {
            return Some(("selectionForeground", "selectionBackground"));
        }
        "INACTIVE TABS" => return Some(("muted", "backgroundDark")),
        "CARET COLOUR" | "MULTI-EDIT CARETS COLOR" => "cursor",
        "BRACE HIGHLIGHT STYLE"
        | "FOLD ACTIVE"
        | "ACTIVE TAB FOCUSED INDICATOR"
        | "URL HOVERED" => "accent",
        "BAD BRACE COLOUR" | "FIND STATUS: NOT FOUND" => "red",
        "FIND STATUS: MESSAGE" => "blue",
        "FIND STATUS: SEARCH END REACHED" => "green",
        "INDENT GUIDELINE STYLE"
        | "EDGE COLOUR"
        | "LINE NUMBER MARGIN"
        | "BOOKMARK MARGIN"
        | "CHANGE HISTORY MARGIN"
        | "FOLD"
        | "FOLD MARGIN"
        | "WHITE SPACE SYMBOL"
        | "ACTIVE TAB UNFOCUSED INDICATOR" => "muted",
        _ => return None,
    };
    Some((text, "background"))
}

#[test]
fn open_notepad_only_blocks_a_switch_between_light_and_dark() {
    let mut t = serde_json::json!({"background":"#102030","foreground":"#ffffff","red":"#ff0000",
        "muted":"#808080","accent":"#00ffff","windows":{"personalizeAppsLight":0}});
    let stock = r#"<GUIConfig name="DarkMode" enable="no" lightThemeName="" />"#;
    let dark = themed(&t, stock);
    // #102030 is 0x302010 once the bytes are swapped.
    assert!(dark.contains(r#" customColorTop="3153936""#));
    assert!(dark.ends_with("\" />") && dark.matches("lightThemeName").count() == 1);
    assert!(!same_mode(stock, &dark));
    t["background"] = "#000000".into();
    assert!(same_mode(&dark, &themed(&t, &dark)));
    t["windows"]["personalizeAppsLight"] = 1.into();
    assert!(!same_mode(&dark, &themed(&t, &dark)));
}
