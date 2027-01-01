<p align="center"><img src="docs/images/banner.svg" width="100%" alt="Rusty Bar: Pin apps and switch windows on a modern taskbar"></p>
<h1 align="center"><img src="docs/images/icon.svg" width="40" height="40" align="middle" alt=""> Rusty Bar</h1>
<p align="center">
  <a href="https://github.com/rusty-win-tools/Bar/actions/workflows/windows.yml"><img src="https://github.com/rusty-win-tools/Bar/actions/workflows/windows.yml/badge.svg?branch=main" alt="Windows CI and release"></a>
  <a href="https://github.com/rusty-win-tools/Bar/actions/workflows/security.yml"><img src="https://github.com/rusty-win-tools/Bar/actions/workflows/security.yml/badge.svg?branch=main" alt="Repository security"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>
<p align="center"><a href="#windows-downloads">Install</a> &middot; <a href="#switch-windows">Switch windows</a> &middot; <a href="#switch-layouts-with-profiles">Switch layouts with profiles</a> &middot; <a href="#scope-privacy-and-troubleshooting">Privacy</a> &middot; <a href="#build-and-check">Build</a> &middot; <a href="https://github.com/rusty-win-tools/Bar/blob/main/docs/images/icon.ico?raw=true">Windows icon</a></p>

Bar is a second taskbar for Windows 10 and 11. It floats along one display edge, leaving Explorer, the Windows taskbar and the desktop work area alone. It does not need administrator access.

## Windows downloads

Choose the download that matches **Settings > System > About > System type**. No GitHub account is required.

| Your PC | Installer | Portable |
| --- | --- | --- |
| Intel or AMD (x64) | [Install x64](https://github.com/rusty-win-tools/Bar/releases/latest/download/Bar-windows-x64.msi) | [x64 ZIP](https://github.com/rusty-win-tools/Bar/releases/latest/download/Bar-windows-x64.zip) |
| Windows on Arm (ARM64) | [Install ARM64](https://github.com/rusty-win-tools/Bar/releases/latest/download/Bar-windows-arm64.msi) | [ARM64 ZIP](https://github.com/rusty-win-tools/Bar/releases/latest/download/Bar-windows-arm64.zip) |

- **Installer:** Close the app before updating. Run the MSI, then open **Rusty Bar** from Start. It installs for your account only. Uninstall in **Settings > Apps** without removing your data or portable copies.
- **Portable:** Extract the **entire ZIP** into a new folder and run `Bar.exe`. Keep `rusty-bar-engine.exe`, the runtime, resources and subfolders together.

Both formats contain the WinUI 3 app, its local Rust engine, .NET and the Windows App SDK.
`Bar.exe` alone is not a portable copy. To check the download in PowerShell, run
`Get-FileHash .\Bar-windows-x64.msi -Algorithm SHA256`, replacing the filename with your MSI or ZIP.
Compare the hash with the entry in [SHA256SUMS.txt](https://github.com/rusty-win-tools/Bar/releases/latest/download/SHA256SUMS.txt) from the same release.

Look for the strip at the **top center of your primary display** on first launch. Only one copy runs per user.

## Switch windows

| Control | What it does |
| --- | --- |
| App icon | Bring a single window forward, restore it if minimized, or minimize it if already in front. A closed pin launches its app. |
| Number badge | The app has multiple windows. Click the icon to pick a title. Choose a row to switch, or its minimize button to put just that window away. |
| Right-click an app | See its windows and available pin controls. **Open new** or middle-click a pin to request another instance. Some apps reuse a window. |
| Magnifier or `+N` | Find any listed window or closed pin, including those that did not fit. Search by app name or title; multiple words narrow the results. |
| Bar mark or clock | See local time and the current month. Open Home, Downloads, Documents, Desktop or Pictures in Explorer. |
| Gear | Choose the monitor, edge, size, colors and clock format. **Right-click** to switch profiles. |
| `×` on the strip | Confirm **Exit Bar**. This does not close any of your apps. The `×` inside a panel only dismisses that panel. |

Hover over a button for its name and action. The long accent line marks the foreground app; a shorter line marks other running apps, a dot means all its windows are minimized, and no line means a closed pin. On very narrow strips some controls move off the strip; open **Settings** to reach all five pages and **Exit Bar**.

**While the panel is focused:** `Ctrl+F` searches Bar’s windows and pins, `Ctrl+P` opens Pins, `Ctrl+K` opens Quick, `Ctrl+L` opens Profiles, and `Ctrl+,` opens Settings. In the search field use `↑` / `↓` to select and `Enter` to switch or launch. `Esc` clears a query, then dismisses the panel. These are not global shortcuts.

## Pin apps

1. Right-click a running app and choose **Pin app**, use **Pins → Choose app…**, or drop one `.exe` or `.lnk` onto Bar.
2. Check the **exact executable** in the preview. Edit the button name if you like. Choose **Pin app** only for a target you trust. Dropping a file never launches it.
3. Drag one pin onto another to reorder. The arrows in **Pins** also work for off-strip pins. Unpinning removes only Bar’s shortcut. Click a row in Pins to launch the app.

Bar accepts up to 128 distinct local desktop executables. A `.lnk` must identify a local executable directly, without arguments. Bar imports the target path once, not the link’s command, working directory or other launch options. Editing the link later does not change the pin. Scripts, documents, URLs, shell namespaces, network drives and packaged-app aliases are not supported. If a shortcut is rejected, choose the `.exe` itself. If an app moves, unpin it and pick the new location. Bar rechecks the target at launch; Windows policies and app-specific elevation prompts still apply.

## Placement and appearance

- Follow the primary monitor or select a display. If it disconnects, Bar uses the primary until the saved Windows display identifier returns. Windows may renumber displays after docking or changing hardware.
- Choose any edge and a 40, 48 or 58 logical-pixel thickness. The strip centers itself, grows with the app list and scales with the monitor. Stretch it to fill the edge or add window titles on horizontal bars. Light/dark themes, six accents, a 12/24-hour clock and horizontal seconds are available.
- By default Bar shows windows from all displays. **Only windows on this display** filters running windows, not pins. An app open only elsewhere can therefore appear as a closed pin.
- Bar uses the existing work area, **not** a reserved band. It can overlap maximized windows. Enable **Retract** to leave a thin rail after one second away; hover over it to reveal the controls.
- Bar lowers itself behind a foreground full-screen window covering its display, then returns automatically. This is based on window geometry and may briefly lag or misclassify custom frames, overlays and some games.

## Switch layouts with profiles

Right-click the gear or open **Profiles** (`Ctrl+L` in the panel). Each profile remembers the display, edge, size, window filter, stretch, retraction, titles, theme, accent and clock options. **Pins and their order are always shared.** A disconnected display falls back to the primary without changing the saved choice.

1. **Save current…** (`Ctrl+S` in the list) starts with your live bar. Name it **Desk**, for example, and choose **Save & apply**. Up to 16 profiles can have distinct names of up to 40 characters.
2. Choose **Save current…** again, name the copy **Presentation** and customize it in the preview. Uncheck **Use on Bar after saving** to save without switching. Use `Ctrl+S` to save in the editor or `Esc` to cancel.
3. Click a preview or use `↑` / `↓` and `Enter` to switch. The strip changes immediately and remembers the selection after restart. If no profile holds your current layout, Bar asks before replacing it.
4. **Settings** changes the live bar, not the saved profile. **Modified** marks a difference. In Profiles, choose **Update…** to review and save those changes to the active profile, or **Save current…** for a new copy.
5. Choose **Edit** beside any profile to rename or customize it. **Remove…** asks for confirmation and deletes only that profile; even removing the active one leaves the live bar alone.

## Scope, privacy and troubleshooting

Bar reads visible, titled top-level window metadata, foreground/minimized state, display geometry and icons locally. It checks for changes about twice a second. Tool windows, most owned popups and DWM-cloaked windows are omitted. Grouping uses the executable path, not a browser profile or Windows AppUserModelID. Protected processes and shared hosts may appear separately; if an icon is inaccessible Bar shows an initial. Some Store apps, elevated windows or other virtual desktops may not be listed or switchable. If Windows blocks activation, use `Alt+Tab` or the native taskbar.

Settings, profiles and ordered pin names/paths are plain JSON in `%LOCALAPPDATA%\Rusty\Bar.WinUI\settings.json`. Existing settings and pins work without creating a profile. Bar also uses a session lock there. Window titles, unpinned app paths, icons and search text stay in memory. There is no telemetry, account, service, global input hook, startup registration or system-settings change. Opening apps or redirected Windows folders is an explicit user action and may use those apps’ or Windows’ own network access.

An amber dot on the gear signals a problem; open a panel for details. Bar will not overwrite unreadable or invalid settings. Exit Bar, repair or rename `settings.json`, then reopen it. Renaming the file also resets placement, profiles and pins without deleting the old copy. To uninstall the portable build, exit Bar, remove the extracted files and optionally remove its local data folder.

## App updates

**App updates > Check for updates** compares this copy with the latest stable release on GitHub.
Turn on **Check automatically** for daily checks while the app is open and an in-app notice for each new version.
Checks are optional and off by default. They request only this app's public release address, never upload
your files or install anything. Check preferences and results are saved locally.

## WinUI 3 and local builds

The Windows downloads use WinUI 3 and a local Rust engine. Settings and
Worksets live in `%LOCALAPPDATA%\Rusty\Bar.WinUI`, separate from the classic app.

For a framework-dependent build, use the .NET 10 SDK, Windows App Runtime 2, stable Rust
for MSVC, Visual C++ tools and the Windows SDK:

```powershell
dotnet build .\winui\RustyBar.csproj -c Release -r win-x64 -p:Platform=x64
cargo test --locked --release --manifest-path .\winui\engine\Cargo.toml
```

Open `Bar.exe` in the build output. Keep `rusty-bar-engine.exe` and
the other output files beside it. Press **Ctrl+Alt+J** for Worksets and help.

For a self-contained build, run `.\release.ps1` from the repository root.
It checks the Rust engine, publishes the WinUI project and verifies the ZIP
under `dist`. The root Cargo project also contains the classic interface.
GitHub Actions builds x64 and ARM64, checks the installers against the ZIPs,
and publishes both formats and checksums only for the PR merge at the tip of `main`.

## Build and check

Use stable Rust with the Windows MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK (including the resource compiler). Install the matching Rust target and MSVC libraries for any cross-build. The classic UI is the vendored `pulse_ui` using eframe/egui and OpenGL; the `windows` crate binds Win32, DWM, GDI, COM and Shell APIs. No additional runtime service is required.

```powershell
cargo fmt --all --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
.\release.ps1
# Or explicitly target ARM64:
.\release.ps1 -Architecture arm64
```

The release script writes the self-contained WinUI ZIP under `dist`. Tests cover synthetic window lists, switching decisions, keyboard and drag input, profile switching, legacy settings and pin persistence, display fallback, DPI-aware edge and overflow layouts, and read-only monitor/system-icon checks. They do not open a native Bar window, launch pinned programs or manipulate desktop windows.

### Build the Windows installer

From the repository root in PowerShell 7.3 or later, with the .NET 10 SDK:

```powershell
.\release.ps1 -Architecture x64
.\installer\build.ps1 -Architecture x64
```

Use `arm64` in both commands for Windows on Arm. The installer script restores WiX 5.0.2
in a temporary folder and checks every installed file against the ZIP before writing
the MSI to `dist`.
