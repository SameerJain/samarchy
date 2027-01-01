# Samarchy reference

[Back to the README](../README.md)

## Build from source

Use stable Rust and the Windows MSVC build tools. To update, run `git pull --ff-only` and rebuild.

```powershell
git clone https://github.com/SameerJain/samarchy.git
cd samarchy
cargo build --locked --release --manifest-path native/Cargo.toml
New-Item dist -ItemType Directory -Force
Copy-Item native/target/release/samarchy.exe dist/Samarchy.exe
dist\Samarchy.exe
```

## Portable install

Extract Samarchy-win-x64.zip from the [latest release](https://github.com/SameerJain/samarchy/releases/latest) and run dist\Samarchy.exe.

## Command line

Run these from the installation folder.

```powershell
dist\Samarchy.exe --install https://github.com/owner/samarchy-name-theme
dist\Samarchy.exe -Theme nord -Apps terminal,vscode -Wallpaper keep
dist\Samarchy.exe -Restore -Apps flow,obsidian
dist\Samarchy.exe --undo
dist\Samarchy.exe --check
dist\Samarchy.exe --update
```

For a silent install, run `Samarchy-Setup.exe --quiet`.

## What gets themed
- **Windows Terminal** — scheme `Samarchy <Name>`, set as default. Profiles with
  their own colors, such as Windows PowerShell and Ubuntu, follow it too. So does the tab bar, with a window theme called
  `Samarchy`. **Restore originals** brings your own colors and window theme back. Works with
  Store, Preview and unpackaged installs, all of them if you have more than one; pre-install puts every theme's scheme in, keeping yours.
- **VS Code** — `workbench.colorTheme` set to the choice from the theme's own editor theme
  (name + extension from the theme's `vscode.json`). Extensions auto-install on
  apply. Only the theme line changes, so comments and your own
  `colorCustomizations` stay as they are. A theme is matched by name first, then
  checked for similar colors. If the extension can't be installed, or the theme has no `vscode.json`,
  it uses a generated local palette extension (`samarchy-local.palette-themes`),
  built offline from the palette by the native editor integration.
- **Cursor, VSCodium, VS Code Insiders and Windsurf** — same theme-name treatment
  as VS Code (they share the settings format), including the generated palette extension and the copy-from-VS-Code fallback
  for marketplace-only themes.
- **Windows** — dark/light mode, accent color, desktop wallpaper (the theme's
  art from `themes\<theme>\backgrounds\`, first file by name). Windows uses **Fill** by default.
  It crops the edges when the image and screen have different aspect ratios.
  If a theme has several backgrounds, Samarchy assigns one per monitor via `IDesktopWallpaper`. The set and order match upstream [omarchy-themes-backgrounds](https://github.com/omacom/omarchy-themes-backgrounds); where we had the same picture at a higher resolution we kept ours. Bundled wallpapers are resized to cover a 4K screen and saved as WebP to keep the download small, except where that would not make them smaller. Windows 11 shows them directly, and Windows 10 gets a PNG copy. `-Wallpaper <path|keep>` overrides.
- **Notepad++** — `Samarchy.xml`, your own style list recolored so every language
  stays covered, plus custom dark mode colors for the window. Notepad++ only
  reads its colors when it starts, so Samarchy closes it the normal way and opens
  it again with your tabs. Needs version 8 or newer.
- **Sublime Text** — a `Samarchy.sublime-color-scheme` in `Packages/User`,
  selected in your preferences. Changes show at once.
- **Zed** — a `Samarchy` theme file, selected in `settings.json`. Changes show at once. If Zed has its own
  version of the theme (built in, or an extension you installed), that one is used.
- **OBS Studio** — a `Samarchy` theme built on OBS's own Yami. OBS reads it at
  startup, and has to be closed for the first switch and for restoring.
- **Flow Launcher** — a `Samarchy` theme file in the palette's own colors, based on
  Flow's Win11Light (stopped first so it can't revert the write, then restarted).
- **PowerToys** — set to follow Windows, so its open windows change with it.
- **PowerShell (5.1 + 7, incl. VS Code integrated)** — PSReadLine colors + prompt
  in theme green/accent. Idempotent block marked `# >>> Samarchy`. Windows
  blocks PowerShell 5.1 scripts by default, so Samarchy skips 5.1 until you run
  `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` in it.
- **Obsidian** — per-theme snippet `samarchy-<theme>.css`, rendered into every
  vault from upstream Omarchy's official `obsidian.css.tpl` template and enabled
  automatically; base theme flips dark/light with the palette. Stopped first so
  it can't revert the write, then relaunched.
- **Browsers** — Chrome, Chromium and Brave get the theme's browser color,
  the way upstream Omarchy sets it: the `BrowserThemeColor` policy (theme's
  `chromium.theme`, else background). Dark/light follows Windows. Open browsers
  are told to reload it (`--refresh-platform-policy`), which can take a few
  minutes, mostly right after the browser started. Samarchy looks at the color
  the browser saved in its `Local State` file and tells you if it has to be
  reopened. **Restart apps** does that for you. `HKCU\SOFTWARE\Policies` is admin-owned, so
  the first apply asks Windows for admin once to let you write those keys;
  later switches never prompt. That permission stays after **Restore originals**
  and after uninstalling. **Edge** ignores that policy, so it only follows
  Windows light and dark.
- **Zen Browser** — writes a backed-up `userChrome.css` block that themes Zen's
  sidebars, tab list, URL bar, toolbar, selection, and status panel. Restart
  Zen after applying so Firefox chrome reloads the stylesheet. **Restart apps**
  does it for you.
- **Firefox, LibreWolf, Waterfox, Floorp and Thunderbird** — same backed-up `userChrome.css` block as Zen,
  for every profile. Restart them after applying. **Restart apps** does it for the browsers. It uses the Windows
  Restart Manager, the way an installer does, so nothing is closed by force. The setting that lets them read it
  goes in `user.js` too, so a browser that's open while you apply can't undo it.
- **Alacritty** — writes `samarchy.toml` next to `alacritty.toml` and adds an
  `import` line under `general` (or asks you to add it if you already import other files).
- **Noctty** — writes `samarchy.ghostty` next to `config.ghostty` and adds a line that includes it. Press
  `Ctrl+Shift+,` in windows that are already open.
- **WezTerm** — writes a `Samarchy` color scheme to `~/.config/wezterm/colors`.
  Set `config.color_scheme = 'Samarchy'` once; later applies update it live.
  Restore leaves this scheme alone, since your own config names it. Delete that line to go back.
- **Discord** — Discord's own Nitro client themes are saved on your account,
  so no app can set them locally. With Vencord (or Vesktop/Equicord), the
  built-in **ClientTheme** plugin, Vencord's recreation of that Nitro feature,
  is switched on and an `samarchy.css` theme sets its color plus accent and
  text. BetterDiscord gets the same theme. The CSS covers Discord's
  highlight/match colors too (hover, active, message/keyword highlight,
  mention, interactive selection, and `::selection` tinted from the accent),
  so search and message highlights match the theme. The first apply restarts Discord
  once to switch these on (Discord rewrites its settings from memory); after
  that the theme file is just rewritten and Discord updates live. With neither installed it stages the CSS and links the
  Vencord and BetterDiscord downloads. **Discord Phoenix** has no local theme
  file to write, so it follows Windows light/dark instead (Appearance >
  Same as Device Theme, set once); its own colors stay in Discord and the
  picker never closes it.
- **Spotify** — with [Spicetify](https://spicetify.app) installed, a `Samarchy`
  color scheme is generated and applied (`spicetify apply`). Without it Spotify
  is skipped; Spotify has no color setting of its own.
- **Microsoft Office** — set to "Use system setting", so it follows the
  dark/light mode above. Office has no custom colors.
- **Starship** — `[palettes.samarchy]` generated from the palette, `palette`
  set at the top of the file where TOML reads it.
- **Console** — classic `cmd`/PS 5.1 palette slots recolored (slots 0/7 take
  background/foreground so text stays readable). Colors saved for one window, such as
  the blue Windows PowerShell, are set aside until you restore. Open a new window to see it.
- **Desktop + folder icons** — generated per-theme folder/Recycle Bin/This PC icons.
  Windows 11 only reads the folder icon from a machine-wide setting, so it asks for admin
  the first time and once more on `-Restore`, and every account on the PC sees the icon. The
  setting points at `%ProgramData%\Samarchy\folder.ico`, and switching themes swaps that file.
- **lazygit** — generated theme from the palette. **btop** — the theme's own
  `btop.theme` per theme; themes without one get upstream Omarchy's btop template filled
  from the palette.
- **bat + delta** — their `ansi` syntax theme, which uses your terminal's own
  colors, so it fits every theme. Restore only puts the theme setting back; the rest of the config stays.
- **fzf + eza** — `FZF_DEFAULT_OPTS` / `EZA_COLORS` generated from the palette.
- **mintty (Git Bash)** — `~/.minttyrc` palette generated (only if you had none).
- **Neovim** — for a LazyVim config, drops the theme's own `neovim.lua` plugin
  spec into `lua\plugins\samarchy-theme.lua`. Without LazyVim, or when the theme
  has no spec, it writes a `colors\samarchy.vim` colorscheme from the palette and a
  `plugin\samarchy.vim` that loads it. Files you wrote under those names are left alone.
- **OpenCode** — version 2 gets a custom Samarchy theme per palette
  (`~/.config/opencode/themes/samarchy-<theme>.json`, hue steps derived from
  the palette) and selected in `cli.json` (`theme.name` + light/dark mode).
  Version 1 can't read that format, so its `tui.json` gets OpenCode's `system` theme,
  which uses your terminal's colors. Restore only puts the theme settings back.
- **Claude Code** — a custom theme rendered from the palette
  (`~/.claude/themes/samarchy.json`, `theme: custom:samarchy`); running sessions
  hot-reload it when the file changes.
- **T3 Code** — a theme in `~/.t3/userdata/themes/samarchy.json`, set as the default in
  T3 Code's `settings.json`. Restore clears that default, or puts back the one that was
  there. A theme you picked inside the app before Samarchy has to be picked again.
- **Codex CLI** — `~/.codex/themes/samarchy.tmTheme`, selected under `[tui]` in
  `config.toml`. It colors code and diffs; the rest follows your terminal. The Codex
  desktop app is not themed.
- **Gemini CLI and Qwen Code** — `samarchy.json` in `~/.gemini` or `~/.qwen`, selected
  in that folder's `settings.json`.
- **Crush** — `~/.config/crush/themes/samarchy.json`, selected in
  `%LOCALAPPDATA%\crush\crush.json`.
- **Pi** — `~/.pi/agent/themes/samarchy.json`, selected in Pi's `settings.json`.
- **Hermes Agent** — `skins\samarchy.yaml`, selected under `display` in `config.yaml`. Both
  `%LOCALAPPDATA%\hermes` and `~/.hermes` are covered.
- **Aider** — color lines in `~/.aider.conf.yml`. `dark-mode` and `light-mode` are turned
  off while a theme is on, because either one makes Aider ignore those colors.
- **JetBrains IDEs** (CLion/GoLand/IntelliJ/PyCharm/RustRover/WebStorm) —
  a generated `Samarchy.icls` editor scheme (background, text, caret, selection,
  gutter and syntax accents from the palette, on the `Default`/`Darcula` parent
  for everything else) is written per IDE and selected; reopen the IDE to load
  it. IDE chrome and plugins are untouched, and a
  `Samarchy.icls` you wrote yourself is left alone. The baseline records each IDE's scheme, so restore
  puts your own back and removes the generated scheme.
- **Rainmeter** — `Samarchy` skin (clock + date + accent bar); `Samarchy.ini` is
  rewritten with the theme colors on each apply. The skin opens by itself only
  the first time, and only if Rainmeter is running. After that, applying a theme
  never opens Rainmeter or a skin you closed; load it from Rainmeter's own menu.
- **qBittorrent** — a folder UI theme (`%APPDATA%\qBittorrent\samarchy-theme`:
  `config.json` palette, torrent-state and log colors, plus a small
  `stylesheet.qss`) is rewritten on each apply and selected in
  `qBittorrent.ini`. qBittorrent loads it at startup, so reopen it. It keeps
  its settings in memory, so the first switch to the theme waits until you
  quit it from the tray; after that, every apply just rewrites the folder.
  Restore puts your original `qBittorrent.ini` back and removes the folder.
- **Lively Wallpaper** — installed (`winget`, free/open-source) for animated
  wallpapers; static theme art remains the default.
- **Tiling desktop** (GlazeWM + Zebar top bar, from
  [partham20/omarchy-windows](https://github.com/partham20/omarchy-windows)) —
  the bar (`styles.css` + `popup.css` variables and hover tint), popups, and
  both GlazeWM border colors (focused/other) follow every theme. It recolors
  the installed files under `~/.glzr` in place, so it works from the release
  ZIP with no `vendor\omarchy-wm` checkout; the pre-theme copies are saved
  under `~/.glzr\samarchy-originals` (older installs used `omarchy-originals`,
  which restore still reads) and restore puts them back. Tick
  **Tiling WM + bar**.
- **glow / lazydocker** — follow the terminal palette already; nothing to set.

## Your own themes

**Customize** saves a copy in `themes\my-<name>` with 22 colors and the wallpapers.
Whether it counts as light or dark comes from its background and text colors. Every app gets colors made
from that palette, so a copy of a theme that has its own VS Code or Neovim theme
won't use that one. Folder icons come from the theme you took the wallpaper from.
VS Code and similar editors may need **Developer: Reload Window** to list a new theme.
If you edit a theme and apply it again, **Undo last change** can't bring back its old colors.
You can't delete a theme while it's active or needed for undo.

## Honest limits (Windows, not Linux)
No full File Explorer theming, native context-menu theming, or Hyprland-style
animations without hacky system patchers — not doing that to your PC. Apps
that hold settings in memory (Flow, Obsidian, Discord, Notepad++) are stopped first,
never force-written while open. The browser color is a browser policy, so
Chrome shows "Managed by your organization" while it's set (`-Restore` removes
it). Zen and Firefox only read `userChrome.css` at startup, so they need a
restart.

## Not auto-modified (by design)
The OpenCode desktop app keeps its theme in browser storage, so only OpenCode in the terminal is
themed. Goose uses your terminal's colors, and Copilot CLI only has fixed palettes.
Notion, Slack, WhatsApp, Zoom and Steam have no supported local theme file; Slack's sidebar colors are a
per-account setting. Discord's Nitro client themes are account state, which is
why the Vencord ClientTheme route above is used. Telegram only loads a theme
when you open the file yourself. Kitty has no native Windows
build, so it isn't covered (use WezTerm or Alacritty).

## Restore data

`factory\baseline.json` is machine-specific and ignored by Git. The first apply
on a machine records the current Windows, editor, launcher, console, and icon
settings there, before changing anything, and `-Restore` puts those back.

## Themes

### Omarchy (29)
anduril-bluechip, bluedotrb, catppuccin, catppuccin-latte, dotrb, ethereal,
everforest, flexoki-dark, flexoki-light, gruvbox, hackerman, jade-horse,
kanagawa, last-horizon, lumon, lupine, matte-black, miasma, nord, osaka-jade,
retro-82, ristretto, rose-pine, solitude, starship, tokyo-night, vantablack,
void, white.

The first 24 plus Osaka Jade track upstream Omarchy; bluedotrb, dotrb,
flexoki-dark and void are community Omarchy themes (from
[awesome-omarchy](https://github.com/Wheel-Smith/awesome-omarchy)) vendored
with the same folder format and wallpapers up to 4K.

### Community (105)
aamis, aetheria, afterburn, agentuity, akane, amberbyte, aonagi,
arc-blueberry, ash, aura, ayaka, ayu-dark, ayu-light, ayu-mirage, batou,
bauhaus, bellerophon, blackgold, blackmoney, blackturq, castle-on-a-lake,
cbrpnkd, city-783, cobalt2, coffee-day, coppernight, crimson-gold, cumulus,
dazzle-dawn, dazzle-dusk, demon, dos-moos, dracula, elysian, event-horizon,
evergarden, felix, fiery-ocean, fire-and-shadow, fireside, firesky,
flower-fruit-mountain, forest-green, forest-night, frost, futurism, giants,
gold-rush, greek-noir, green-garden, green-mosaic, harbor, harbordark, haven,
hermarchy, hollow-knight, ibm, inkypinky, kanso, kimiko, koyanagi, labra,
liftoff, mars, matrix, mechanoonna, midnight, monokai, moodpeak,
nagai-poolside, narnia, nes, oligarchy, omalaunch-dawn, one-dark-pro, outpost,
oxford, oxocarbon, pina, pulsar, purplewave, quattro, rose-of-dune, saga,
sakura, sakura-mochi, sapphire, serenity, shades-of-jade, snow, solarized,
solarized-light, space-monkey, spectra, sumi, sunset, synthwave-84, temerald,
the-greek, tokyo-night-v2, turbonite, vhs80, waveform-dark, white-gold,
zonda-zoom.

Fan-made Omarchy-format themes vendored from their authors' GitHub repos
(each folder's `windows.json` `source` credits the repo; most came via
[awesome-omarchy](https://github.com/Wheel-Smith/awesome-omarchy) and
[aorumbayev/awesome-omarchy](https://github.com/aorumbayev/awesome-omarchy)).
Only themes whose repo has an open license are added now. Where a repo used the newer named palette keys (`red =`, `bright_red =`, …)
or an `alacritty.toml`, the palette was converted to canonical
`color0`–`color15` form; each theme ships its author's first wallpaper
at up to 2560px to keep the release zip sane. Their `btop.theme` and
`chromium.theme` are kept where provided. Their own `neovim.lua` is not
bundled because it is code. Where a well-known plugin has the same theme, Samarchy
ships its own short `neovim.lua` for it, and the rest get the generated colors. Editor mappings
with no working marketplace extension use the generated local palette theme.
Themes imported through **Get themes** > **Install from a GitHub link** appear under **Community**.
Only their colors and wallpapers are used. `neovim.lua` and `vscode.json` are ignored.
Pictures over 50 million pixels or 64 MB are refused.


## Layout
```
samarchy/
  themes/        one theme folder per theme:
                 colors.toml, backgrounds/, optional light.mode, vscode.json,
                 btop.theme, neovim.lua, chromium.theme, preview.png, and
                 windows.json (Windows-only extras: backgroundDark, display
                 name, section — samarchy or community)
  templates/     upstream Omarchy's app templates (Obsidian, btop, Chromium)
  native/src/    Rust picker, tray, updater, palette parser and integrations
  integrations/  apps.json lists labels, detection and order
  icons/         generated folder/recycle/this-pc icons per theme
  native/tests/  sandboxed apply, undo and restore check
  factory/       local-only restore baseline (not committed)
  vendor/        optional tiling WM dependency instructions
  app/           Windows icon
```

## Adding an app
Add the handler to the matching module in `native/src`, route the app key in
`main.rs`, then add an entry to
`integrations/apps.json` with its key, label, detection expression and an
optional note. Set `restart` if the app must reopen to show the theme. Add a
sample config to `native/tests/apply_restore.rs` so CI checks apply and restore.

## Tiling desktop (Omarchy keys)
If installed from the optional `vendor/omarchy-wm` dependency, it runs at
sign-in from the Startup folder: GlazeWM (tiles windows, starts the Zebar top
bar) and `~/omarchy/omarchy.ahk` (the dependency's app keys). Windows Snap is off and
the taskbar hides while the script runs.
- `Win+K` all keys. `Win+Space` Flow. `Win+Enter` terminal. `Win+Shift+B` Chrome.
- `Win+1..0` workspaces, `Win+Arrows` focus, `Win+Shift+Arrows` move, `Win+W` close,
  `Win+T` float, `Win+F` fullscreen.
- `Win` or the bar's logo opens Start and shows the Windows taskbar until Start
  closes. Right-click the logo for the `Win+X` menu.
- `Win+Shift+Space` keeps the taskbar shown or hidden. `Win+Esc` power menu.

To turn it off: quit GlazeWM and omarchy.ahk from the tray, delete
`GlazeWM.lnk` and `omarchy.ahk.lnk` from `shell:startup`, and switch Snap
windows back on in Settings > System > Multitasking. To update the optional
dependency, clone or pull it under `vendor/omarchy-wm`, read the diff, run its
`install.ps1 -SkipInstall`, then re-apply a theme with **Tiling WM + bar**
ticked.

## Samarchy hotkey note
`.lnk` hotkeys can't use Win, so the shortcut uses `Ctrl+Alt+O`.
For true `Win+Ctrl+Shift+Space`, use PowerToys Keyboard Manager
to remap it to `Ctrl+Alt+O`.
