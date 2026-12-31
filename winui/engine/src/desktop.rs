use crate::{
    model::{Edge, Intent, Settings, Window, WindowId, check_path},
    strip::Metrics,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::HashMap,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT},
        Graphics::{Dwm::*, Gdi::*},
        Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, GetBinaryTypeW, GetDriveTypeW},
        System::{
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
            WindowsProgramming::*,
        },
        UI::{HiDpi::*, Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*},
    },
    core::{BOOL, HSTRING, PWSTR},
};

pub fn local_file(path: &Path, kind: &str) -> Result<()> {
    check_path(path, kind)?;
    let text = path.to_str().context("Unsupported path")?;
    ensure!(
        matches!(
            unsafe { GetDriveTypeW(&HSTRING::from(&text[..3])) },
            DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK
        ),
        "Choose an application on a local drive."
    );
    for part in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let meta = fs::symlink_metadata(part)
            .context("Cannot access this application. Check its location.")?;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
            "Choose the executable itself, not a link or redirected folder."
        );
    }
    let canonical = fs::canonicalize(path)?;
    let actual = canonical.to_string_lossy();
    ensure!(
        actual
            .strip_prefix(r"\\?\")
            .unwrap_or(&actual)
            .eq_ignore_ascii_case(text),
        "This path has been redirected. Choose the application again."
    );
    ensure!(path.is_file(), "Choose a regular file.");
    Ok(())
}

pub fn local_app(path: &Path) -> Result<()> {
    local_file(path, "exe")?;
    ensure!(
        (1..=2 * 1024 * 1024 * 1024).contains(&path.metadata()?.len()),
        "Choose an application up to 2 GB."
    );
    let mut kind = 0;
    unsafe { GetBinaryTypeW(&HSTRING::from(path), &mut kind) }
        .context("Choose a Windows application.")?;
    ensure!(
        matches!(kind, SCS_32BIT_BINARY | SCS_64BIT_BINARY),
        "Not a desktop application."
    );
    Ok(())
}

pub(crate) fn wide(data: &[u16]) -> String {
    String::from_utf16_lossy(&data[..data.iter().position(|&c| c == 0).unwrap_or(data.len())])
}

#[derive(Serialize, Default)]
pub struct Display {
    pub id: String,
    pub name: String,
    pub primary: bool,
    #[serde(skip)]
    pub work: RECT,
    pub bounds: [i32; 4],
    pub dpi: u32,
}

#[derive(Serialize)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub vertical: bool,
    pub thickness: i32,
}

impl Display {
    pub fn select<'a>(displays: &'a [Display], settings: &Settings) -> Option<&'a Display> {
        displays
            .iter()
            .find(|d| Some(&d.id) == settings.display.as_ref())
            .or_else(|| displays.iter().find(|d| d.primary))
            .or_else(|| displays.first())
    }

    pub fn placement(&self, settings: &Settings, count: usize, rail: bool) -> Placement {
        let area = self.work;
        let scale = self.dpi as f32 / 96.;
        let px = |value: f32| (value * scale).round() as i32;
        let shortest = (area.bottom - area.top).min(area.right - area.left).max(1);
        let pad = px(if settings.retract { 2. } else { 6. }).min(shortest / 4);
        let vertical = settings.edge.vertical();
        let max = if vertical {
            area.bottom - area.top
        } else {
            area.right - area.left
        } - 2 * pad;
        let thickness = settings.size.points();
        let desired = (Metrics::new(settings).desired(count) * scale).ceil() as i32;
        let length = if settings.stretch {
            max
        } else {
            desired.min(max)
        }
        .max(1);
        let cross = px(if rail { 7. } else { thickness })
            .min(shortest - 2 * pad)
            .max(1);
        let (width, height) = if vertical {
            (cross, length)
        } else {
            (length, cross)
        };
        let x = match settings.edge {
            Edge::Left => area.left + pad,
            Edge::Right => area.right - pad - width,
            _ => area.left + (area.right - area.left - width) / 2,
        };
        let y = match settings.edge {
            Edge::Top => area.top + pad,
            Edge::Bottom => area.bottom - pad - height,
            _ => area.top + (area.bottom - area.top - height) / 2,
        };
        Placement {
            x,
            y,
            width,
            height,
            vertical,
            thickness: thickness as i32,
        }
    }

    fn covers(&self, [l, t, r, b]: [i32; 4]) -> bool {
        let [left, top, right, bottom] = self.bounds;
        l <= left + 1 && t <= top + 1 && r >= right - 1 && b >= bottom - 1
    }

    pub fn fullscreen(&self, host: u32) -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_invalid()
                || hwnd == GetShellWindow()
                || hwnd == GetDesktopWindow()
                || pid(hwnd) == host
                || !IsWindowVisible(hwnd).as_bool()
                || IsIconic(hwnd).as_bool()
                || cloaked(hwnd)
                || (IsZoomed(hwnd).as_bool()
                    && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0)
            {
                return false;
            }
            let mut class = [0; 128];
            GetClassNameW(hwnd, &mut class);
            if matches!(
                wide(&class).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }
            let mut origin = POINT::default();
            let mut bounds = RECT::default();
            GetClientRect(hwnd, &mut bounds).is_ok()
                && ClientToScreen(hwnd, &mut origin).as_bool()
                && self.covers([
                    origin.x,
                    origin.y,
                    origin.x + bounds.right,
                    origin.y + bounds.bottom,
                ])
        }
    }
}

pub fn displays() -> Result<Vec<Display>> {
    unsafe extern "system" fn visit(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) }.as_bool() {
            let mut dpi = 96;
            let mut y = 96;
            let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y) };
            let id = wide(&info.szDevice);
            let area = info.monitorInfo.rcMonitor;
            let primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
            let mut name = id.replace(r"\\.\DISPLAY", "Display ");
            if primary {
                name.push_str(" · Primary");
            }
            unsafe { &mut *(data.0 as *mut Vec<Display>) }.push(Display {
                id,
                name,
                primary,
                bounds: [area.left, area.top, area.right, area.bottom],
                dpi: dpi.max(96),
                work: info.monitorInfo.rcWork,
            });
        }
        BOOL(1)
    }
    let mut list: Vec<Display> = vec![];
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        ensure!(
            EnumDisplayMonitors(None, None, Some(visit), LPARAM(&raw mut list as isize)).as_bool()
                && !list.is_empty(),
            "No usable display found."
        );
    }
    list.sort_by_key(|d| (!d.primary, d.work.left, d.work.top));
    Ok(list)
}

pub(crate) fn pid(hwnd: HWND) -> u32 {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut id)) };
    id
}

fn cloaked(hwnd: HWND) -> bool {
    let mut flags = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut flags).cast(), 4);
    }
    flags != 0
}

fn executable(id: u32) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let mut buffer = [0u16; 4096];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(process);
        ok.ok()
            .map(|_| PathBuf::from(String::from_utf16_lossy(&buffer[..size as usize])))
    }
}

fn window_title(hwnd: HWND) -> String {
    let mut text = [0; 1024];
    unsafe { GetWindowTextW(hwnd, &mut text) };
    wide(&text).trim().replace(['\r', '\n', '\t'], " ")
}

pub fn windows(host: u32) -> Result<Vec<Window>> {
    struct Scan {
        host: u32,
        foreground: HWND,
        paths: HashMap<u32, Option<PathBuf>>,
        windows: Vec<Window>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, param: LPARAM) -> BOOL {
        let scan = unsafe { &mut *(param.0 as *mut Scan) };
        let id = pid(hwnd);
        unsafe {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if id == 0
                || id == scan.host
                || id == std::process::id()
                || hwnd == GetShellWindow()
                || !IsWindowVisible(hwnd).as_bool()
                || cloaked(hwnd)
                || GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CHILD.0 != 0
                || ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0
                || (ex & WS_EX_APPWINDOW.0 == 0 && GetWindow(hwnd, GW_OWNER).is_ok())
            {
                return BOOL(1);
            }
            let mut class = [0; 128];
            GetClassNameW(hwnd, &mut class);
            if matches!(
                wide(&class).as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "MultitaskingViewFrame"
                    | "TaskListThumbnailWnd"
                    | "XamlExplorerHostIslandWindow"
            ) {
                return BOOL(1);
            }
            let title = window_title(hwnd);
            if title.is_empty() {
                return BOOL(1);
            }
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let _ = GetMonitorInfoW(
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                &mut info.monitorInfo,
            );
            scan.windows.push(Window {
                id: WindowId {
                    hwnd: hwnd.0 as isize,
                    pid: id,
                },
                title,
                path: scan
                    .paths
                    .entry(id)
                    .or_insert_with(|| executable(id))
                    .clone(),
                display: wide(&info.szDevice),
                minimized: IsIconic(hwnd).as_bool(),
                active: scan.foreground == hwnd,
            });
        }
        BOOL(1)
    }
    let mut scan = Scan {
        host,
        foreground: unsafe { GetForegroundWindow() },
        paths: HashMap::new(),
        windows: vec![],
    };
    unsafe { EnumWindows(Some(visit), LPARAM(&raw mut scan as isize)) }
        .context("Can't read open windows.")?;
    Ok(scan.windows)
}

pub fn act(window: &Window, intent: Intent, host: u32) -> Result<()> {
    let hwnd = HWND(window.id.hwnd as _);
    unsafe {
        ensure!(
            pid(hwnd) == window.id.pid
                && IsWindowVisible(hwnd).as_bool()
                && !cloaked(hwnd)
                && window_title(hwnd) == window.title,
            "This window has changed. Refresh Bar."
        );
        let minimized = IsIconic(hwnd).as_bool();
        if minimized && intent == Intent::Minimize {
            return Ok(());
        }
        let foreground = GetForegroundWindow();
        if intent.should_minimize(
            foreground == hwnd || (pid(foreground) == host && window.active),
            minimized,
        ) {
            ensure!(
                minimized || ShowWindowAsync(hwnd, SW_MINIMIZE).as_bool(),
                "Windows declined to minimize."
            );
            return Ok(());
        }
        if minimized {
            ensure!(
                ShowWindowAsync(hwnd, SW_RESTORE).as_bool(),
                "Windows declined to restore."
            );
        }
        let popup = GetLastActivePopup(hwnd);
        let target = if !IsWindowEnabled(hwnd).as_bool()
            && pid(popup) == window.id.pid
            && IsWindowVisible(popup).as_bool()
        {
            popup
        } else {
            hwnd
        };
        ensure!(
            SetForegroundWindow(target).as_bool() || GetForegroundWindow() == target,
            "Windows blocked activation. Use Alt+Tab or the Windows taskbar."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_selection_recovers_after_docking_without_overwriting_the_saved_choice() {
        let displays = [
            Display {
                id: "External".into(),
                ..Default::default()
            },
            Display {
                id: "Laptop".into(),
                primary: true,
                ..Default::default()
            },
        ];
        let settings = Settings {
            display: Some("External".into()),
            ..Default::default()
        };
        assert_eq!(
            Display::select(&displays[1..], &settings).unwrap().id,
            "Laptop"
        );
        assert_eq!(
            Display::select(&displays, &settings).unwrap().id,
            "External"
        );
        assert_eq!(
            Display::select(&displays, &Settings::default()).unwrap().id,
            "Laptop"
        );
        assert!(Display::select(&[], &settings).is_none());
    }

    #[test]
    fn scaled_strip_stays_inside_a_negative_origin_display() {
        let d = Display {
            work: RECT {
                left: -1900,
                top: -200,
                right: 0,
                bottom: 840,
            },
            dpi: 144,
            ..Default::default()
        };
        let mut settings = Settings::default();
        let horizontal = d.placement(&settings, 200, false);
        assert_eq!(
            (horizontal.x, horizontal.width, horizontal.height),
            (-1891, 1882, 72)
        );
        settings.edge = Edge::Right;
        let vertical = d.placement(&settings, 200, false);
        assert_eq!((vertical.x, vertical.y, vertical.height), (-81, -191, 1022));
    }

    #[test]
    fn rail_retains_edge_and_screen_coverage_does_not_include_maximized_work_area() {
        let display = Display {
            work: RECT {
                left: -1200,
                top: 0,
                right: 0,
                bottom: 860,
            },
            bounds: [-1200, 0, 0, 900],
            dpi: 144,
            ..Default::default()
        };
        assert!(!display.covers([-1200, 0, 0, 860]));
        assert!(display.covers([-1200, 0, 0, 900]));
        assert!(!display.covers([0, 0, 1200, 900]));
        for edge in [Edge::Left, Edge::Right, Edge::Bottom, Edge::Top] {
            let s = Settings {
                edge,
                retract: true,
                ..Default::default()
            };
            let open = display.placement(&s, 6, false);
            let rail = display.placement(&s, 6, true);
            assert_eq!(rail.width.min(rail.height), 11);
            match edge {
                Edge::Right => assert_eq!(open.x + open.width, rail.x + rail.width),
                Edge::Left => assert_eq!(open.x, rail.x),
                Edge::Bottom => assert_eq!(open.y + open.height, rail.y + rail.height),
                Edge::Top => assert_eq!(open.y, rail.y),
            }
        }
    }
}
