# Changelog

## 3.2.1

- **Updates are tested before they are published.** The newest release, 3.0.3 and 2.1.4 each have to update to the new version first. Then the new version has to update itself, with the **Update** button and automatically. A damaged download has to be refused.
- **Restart apps** was tested on Chrome: both open tabs came back. Every new version is checked for this now.
- Samarchy keeps only the version you had before, in case you need to go back. Older copies stayed in its folder, about 15 to 20 MB each.
- **Security:** nobody can change the files of a release after it is published, starting with this one. The part of the build that runs other people's code can no longer publish anything.

## 3.2.0

- **Samarchy double-checks every theme change.** It looks again after a few seconds, 3 minutes and 15 minutes. If an app lost the theme's settings, or an open browser still shows the old color, it tells you which one and what to do.
- **Restart apps** is new. When an open browser only shows the theme after a restart, one click closes it and opens it again with your windows and tabs. It works for Chrome, Chromium, Brave, Zen, Firefox, LibreWolf, Waterfox and Floorp. It never force-closes anything, and it asks first, because private windows don't come back. Zen is the one it was tried on, so please report any other that doesn't come back.
- **Report a problem** is new, in **App status** and the tray menu. It opens a form on GitHub that already has your theme, the apps that failed and a short log. Your user name, PC name and folder names are taken out, and nothing is posted until you submit it.
- Chrome no longer lists an unknown policy from Samarchy in `chrome://policy`.
- **Security:** themes installed from a GitHub link with 1.x or 2.0 now only bring colors and wallpapers, like newer ones. Before, one could still run its own Neovim code or pick a VS Code extension. Pictures that are far too large are refused, and a fake Windows file next to Setup is much less likely to be loaded.

## 3.1.4

- **The whole Windows Terminal window follows the theme**, tab bar included, for PowerShell 7 and every other profile.
- Ubuntu's window no longer stays purple. Other profiles that get their colors from the app that added them are fixed too.
- If you have both Windows Terminal and Windows Terminal Preview, both are themed. Before, only one was.

## 3.1.3

- Alacritty is themed even if you never made a settings file for it. Before, it was skipped but still listed as done.

## 3.1.2

- **Every terminal follows the theme.** In Windows Terminal, profiles with their own colors, such as Windows PowerShell and Ubuntu, kept them before. Classic PowerShell windows did too. **Restore originals** brings those colors back.
- Noctty is supported.
- Apps you install after choosing your apps are ticked the next time you open Samarchy. Before, they stayed off without saying so.

## 3.1.1

- **Almost half the download.** The installer is about 105 MB, down from 196 MB, and updates are about 90 MB. The bundled wallpapers are now WebP and sized for a 4K screen. Every theme and wallpaper is still included, and the ones you picked stay picked.
- The app itself is smaller too.

## 3.1.0

- **Get themes** shows themes other people shared. Install one and it goes in **My themes**, where you can edit it like your own.
- **Share** your own themes. It opens a filled-in form on GitHub, and nothing is sent until you submit it. Each theme is checked and then approved by hand before it shows up.
- Shared themes hold only a name, 22 colors and the name of a built-in wallpaper. They can't hold files, scripts or links, and Samarchy checks each one again before showing it.
- Installing a theme from a GitHub link moved from **Install theme** to the bottom of **Get themes**. Only its colors and wallpapers are used now. Before, it could also run code in Neovim and install VS Code extensions. This covers themes you already installed too.
- More themes use the real theme made for your editor, matched by name. In VS Code that adds Dracula, One Dark Pro, Solarized, Ayu, Aura, SynthWave '84, Forest Night, Flexoki's own theme and more. LazyVim gets the matching plugin for 15 more themes, and Nord now uses a real Nord plugin.
- Void, Purplewave, Temerald and Aetheria used VS Code themes that looked nothing like them. They use their own colors now.
- Zed uses its own version of a theme when it has one, such as Ayu, Gruvbox, Nord or Tokyo Night.
- Samarchy's own VS Code themes now color the terminal, side bar, menus, tabs and Git changes, and more kinds of code.
- If an editor can't install a theme's extension, it gets Samarchy's version of the same colors. Before, it showed an error.
- Ristretto works in LazyVim again. The plugin it used was removed from GitHub.

## 3.0.9

- **My themes works like save files.** Each theme you make has a card with its wallpaper, colors, the theme it came from and when you last changed it, newest first. **New theme** starts a copy of any theme, ready to edit.
- **The window works at any size** down to 500 by 400, so it fits in a tile, half a screen or a small laptop. Buttons no longer cover each other, nothing is cut off at the bottom, and previews no longer leave big gaps in tall or wide windows.
- The list opens with your current theme in view.

## 3.0.8

- **Make your own themes.** Click **Customize** on any theme, change its colors, or take colors and wallpapers from other themes. Your themes are kept in a new **My themes** list, where you can edit, duplicate or delete them.
- Eight more AI coding tools follow the theme: T3 Code, Codex CLI, Gemini CLI, Qwen Code, Crush, Pi, Hermes Agent and Aider. OpenCode and Claude Code already did.
- The new tools were checked with their own command lines and theme loaders. T3 Code's window and Codex's colors have not been seen on screen yet, so please report anything that looks wrong.
- **Samarchy updates itself.** While it runs in the tray it installs new versions once its window is closed, then says so. Turn it off with **Update automatically** in the tray menu or in **Manage**. On connections with a data limit it only tells you.
- A **GitHub** button opens the project page, for help, source code and reporting problems.
- **Samarchy opens faster.** Themes load while the window starts, and only the graphics system it needs is started. The first open after an install or restart no longer waits for the Start menu entry.
- **Wallpaper previews show up right away** once you have looked at a theme before. Clicking a theme no longer waits before loading its picture.

## 3.0.7

Almost every app Samarchy themes was opened on a clean PC, changed from dark to light, closed, reopened and restored. JetBrains, Spotify, Windsurf and Cursor could not be checked this way. This is what the rest showed:

- **Folder icons** change on Windows 11 again. They now apply to everyone on the PC, so Windows asks for admin once.
- **Neovim** loads the theme by itself. You no longer need to add `:colorscheme samarchy`.
- **OpenCode** 1 and 2 both follow the theme.
- **Flow Launcher** gets the theme's real colors in place of its closest built-in theme.
- **PowerToys** and **Edge** follow Windows light and dark. Edge ignores browser color settings, so Samarchy no longer adds one.
- **Discord** text, menus and text boxes are readable on light themes when Discord itself is set to dark.
- **Firefox, LibreWolf, Waterfox, Floorp, Zen and Thunderbird** keep the theme when they were open while you applied it.
- **Notepad++** closes and reopens by itself, so the theme sticks.
- **Alacritty** no longer warns about an old setting name.
- **btop** installed with winget gets the theme. It was going to a folder btop never reads.
- **Sublime Text** and **Zed** go back to their own colors after Restore when they had no settings file before.
- Code comments are dimmer than the rest of the text in every theme.

Installing on a new PC:

- Setup and **Update** wait up to 10 seconds for a file that antivirus is still checking. They used to give up at once with "Update rolled back".
- If a file stays blocked, the message says to allow Samarchy in your antivirus.
- The window fits above the taskbar on small screens, where it used to cover **Apply theme**.
- A crash is saved in `%LOCALAPPDATA%\Samarchy\error.log`.
- Windows and antivirus now show the app's name and where it comes from.

## 3.0.6

- Samarchy looks for an update as soon as it opens. When there is one, the button turns blue and says **Update found**.
- Updating shows what it is doing, with a progress bar and percentage. Installing is faster because new themes are no longer checked twice.
- If an older Samarchy is still running in the tray after an update, opening the app replaces it. You no longer have to exit it yourself.
- The built-in collection is now called **Omarchy** in the picker and the tray menu.

## 3.0.5

- Ten more apps: Notepad++, Sublime Text, Zed, OBS Studio, VSCodium, VS Code Insiders, Windsurf, LibreWolf, Waterfox and Floorp. They were tested with sample settings, not yet with the apps installed, so please report anything that looks wrong.
- 46 more community themes, for 134 in total.
- The picker now previews a browser, Discord, Obsidian and Spotify as well as Terminal and VS Code. Choose one from the list above the preview.
- Choose what time the daily random theme changes, next to **New random theme every day** in the picker. It stays at midnight until you change it. If your PC is off at that time, the theme changes the next time you sign in.
- The loading card now appears as soon as you open Samarchy, and stays until the picker is ready.
- Type `light` or `dark` in the search box to see only light or dark themes.
- **Install theme** now reads the new Omarchy 4 palettes correctly. Before, they lost some colors, and light themes were treated as dark.
- Last Horizon and Solitude use their own VS Code and btop themes. Catppuccin works with current versions of its Neovim plugin.

## 3.0.4

- A small loading card now appears while Samarchy opens, and the picker opens in the middle of your main screen.
- Applying, restoring or undoing a theme shows a progress bar with the current app. Themes picked from the tray menu show the loading card. Scheduled random themes still use a notification.

## 3.0.3

- **Update** now restarts Samarchy for you. When you update from 3.0.2 or older, exit the tray app and reopen Samarchy one last time.

## 3.0.2

- Changing themes no longer opens Rainmeter, reloads your other skins or brings back a clock you closed. It only recolors the Samarchy skin if Rainmeter is already running.
- Restore now takes the Samarchy clock off the desktop while Rainmeter is running.
- Upgrading from 2.x with the Update button no longer leaves you stuck on that version. If you did this with 3.0.0 or 3.0.1, run `Samarchy-Setup.exe` once.
- **Start with Windows** keeps working after an upgrade from 2.x.

## 3.0.1

- Security review fixes: update downloads now refuse HTTP redirects (HTTPS only, pinned checksum unchanged), and theme-install URLs explicitly reject dot segments.
- Download analytics moved to a private repository; counts are no longer published here.

## 3.0.0

Samarchy is the new name. Omarchy Theme System for Windows is now **Samarchy** — same app, same themes, new name everywhere: picker, tray, installer (`Samarchy-Setup.exe`), install folder, and generated theme names (Terminal schemes, editor palettes, Discord/Spotify themes).

**Upgrading from 2.x:** the in-app Update button still works — every release ships a legacy-named zip for the old updater. Or download `Samarchy-Setup.exe` and run it for the full rename: Setup closes the old app, moves your install and settings to the new names, and cleans up the old Start menu and uninstall entries. `.bak-omarchy` backups from 2.x still restore. If you hand-edited configs, change WezTerm to `config.color_scheme = 'Samarchy'`, Neovim to `:colorscheme samarchy`, and Alacritty to import `samarchy.toml`.

- Theme collections are renamed: **Samarchy** (29 upstream Omarchy themes) and **Community** (59 fan-made themes, plus anything you install by URL).
- Generated files renamed throughout: `Samarchy Nord` Terminal schemes, `samarchy-<theme>` Obsidian/OpenCode/lazygit themes, `Samarchy.icls`, the Samarchy Rainmeter skin and Spicetify theme, and `.bak-samarchy` backups. Restore still recognizes and removes the old `Omarchy` names.

## 2.1.4

- Paste a GitHub link as soon as you open **Install theme**. The Install button stays disabled until you enter a link.
- Run Setup again to replace a missing app executable while keeping the previous backup and edited themes.

## 2.1.3

Download `OmarchyThemeSystem-Setup.exe` and open it. Nothing to extract. The zip is still here for the Update button.

- New one-click installer. Over an existing install it updates the app and keeps themes you edited.
- The app no longer needs the Visual C++ runtime, so it opens on a clean Windows install.
- PowerShell 5.1 is skipped while Windows blocks its scripts. Before, each new window could show an error.
- WebP wallpapers work on Windows 10.
- The top left of the picker shows only the version number.
- Rainmeter and the Pictures list work when those folders were moved, for example by OneDrive.

## 2.1.2

Updating from 2.1.0 on a slow connection? Download this release by hand. The 2.1.0 updater gives up after four minutes.

- **Health** is now **App status**. It groups apps by failed, working, not themed yet and not installed, and explains each group.
- The picker window and taskbar button use the Omarchy icon.
- The picker stays readable when you apply a light theme.

## 2.1.1

Updating from 2.1.0 on a slow connection? Download this release by hand. The 2.1.0 updater gives up after four minutes.

- Updates and theme downloads keep going on slow connections. They stop only when the transfer stalls for a minute.
- After a theme change, the picker names the apps that failed and the apps you need to reopen.
- `--update` installs the latest release from the command line.
- The test and packaging scripts are gone. Rust tests now cover apply, undo and restore, including the Windows colors, icons, console, Office and browser policy settings that earlier tests skipped.
- The `Launch-Picker` scripts are gone. Run `dist\OmarchyThemeSystem.exe`.
- The unfinished MSIX packaging script is gone, because an installer needs a paid signing certificate.

## 2.1.0

Back up edited bundled themes before updating from 2.0. The older updater can overwrite them.

- Star themes, randomize favorites, revisit recent choices and undo the last change per app.
- See detection, errors and restart notes in Health. Restore now lists the affected apps before changing settings.
- Preview Terminal and VS Code colors, see the desktop crop and remember wallpapers per theme. Windows defaults to Fill. The picker uses Arial.
- Switch tabs without applying a hidden selection. Paste GitHub links without the popup closing. Install from branches and folders, read named or Alacritty colors and manage downloaded themes.
- Updates initiated by 2.1 preserve edited themes and roll back failed file replacements.

## 2.0.1

- The picker has Omarchy and Non-Omarchy tabs above the theme list. Search still covers both.

## 2.0.0

- The picker, tray, theme engine, updater and app integrations now run in one Rust executable. Keep the themes, templates and icons beside the dist folder.
- Search both collections, preview a wallpaper, choose apps and apply. The daily checkbox stays above the list as you scroll.
- Existing picker choices, daily settings, local backups and desktop restore data carry over. A missing app selection stops a change. Open the picker and save a selection first.
- If one app fails during a theme change, the rest still finish, and Details names the one that failed.
- The old PowerShell and C# app code is gone. The 1.3.2 release is still there if you need to go back.

## 1.3.2

- The picker has a **New random theme every day** checkbox. It is the same setting as **Change theme daily** in the tray menu, and turning it on also turns on Start with Windows so the tray app can do the switch.

## 1.3.1

- qBittorrent is themed: a folder UI theme (`%APPDATA%\qBittorrent\omarchy-theme`, palette plus torrent-state and log colors) is rewritten on each apply and selected in `qBittorrent.ini` while qBittorrent is closed. Restore puts the original ini back.
- The desktop test now checks all ten Zebar bar colors and both GlazeWM border colors for every one of the 88 themes, not just background and accent.

## 1.3.0

- Non-Omarchy section: 59 fan-made themes vendored into their own picker strip and tray submenu (headed "Non-Omarchy"), next to the 29 Omarchy themes. Dracula, Ayu Dark/Light/Mirage, Solarized + Solarized Light, Synthwave '84, One Dark Pro, Cobalt2 and dozens more from awesome-omarchy; palettes converted to canonical form where repos used named keys or alacritty.toml, one 2560px wallpaper and generated folder/recycle icons each. Themes installed by URL are stamped into this section too (`windows.json` `section`), and the tray menu is split Omarchy / Non-Omarchy.
- Fixed: the theme installer downloads with curl.exe when available (PowerShell 5.1's Invoke-WebRequest intermittently EOFs on GitHub zip downloads) and strips a trailing `.theme` from repo names (omarchy-agentuity.theme -> agentuity).

## 1.2.0

- Wider safety net in tests: the sandboxed apply/restore suite now covers 16 apps (added Thunderbird, PowerToys, Starship, JetBrains), and registry-writing plus process-spawning integrations (Windows, Console, icons, Office, Flow, Rainmeter, Spotify, tiling WM) no-op in the sandbox instead of touching your real registry or apps. Applying with `-RestartApps` is also a no-op in tests now.
- Restore puts back every captured value: the first-apply baseline now records the full `DWM` and `Personalize` value sets (including `EnableTransparency` and other keys we never write), and restore replays them instead of assuming defaults.
- Cursor extensions now install even for themes that only exist on the VS Code marketplace (e.g. dotrb, flexoki-dark, void): when `cursor --install-extension` reports them "not found" on Open VSX, the installed VS Code copy is reused since the engines match.
- Neovim on a plain vanilla config (no LazyVim `lua\plugins`) now gets a generated `colors\omarchy.vim` colorscheme from the palette — set `:colorscheme omarchy` once.
- Multi-monitor wallpapers: when a theme has several backgrounds, they're spread one per display (still fit, never zoomed); single-monitor and explicit `-Wallpaper` keep the old behavior.
- Tray app checks GitHub on launch and shows a balloon tip when a newer release is available.
- Releases now carry a GitHub provenance attestation alongside the SHA-256 checksum, and `scripts\Build-Msix.ps1` packages an MSIX (signing needs a code-signing certificate, tracked in #8).
- Fixed: sandbox restore no longer errors on JetBrains, PowerToys, or Starship, and the baseline now records each JetBrains IDE's own scheme.

## 1.1.0

- Wallpapers are no longer zoomed: the desktop is set to Fit (`WallpaperStyle 6`), so the whole image shows instead of being cropped to fill the screen.
- Faster picker startup: the window opens instantly with all 29 themes listed; wallpaper previews decode a few at a time after it is up instead of blocking the first frame.
- Change theme daily: the tray app can switch to a new random theme each calendar day (starts with Windows, rolls over at midnight, records the last date in `app.json`).
- Pre-install all themes: one switch stages everything for all 29 themes without changing your current look — VS Code/Cursor extensions, OpenCode custom themes, Obsidian snippets per vault, btop themes, and every Windows Terminal scheme.
- OpenCode now uses a generated custom theme per palette (`~/.config/opencode/themes/omarchy-<theme>.json`) instead of the closest built-in.
- New Claude Code integration (custom theme in `~/.claude/themes`, hot-reloads in running sessions) and Windows Terminal support for Store, Preview and unpackaged settings paths.
- Discord CSS now covers highlight matching: message highlight, mention, keyword highlight, hover/active, interactive selection and `::selection`, all tinted from the accent.
- Browsers (Chrome/Chromium/Edge/Brave) and Zen/Firefox/Thunderbird skip registry and file writes when nothing changed, so re-applying the same theme is near-instant.
- Added 4 community Omarchy themes (bluedotrb, dotrb, flexoki-dark, void) with generated icons; 29 themes and 121 highest-resolution wallpapers total.
- Picker WPF smoke test in CI (`tests/Test-PickerSmoke.ps1`); sandboxed apply/restore never closes your apps.

## 1.0.0

- Faster applies: the wallpaper/accent helper is compiled once and cached instead of on every apply, Spicetify and the icon cache refresh run without holding up the rest, fixed sleeps became waits that end as soon as the app exits, and the most visible apps (Windows, Terminal, editors, browsers, Discord) go first while restart-heavy ones go last.
- Update keeps the picker open and says what happened: "You're on the latest version", "Updated to X" (then reopens), or a plain reason it couldn't (offline, your own edits in the folder, a release still building).
- Tray app: `OmarchyThemeSystem.exe` sits in the notification area with Open picker, Random theme, a Themes menu, Start with Windows and Random theme at startup. It adds a Start menu entry and an Apps & features entry (Uninstall removes what it added).
- Picker: progress bar and live status for each app while a theme applies, a Random button, one window at a time (a second launch brings it forward), and the whole window repaints to the selected theme with readable text on light and dark themes (selection is an accent outline instead of Windows' blue highlight).
- Fixed one checkbox for all apps and garbled names under Windows PowerShell 5.1.
- Wallpapers match upstream Omarchy for every theme: added Anduril Bluechip, Jade Horse, Last Horizon, Lupine, Osaka Jade, Solitude and Starship, plus new Tokyo Night and Ethereal stills; kept our higher-resolution copies where upstream downscaled to 6144px.
- Discord: one `omarchy.css` theme that Vencord/BetterDiscord reload live; the first apply restarts Discord once to switch it on (it used to be skipped while Discord sat in the tray).
- Chrome, Chromium, Edge and Brave recolor open windows at once (upstream's `BrowserColorScheme` + `--refresh-platform-policy`); admin is asked only the first time.
- Added Chromium.
- VS Code/Cursor applies no longer start the editor CLI when the theme extension is already installed.
- The apply/restore test runs each apply with a 3 minute limit and never installs extensions, prompts for admin, or closes your apps.
- Added a self-contained Windows release package with SHA-256 checksum output.
- Added release-based updates for ZIP installations without a Git checkout.
- Added theme package validation to CI.
- Added random theme selection and startup randomization.
- Improved Vencord/Discord current-variable support and Chrome/Edge restart handling.
