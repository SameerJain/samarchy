//! Applies and restores themes against sample configs in a throwaway folder.
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

const APPS: &str = "vscode,cursor,obsidian,firefox,zen,thunderbird,alacritty,wezterm,noctty,nvim,discord,terminal,opencode,claude,powertoys,starship,jetbrains,qbittorrent,flow,rainmeter,omarchywm,vscodium,insiders,windsurf,sublime,zed,notepadpp,librewolf,waterfox,floorp,obs,t3code,codex,gemini,qwen,crush,pi,hermes,aider";

const FILES: &[(&str, &str)] = &[
    (
        "AppData/FlowLauncher/Settings/Settings.json",
        r#"{"Theme":"custom"}"#,
    ),
    (
        "Home/.glzr/zebar/omarchy/styles.css",
        ":root { --bg: #123456; }",
    ),
    (
        "Home/.glzr/glazewm/config.yaml",
        "focused_window:\r\n  border:\r\n    color: '#112233'",
    ),
    (
        "AppData/Code/User/settings.json",
        "{\n  // my settings\n  \"editor.fontSize\": 14,\n  \"workbench.colorTheme\": \"Monokai\",\n  \"workbench.colorCustomizations\": { \"editor.background\": \"#000000\" },\n}\n",
    ),
    (
        "AppData/Cursor/User/settings.json",
        "{\n  // cursor\n  \"editor.tabSize\": 2\n}\n",
    ),
    (
        "AppData/obsidian/obsidian.json",
        r#"{"vaults":{"v1":{"path":"VAULT"}}}"#,
    ),
    (
        "Vault/.obsidian/appearance.json",
        r#"{"enabledCssSnippets":["mine"]}"#,
    ),
    (
        "AppData/Mozilla/Firefox/profiles.ini",
        "[Profile0]\nIsRelative=1\nPath=Profiles/abc\n",
    ),
    (
        "AppData/Mozilla/Firefox/Profiles/abc/prefs.js",
        "user_pref(\"browser.startup.page\", 3);\n",
    ),
    (
        "AppData/Mozilla/Firefox/Profiles/abc/chrome/userChrome.css",
        "/* mine */\n#nav-bar { padding: 2px; }\n",
    ),
    (
        "AppData/zen/profiles.ini",
        "[Profile0]\nIsRelative=1\nPath=Profiles/z\n",
    ),
    (
        "AppData/zen/Profiles/z/prefs.js",
        "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", false);\n",
    ),
    (
        "AppData/alacritty/alacritty.toml",
        "[window]\nopacity = 0.9\n",
    ),
    ("Home/.config/wezterm/wezterm.lua", "return {}\n"),
    (
        "LocalAppData/noctty/config.ghostty",
        "\u{feff}theme = Dracula\r\n",
    ),
    ("LocalAppData/nvim/init.lua", "-- mine\n"),
    (
        "LocalAppData/Discord-PhoenixData/device_prefs.json",
        r#"{"keep":true}"#,
    ),
    (
        "AppData/Vencord/settings/settings.json",
        r#"{"autoUpdate": true, "enabledThemes": ["mine.css"], "plugins": {"ClientTheme": {"enabled": false, "color": "313338"}, "Other": {"enabled": true}}}"#,
    ),
    (
        "LocalAppData/Packages/Microsoft.WindowsTerminal_8wekyb3d8bbwe/LocalState/settings.json",
        r##"{"defaultProfile":"{61c54bbd-c2c6-5271-96e7-009a87ff44bf}","profiles":{"defaults":{},"list":[]},"schemes":[{"name":"Campbell","background":"#0C0C0C"}]}"##,
    ),
    (
        "Home/.config/opencode/cli.json",
        r#"{"model":"test","theme":{"name":"tokyonight","mode":"dark"}}"#,
    ),
    (
        "Home/.claude/settings.json",
        r#"{"env":{"FOO":"bar"},"permissions":{"allow":["Bash(ls)"]}}"#,
    ),
    ("Home/.t3/userdata/settings.json", r#"{"favorites":[]}"#),
    (
        "Home/.codex/config.toml",
        "model = \"x\"\n\n[tui]\nanimations = false\ntheme = \"dali\"\n\n[features]\nweb = true\n",
    ),
    (
        "Home/.gemini/settings.json",
        r#"{"ui":{"theme":"Dracula"},"mcpServers":{}}"#,
    ),
    ("Home/.qwen/settings.json", r#"{"model":{"name":"x"}}"#),
    (
        "LocalAppData/crush/crush.json",
        r#"{"options":{"tui":{"compact_mode":true}}}"#,
    ),
    ("Home/.pi/agent/settings.json", r#"{"theme":"dark"}"#),
    (
        "LocalAppData/hermes/config.yaml",
        "model: x\r\ndisplay:\r\n  compact: false\r\n  skin: ares\r\nother: 1\r\n",
    ),
    (
        "Home/.aider.conf.yml",
        "model: x\ntool-error-color: \"#ff0000\"\n",
    ),
    (
        "AppData/Thunderbird/profiles.ini",
        "[Profile0]\nIsRelative=1\nPath=Profiles/t\n",
    ),
    (
        "AppData/Thunderbird/Profiles/t/prefs.js",
        "user_pref(\"mail.ui.theme\", 0);\n",
    ),
    (
        "AppData/Thunderbird/Profiles/t/chrome/userChrome.css",
        "/* mine */\n",
    ),
    (
        "LocalAppData/Microsoft/PowerToys/settings.json",
        r#"{"version":"0.0","theme":"system","general":{"startup":false}}"#,
    ),
    ("Home/.config/starship.toml", "format = \"$directory\"\n"),
    (
        "AppData/qBittorrent/qBittorrent.ini",
        "[Meta]\r\nMigrationVersion=8\r\n\r\n[Preferences]\r\nGeneral\\CloseToTrayNotified=true\r\n",
    ),
    (
        "AppData/VSCodium/User/settings.json",
        "{\n  \"workbench.colorTheme\": \"Monokai\"\n}\n",
    ),
    (
        "AppData/Code - Insiders/User/settings.json",
        "{\n  // insiders\n}\n",
    ),
    ("AppData/Windsurf/User/settings.json", "{}\n"),
    (
        "AppData/Sublime Text/Packages/User/Preferences.sublime-settings",
        "{\n\t// mine\n\t\"font_size\": 11,\n\t\"color_scheme\": \"Monokai.sublime-color-scheme\",\n}\n",
    ),
    (
        "AppData/Zed/settings.json",
        "// Zed settings\n{\n  \"theme\": {\n    \"mode\": \"system\", // follow Windows\n    \"light\": \"One Light\",\n    \"dark\": \"One Dark\"\n  },\n  \"vim_mode\": true\n}\n",
    ),
    (
        "AppData/Notepad++/config.xml",
        "<NotepadPlus>\r\n    <GUIConfigs>\r\n        <GUIConfig name=\"ToolBar\" visible=\"yes\" />\r\n        <GUIConfig name=\"DarkMode\" enable=\"no\" colorTone=\"0\" customColorTop=\"2105376\" enableWindowsMode=\"yes\" darkThemeName=\"DarkModeDefault.xml\" lightThemeName=\"\" />\r\n    </GUIConfigs>\r\n</NotepadPlus>\r\n",
    ),
    (
        "AppData/Notepad++/stylers.xml",
        "<NotepadPlus>\r\n<LexerStyles><LexerType name=\"c\">\r\n<WordsStyle name=\"COMMENT LINE\" styleID=\"2\" fgColor=\"008000\" bgColor=\"FFFFFF\" fontStyle=\"0\" />\r\n</LexerType></LexerStyles>\r\n<GlobalStyles>\r\n<WidgetStyle name=\"Default Style\" styleID=\"32\" fgColor=\"000000\" bgColor=\"FFFFFF\" fontName=\"Courier New\" />\r\n<WidgetStyle name=\"Mark Style 1\" styleID=\"25\" bgColor=\"00FFFF\" />\r\n</GlobalStyles>\r\n</NotepadPlus>\r\n",
    ),
    (
        "AppData/librewolf/profiles.ini",
        "[Profile0]\nIsRelative=1\nPath=Profiles/l\n",
    ),
    ("AppData/librewolf/Profiles/l/prefs.js", "\n"),
    (
        "AppData/Waterfox/profiles.ini",
        "[Profile0]\nIsRelative=1\nPath=Profiles/w\n",
    ),
    ("AppData/Waterfox/Profiles/w/prefs.js", "\n"),
    (
        "AppData/Floorp/profiles.ini",
        "[Profile0]\nIsRelative=1\nPath=Profiles/f\n",
    ),
    ("AppData/Floorp/Profiles/f/prefs.js", "\n"),
    (
        "AppData/obs-studio/user.ini",
        "[General]\r\nFirstRun=true\r\n\r\n[Appearance]\r\nFontScale=10\r\nTheme=com.obsproject.Yami.Rachni\r\n\r\n[Basic]\r\nProfile=Untitled\r\n",
    ),
    (
        "AppData/JetBrains/IntelliJIdea2024/options/colors.scheme.xml",
        r#"<application><component name="LafManager"><global_color_scheme name="Darcula" /></component></application>"#,
    ),
];

// These apps rewrite their own JSON layout, so compare content instead of bytes.
const REFORMATTED: [&str; 13] = [
    "FlowLauncher/Settings/Settings.json",
    "obsidian/obsidian.json",
    ".obsidian/appearance.json",
    "Vencord/settings/settings.json",
    "LocalState/settings.json",
    ".config/opencode/cli.json",
    ".claude/settings.json",
    "PowerToys/settings.json",
    ".t3/userdata/settings.json",
    ".gemini/settings.json",
    ".qwen/settings.json",
    "crush/crush.json",
    ".pi/agent/settings.json",
];

#[derive(Debug, PartialEq)]
enum Content {
    Bytes(Vec<u8>),
    Json(Value),
}

fn snapshot(root: &Path) -> BTreeMap<String, Content> {
    let mut files = BTreeMap::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let key = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if key.ends_with(".bak-samarchy") {
                continue;
            }
            let bytes = fs::read(&path).unwrap();
            let content = if REFORMATTED.iter().any(|s| key.ends_with(s)) {
                let mut json: Value = serde_json::from_slice(&bytes).unwrap();
                // T3 Code only switches when this time changes. An empty name is its own theme.
                if key.contains(".t3/") {
                    let json = json.as_object_mut().unwrap();
                    json.remove("defaultThemeSetAt");
                    json.retain(|k, v| k != "defaultTheme" || v != "");
                }
                Content::Json(json)
            } else {
                Content::Bytes(bytes)
            };
            files.insert(key, content);
        }
    }
    files
}

fn changed<'a>(
    old: &'a BTreeMap<String, Content>,
    new: &'a BTreeMap<String, Content>,
) -> Vec<&'a String> {
    old.keys()
        .chain(new.keys().filter(|k| !old.contains_key(*k)))
        .filter(|k| old.get(*k) != new.get(*k))
        .collect()
}

fn run(root: &Path, history: bool, args: &[&str]) {
    let log = root.with_extension("log");
    let out = fs::File::create(&log).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_samarchy"));
    cmd.args(["--apply", "-Apps", APPS])
        .args(args)
        .env("APPDATA", root.join("AppData"))
        .env("LOCALAPPDATA", root.join("LocalAppData"))
        .env("USERPROFILE", root.join("Home"))
        .env("SAMARCHY_BASELINE", root.join("baseline.json"))
        // No extension installs, admin prompts or closing this PC's real apps.
        .env("SAMARCHY_TEST", "1")
        .env_remove("SAMARCHY_TEST_HISTORY")
        .stdout(out.try_clone().unwrap())
        .stderr(out);
    if history {
        cmd.env("SAMARCHY_TEST_HISTORY", "1");
    }
    let mut child = cmd.spawn().unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if start.elapsed() > Duration::from_secs(180) {
            child.kill().unwrap();
            child.wait().unwrap();
            break None;
        }
        sleep(Duration::from_millis(20));
    };
    let text = fs::read_to_string(log).unwrap();
    assert!(status.is_some_and(|s| s.success()), "{args:?}\n{text}");
}

#[test]
fn exe_needs_no_visual_cpp_runtime() {
    let exe = fs::read(env!("CARGO_BIN_EXE_samarchy")).unwrap();
    for dll in [
        b"VCRUNTIME140".as_slice(),
        b"vcruntime140",
        b"api-ms-win-crt",
    ] {
        assert!(!exe.windows(dll.len()).any(|w| w == dll));
    }
}

#[test]
fn apply_is_idempotent_and_undo_and_restore_give_back_the_originals() {
    let tmp = tempfile::tempdir().unwrap();
    let root = &tmp.path().join("sandbox");
    let read = |path: &str| fs::read_to_string(root.join(path)).unwrap();
    let state =
        || -> Value { serde_json::from_str(&read("LocalAppData/Samarchy/picker.json")).unwrap() };
    let vault = root.join("Vault").to_string_lossy().replace('\\', "/");
    for (path, text) in FILES {
        let path: PathBuf = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text.replace("VAULT", &vault)).unwrap();
    }
    let original = snapshot(root);

    run(root, false, &["-Theme", "nord"]);
    let applied = snapshot(root);
    assert_eq!(
        read("LocalAppData/Discord-PhoenixData/device_prefs.json"),
        r#"{"keep":true}"#
    );
    assert!(read("AppData/Vencord/settings/settings.json").contains("samarchy.css"));
    assert!(
        root.join("AppData/qBittorrent/samarchy-theme/config.json")
            .is_file()
    );
    let ide = "AppData/JetBrains/IntelliJIdea2024";
    let icls = format!("{ide}/colors/Samarchy.icls");
    let nord = regex::Regex::new(
        r#"(?s)<option name="TEXT">\s*<value>.*?name="BACKGROUND" value="2e3440""#,
    )
    .unwrap();
    assert!(nord.is_match(&read(&icls)));
    assert!(
        read(&format!("{ide}/options/colors.scheme.xml"))
            .contains(r#"global_color_scheme name="Samarchy""#)
    );
    let vim = read("LocalAppData/nvim/colors/samarchy.vim");
    assert!(!vim.contains("{{") && vim.rfind("let g:colors_name") > vim.find("hi clear"));
    let flow: Value =
        serde_json::from_str(&read("AppData/FlowLauncher/Settings/Settings.json")).unwrap();
    assert_ne!(flow["Theme"], "custom");
    assert!(
        root.join("Home/Documents/Rainmeter/Skins/Samarchy/Samarchy.ini")
            .is_file()
    );
    assert!(!read("Home/.glzr/zebar/omarchy/styles.css").contains("#123456"));
    assert!(!read("Home/.glzr/glazewm/config.yaml").contains("#112233"));
    for (file, text) in [
        ("AppData/VSCodium/User/settings.json", "\"Nord\""),
        ("AppData/Code - Insiders/User/settings.json", "\"Nord\""),
        ("AppData/Windsurf/User/settings.json", "\"Nord\""),
        (
            "AppData/Sublime Text/Packages/User/Preferences.sublime-settings",
            "\"color_scheme\": \"Samarchy.sublime-color-scheme\",",
        ),
        ("AppData/Zed/settings.json", "\"theme\": \"Samarchy\",\n"),
        (
            "AppData/Notepad++/config.xml",
            r#"name="DarkMode" enable="yes" colorTone="32" customColorTop="4207662" enableWindowsMode="no" darkThemeName="Samarchy.xml""#,
        ),
        (
            "AppData/Notepad++/themes/Samarchy.xml",
            r#"fgColor="D8DEE9" bgColor="2E3440" fontName="Courier New""#,
        ),
        (
            "AppData/Notepad++/themes/Samarchy.xml",
            r#"bgColor="00FFFF""#,
        ),
        (
            "AppData/librewolf/Profiles/l/chrome/userChrome.css",
            "#2e3440",
        ),
        (
            "AppData/Waterfox/Profiles/w/chrome/userChrome.css",
            "#2e3440",
        ),
        ("AppData/Floorp/Profiles/f/chrome/userChrome.css", "#2e3440"),
        (
            "Home/.t3/userdata/settings.json",
            r#""defaultTheme": "samarchy""#,
        ),
        ("Home/.t3/userdata/themes/samarchy.json", "#2e3440"),
        (
            "Home/.codex/config.toml",
            "animations = false\ntheme = \"samarchy\"",
        ),
        ("Home/.codex/themes/samarchy.tmTheme", "#2e3440"),
        ("Home/.gemini/settings.json", "samarchy.json"),
        ("Home/.gemini/samarchy.json", "#2e3440"),
        ("Home/.qwen/settings.json", "samarchy.json"),
        ("Home/.qwen/samarchy.json", "#2e3440"),
        (
            "LocalAppData/crush/crush.json",
            r#""active_theme": "samarchy""#,
        ),
        ("Home/.config/crush/themes/samarchy.json", "#2e3440"),
        ("Home/.pi/agent/settings.json", r#""theme": "samarchy""#),
        ("Home/.pi/agent/themes/samarchy.json", "#81a1c1"),
        ("LocalAppData/hermes/config.yaml", "  skin: samarchy"),
        ("LocalAppData/hermes/skins/samarchy.yaml", "#81a1c1"),
        (
            "Home/.aider.conf.yml",
            "assistant-output-color: \"#81a1c1\"",
        ),
        ("AppData/obs-studio/user.ini", "Theme=com.samarchy.Theme"),
        (
            "AppData/obs-studio/themes/Samarchy.ovt",
            "extends: 'com.obsproject.Yami';",
        ),
    ] {
        assert!(read(file).contains(text), "{file} is missing {text}");
    }

    run(root, false, &["-Theme", "nord"]);
    let again = snapshot(root);
    assert!(
        changed(&applied, &again).is_empty(),
        "second apply changed {:?}",
        changed(&applied, &again)
    );

    let problems = || -> Vec<String> {
        run(root, true, &["--check"]);
        let p = state();
        let apps = p["health"].as_object().unwrap();
        apps.keys()
            .filter(|k| p["health"][*k]["problem"].is_string())
            .cloned()
            .collect()
    };
    let none: [&str; 0] = [];
    run(root, true, &["-Theme", "nord", "-Wallpaper", "keep"]);
    run(root, true, &["-Theme", "catppuccin-latte"]);
    assert_eq!(problems(), none);
    // Zed was open and saved the settings it had in memory.
    let zed = root.join("AppData/Zed/settings.json");
    let themed = fs::read(&zed).unwrap();
    let own = FILES.iter().find(|f| zed.ends_with(f.0)).unwrap().1;
    fs::write(&zed, own).unwrap();
    assert_eq!(problems(), ["zed"]);
    fs::write(&zed, themed).unwrap();
    assert_eq!(problems(), none);
    let p = state();
    assert_eq!(p["history"].as_array().unwrap().len(), 2);
    assert_eq!(p["health"]["flow"]["status"], "ok");
    assert_eq!(p["wallpapers"]["nord"], "keep");
    assert!(!nord.is_match(&read(&icls)));
    assert!(read("AppData/Notepad++/config.xml").contains(r#"enable="no""#));
    assert!(read("AppData/obs-studio/themes/Samarchy.ovt").contains("Yami.Light"));

    run(root, true, &["--undo"]);
    let p = state();
    assert_eq!(p["theme"], "nord");
    assert_eq!(p["undo"], json!(null));
    assert!(nord.is_match(&read(&icls)));
    assert_eq!(problems(), none);

    run(root, true, &["-Restore"]);
    assert_eq!(problems(), none);
    assert!(!root.join(icls).exists());
    let after = snapshot(root);
    let lost: Vec<_> = original
        .keys()
        .filter(|k| original.get(*k) != after.get(*k))
        .collect();
    assert!(lost.is_empty(), "restore did not give back {lost:?}");
    let left: Vec<_> = after
        .keys()
        .filter(|k| {
            [
                "Sublime",
                "Zed",
                "Notepad++",
                "obs-studio",
                "samarchy.json",
                "samarchy.tmTheme",
                "samarchy.yaml",
            ]
            .iter()
            .any(|app| k.contains(app))
                && !original.contains_key(*k)
        })
        .collect();
    assert!(left.is_empty(), "restore left {left:?}");
}
