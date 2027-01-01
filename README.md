# Samarchy

**One theme for your whole Windows desktop.** Pick a theme once, and Samarchy
applies its palette everywhere at the same time: Windows colors and wallpaper,
your terminal, editor, browsers, and the other apps you use every day.

Choose from **134 themes and 226 wallpapers** (up to 4K, in a 105 MB installer), make your own, or import a theme
from GitHub.

![Samarchy picker: theme list, palette preview, and wallpaper](screenshots/picker.png)

**[Download the Windows x64 installer](https://github.com/SameerJain/samarchy/releases/latest/download/Samarchy-Setup.exe)** · [Release notes](https://github.com/SameerJain/samarchy/releases/latest)

Open the installer to launch the picker. No admin rights required. The installer
is unsigned, so Windows may show a SmartScreen warning, and antivirus like Norton
or Windows Defender may block it by mistake. Before you allow it, compare your
download with the `.sha256` file on the release page. Then allow Samarchy in your
antivirus and run the installer again.

## What is Samarchy?

On Linux, [Omarchy](https://omarchy.org) made one-click whole-desktop theming
famous: choose a theme and your shell, terminal, editor, and wallpaper all
match — no manual config editing, no patching system files. Windows has no
equivalent, and a lot of us are on Windows. Samarchy brings that idea here.

It is a small, portable Windows app (one Rust executable, no installer
services, no background patcher) that does three things:

1. **Bundles themes** in Omarchy's folder format — a `colors.toml` palette,
   wallpapers, and optional per-app files — plus Windows-only extras like
   generated folder icons. The 29 themes that track upstream Omarchy sit in
   the **Omarchy** collection; 105 fan-made themes from the community sit in
   **Community**. Each theme folder credits its original author.
2. **Generates the right file for each app** from that one palette: a Windows
   Terminal scheme, a VS Code/Cursor theme, a Starship palette, Discord CSS,
   a Spotify color scheme via Spicetify, browser policies, and so on, for
   about 50 apps in total. Nothing is guessed per app; every output comes
   from the same semantic colors, so the whole desktop actually matches.
3. **Keeps you safe.** Before the first change on a PC, Samarchy saves your
   current settings (`factory/baseline.json` plus a `.bak-samarchy` copy next
   to every file it edits). **Undo last change** reverts the last apply, and
   **Restore originals** puts your pre-Samarchy setup back. Apps that keep
   their settings in memory (Flow Launcher, Obsidian, Discord, Notepad++) are stopped
   before writing and restarted after — never force-written while open.

The goal is boring reliability: preview a theme, click **Apply theme**, and
your desktop changes coherently. If something looks wrong, App status names
the app that failed and what to do about it, and you can report it from there.

## How it works

- **Picker** — search or scroll the themes. Type `light` or `dark` to
  see only those. Preview the wallpaper and how Terminal, VS Code, a browser,
  Discord, Obsidian and Spotify will look before you commit. Star favorites,
  shuffle a random favorite, and let the tray app change to a random theme
  every day at the time you pick.
- **Tray app** — sits in the notification area with quick theme switching,
  **Random theme**, **Start with Windows**, and a **Themes** menu split by
  collection.
- **Apply** — writes only the files for the apps you ticked. Apps that were
  skipped because they aren't installed are listed, not silently ignored.
- **Double-check** — looks again a few seconds, 3 minutes and 15 minutes after
  a change. If an app lost the theme's settings or an open browser kept the
  old color, Samarchy names it and says what to do. **Restart apps** closes
  open browsers and opens them again with their windows and tabs.
- **Update** — checks GitHub releases, verifies the SHA-256 checksum, and
  installs over your current copy while preserving themes you edited.

## Apply a theme

1. Open Samarchy from Start, the tray icon, or press **Ctrl+Alt+O**.
2. Search for a theme and preview its wallpaper and app colors.
3. Select the apps to change and click **Apply theme**. A progress bar shows which app is changing. Check **App status** for failures or restart instructions.

Star themes with **Favorite**. Open **Favorites** to pick a random favorite,
or tick **New random theme every day** and set the time next to it. **History** recalls the last 20 changes.

## Make your own theme

1. Pick a theme to start from and click **Customize**, or open **My themes** and click **New theme**.
2. Change any color, or click another theme in the list and take its main colors, terminal colors or wallpaper. The previews update as you go.
3. Name it and click **Save theme**. It goes in **My themes**, a list of your saves with the newest first, where you can edit, duplicate or delete it.
4. Click **Apply theme** to use it. After editing the theme you are using, apply it again.

Updates leave your themes alone. Deleted ones are moved to the `theme-backups` folder.

## Get and share themes

Click **Get themes** to see what other people shared. **Install** puts a copy in **My themes**.

To share one of yours, pick it in **My themes** and click **Share**. Your browser opens a filled-in form on
GitHub. Nothing is sent until you submit it, and you need a free GitHub account. Your GitHub name is shown with the
theme once it is approved.

Shared themes are only a name, 22 colors and the name of a built-in wallpaper, so there is nothing in them that could
run. See [samarchy-themes](https://github.com/SameerJain/samarchy-themes) for how they are checked.

## Import from GitHub

Open **Get themes**, then **Install from a GitHub link**. Paste a GitHub repository or theme folder URL
and click **Install link**. Find it under **Community**. Use **Manage** to update or remove it.

Samarchy takes only the colors and wallpapers from a link. Any code or extension in it is ignored.

## What gets themed

Windows colors, wallpaper and icons, plus apps such as Windows Terminal, PowerShell,
Command Prompt, Git Bash, Alacritty, Noctty, VS Code,
Cursor, Chrome, Firefox, Obsidian and Spotify. AI coding tools are covered too:
Claude Code, OpenCode, T3 Code, Codex CLI, Gemini CLI, Qwen Code, Crush, Pi,
Hermes Agent and Aider. Some apps need a restart.
Chrome may show “Managed by your organization” while its color policy is active.
An open Chrome can take a few minutes to change color. If it doesn't, close all its windows and open it again.
An app you install later is ticked the next time you open Samarchy.
File Explorer and context menus keep their native styling.

[All supported apps and limitations](docs/reference.md#what-gets-themed) · [Themes, build instructions and CLI](docs/reference.md)

## Update or undo

- Samarchy updates itself while it runs in the tray. It waits until its window is closed, and only tells you about the update on connections with a data limit, because the download is about 90 MB. Turn this off with **Update automatically** in the tray menu or in **Manage**.
- To update right away, click **Update found**. Both ways check the SHA-256 before installing. From 3.0.2 or older, open Samarchy again yourself afterwards. Back up edited themes before upgrading from 2.0.
- **Undo last change** reverts the apps that changed successfully. If it fails, retry before applying another theme.
- **Restore originals** returns to your pre-Samarchy settings. Keep the `factory` folder and `.bak-samarchy` files.

## Report a problem

Open **App status** and click **Report a problem**, or use the tray menu. A form opens on GitHub with your
Samarchy and Windows versions, your theme, the apps that worked or failed and a short log. Your user name,
PC name and folder names are taken out, and nothing is posted until you have read it and submitted it. Samarchy never opens the
form by itself. You need a GitHub account to submit it. The button in App status also copies all the details, so
you can paste them somewhere else.

The log is `%LOCALAPPDATA%\Samarchy\log.txt`. It keeps the last 200 lines and stays on your PC.

### Upgrading from Omarchy Theme System 2.x

Samarchy is the renamed successor of Omarchy Theme System for Windows.
The old in-app updater keeps working (every release also ships the
legacy-named zip it looks for), so **Update** on a 2.x install lands on
Samarchy. Or run `Samarchy-Setup.exe` from the latest release for the full
rename: Setup closes the old app, moves the install folder and your settings
(favorites, history, picker choices) to the new names, and removes the old
Start menu / uninstall entries. If you updated from 2.x to 3.0.0 or 3.0.1 with
**Update** and later updates fail, run Setup once. Backups named `.bak-omarchy` from 2.x are
still honored by Restore. If you set WezTerm up by hand before, change its line
to `config.color_scheme = 'Samarchy'`.

## Credits

Bundled themes come from upstream Omarchy ([omacom/omarchy](https://github.com/omacom/omarchy))
and from the fan-made theme authors listed in `awesome-omarchy`; every theme
folder's `windows.json` credits its source. The optional tiling desktop
(GlazeWM + Zebar bar) comes from [partham20/omarchy-windows](https://github.com/partham20/omarchy-windows).

## Build from source

See [docs/reference.md](docs/reference.md) for build instructions, the
command-line interface, and per-app details.
