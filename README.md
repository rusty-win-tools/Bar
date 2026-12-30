![Rusty Bar](docs/images/banner.svg)

# Rusty Bar

Bar is a second taskbar for Windows 10 and 11. It floats along one display edge, leaving Explorer, the Windows taskbar and the desktop work area alone. It does not need administrator access.

[Download the latest release](https://github.com/rusty-win-tools/Bar/releases/latest). Extract the ZIP for your Windows architecture (x64 or ARM64) and run `Bar.exe`. Look for the strip at the **top center of your primary display** on first launch. Only one copy runs per user.

## Switch windows

| Control | What it does |
| --- | --- |
| App icon | Bring a single window forward, restore it if minimized, or minimize it if already in front. A closed pin launches its app. |
| Number badge | The app has multiple windows. Click the icon to pick a title. Choose a row to switch, or its minimize button to put just that window away. |
| Right-click an app | See its windows and available pin controls. **Open new** or middle-click a pin to request another instance. Some apps reuse a window. |
| Magnifier or `+N` | Find any listed window or closed pin, including those that did not fit. Search by app name or title; multiple words narrow the results. |
| Bar mark or clock | See local time and the current month. Open Home, Downloads, Documents, Desktop or Pictures in Explorer. |
| Gear | Choose the monitor, edge, size, colors and clock format. |
| `×` on the strip | Confirm **Exit Bar**. This does not close any of your apps. The `×` inside a panel only dismisses that panel. |

Hover over a button for its name and action. The long accent line marks the foreground app; a shorter line marks other running apps, a dot means all its windows are minimized, and no line means a closed pin. On very narrow strips some controls move off the strip; open **Settings** to reach all four pages and **Exit Bar**.

**While the panel is focused:** `Ctrl+F` searches Bar’s windows and pins, `Ctrl+P` opens Pins, `Ctrl+K` opens Quick, and `Ctrl+,` opens Settings. In the search field use `↑` / `↓` to select and `Enter` to switch or launch. `Esc` clears a query, then dismisses the panel. These are not global shortcuts.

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

## Scope, privacy and troubleshooting

Bar reads visible, titled top-level window metadata, foreground/minimized state, display geometry and icons locally. It checks for changes about twice a second. Tool windows, most owned popups and DWM-cloaked windows are omitted. Grouping uses the executable path, not a browser profile or Windows AppUserModelID. Protected processes and shared hosts may appear separately; if an icon is inaccessible Bar shows an initial. Some Store apps, elevated windows or other virtual desktops may not be listed or switchable. If Windows blocks activation, use `Alt+Tab` or the native taskbar.

Settings and ordered pin names/paths are plain JSON in `%LOCALAPPDATA%\Bar\settings.json`. Bar also uses a session lock there. Window titles, unpinned app paths, icons and search text stay in memory. There is no telemetry, account, service, global input hook, startup registration or system-settings change. Opening apps or redirected Windows folders is an explicit user action and may use those apps’ or Windows’ own network access.

An amber dot on the gear signals a problem; open a panel for details. Bar will not overwrite unreadable or invalid settings. Exit Bar, repair or rename `settings.json`, then reopen it. Renaming the file also resets placement and pins without deleting the old copy. To uninstall the portable build, exit Bar, remove the extracted files and optionally remove its local data folder.

## Build and check

Use stable Rust with the Windows MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK (including the resource compiler). Install the matching Rust target and MSVC libraries for any cross-build. The UI is the vendored `pulse_ui` using eframe/egui and OpenGL; the `windows` crate binds Win32, DWM, GDI, COM and Shell APIs. No additional runtime service is required.

```powershell
cargo fmt --all --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
.\release.ps1
# Or explicitly target ARM64:
.\release.ps1 -Architecture arm64
```

The release script writes the executable and ZIP under `dist`. Tests cover synthetic window lists, switching decisions, keyboard and drag input, pin persistence, display fallback, DPI-aware edge and overflow layouts, and read-only monitor/system-icon checks. They do not open a native Bar window, launch pinned programs or manipulate desktop windows.
