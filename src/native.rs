use crate::{
    layout::{Bounds, Display},
    model::{Intent, Window, WindowId},
};
use anyhow::{Context as _, Result, ensure};
use pulse_ui::{Latest, egui::Context};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::{Dwm::*, Gdi::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*},
    },
    core::BOOL,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Desktop {
    pub displays: Vec<Display>,
    pub windows: Vec<Window>,
    pub fullscreen: Option<Bounds>,
}

type Update = Result<Desktop, String>;

pub struct Watcher {
    pub latest: Arc<Latest<Update>>,
    wake: mpsc::SyncSender<()>,
}

impl Watcher {
    pub fn start(ctx: &Context) -> Result<Self> {
        let latest = Latest::new(ctx);
        let inbox = latest.clone();
        let (wake, rx) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("Bar desktop".into())
            .spawn(move || {
                let mut last: Option<Update> = None;
                loop {
                    let desktop = snapshot(last.as_ref().and_then(|s| s.as_ref().ok()))
                        .map_err(|e| format!("{e:#}"));
                    if last.as_ref() != Some(&desktop) {
                        inbox.post(desktop.clone());
                        last = Some(desktop);
                    }
                    if let Err(mpsc::RecvTimeoutError::Disconnected) =
                        rx.recv_timeout(Duration::from_millis(500))
                    {
                        break;
                    }
                }
            })?;
        Ok(Self { latest, wake })
    }

    pub fn refresh(&self) {
        let _ = self.wake.try_send(());
    }
}

fn bounds(rect: RECT) -> Bounds {
    Bounds {
        x: rect.left,
        y: rect.top,
        w: rect.right - rect.left,
        h: rect.bottom - rect.top,
    }
}

pub fn from_wide(data: &[u16]) -> String {
    String::from_utf16_lossy(&data[..data.iter().position(|&c| c == 0).unwrap_or(data.len())])
}

fn display_list() -> Result<Vec<(HMONITOR, Display)>> {
    unsafe extern "system" fn visit(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        param: LPARAM,
    ) -> BOOL {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) }.as_bool() {
            let mut dpi = 96;
            let mut y = 96;
            let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y) };
            let display = Display {
                id: from_wide(&info.szDevice),
                bounds: bounds(info.monitorInfo.rcMonitor),
                work: bounds(info.monitorInfo.rcWork),
                dpi: dpi.max(96),
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            };
            if display.work.w > 0 && display.work.h > 0 {
                // EnumDisplayMonitors calls us synchronously with this Vec on its caller's stack.
                unsafe { &mut *(param.0 as *mut Vec<(HMONITOR, Display)>) }
                    .push((monitor, display));
            }
        }
        BOOL(1)
    }
    let mut displays: Vec<(HMONITOR, Display)> = Vec::new();
    let param = LPARAM(&raw mut displays as isize);
    ensure!(
        unsafe { EnumDisplayMonitors(None, None, Some(visit), param) }.as_bool()
            && !displays.is_empty(),
        "Windows did not return a usable display"
    );
    displays.sort_by_key(|(_, d)| (!d.primary, d.bounds.x, d.bounds.y));
    Ok(displays)
}

pub fn displays() -> Result<Vec<Display>> {
    Ok(display_list()?.into_iter().map(|(_, d)| d).collect())
}

fn pid(hwnd: HWND) -> u32 {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut id)) };
    id
}

pub fn valid(id: WindowId) -> bool {
    let hwnd = HWND(id.hwnd as _);
    id.pid != 0 && id.pid != std::process::id() && pid(hwnd) == id.pid
}

fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut value).cast(),
            size_of_val(&value) as u32,
        );
    }
    value != 0
}

fn shell_window(hwnd: HWND) -> bool {
    let mut class = [0; 128];
    unsafe { GetClassNameW(hwnd, &mut class) };
    matches!(
        from_wide(&class).as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "MultitaskingViewFrame"
            | "TaskListThumbnailWnd"
            | "XamlExplorerHostIslandWindow"
    )
}

fn task_style(style: u32, ex: u32, owned: bool) -> bool {
    style & WS_CHILD.0 == 0
        && ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0
        && (!owned || ex & WS_EX_APPWINDOW.0 != 0)
}

// Comparing *client* bounds with the whole monitor avoids mistaking a normal
// maximized frame (or a maximized app above the Windows taskbar) for a game.
fn fullscreen_client(fg: HWND) -> Option<Bounds> {
    unsafe {
        if fg.is_invalid()
            || pid(fg) == std::process::id()
            || fg == GetShellWindow()
            || fg == GetDesktopWindow()
            || shell_window(fg)
            || IsIconic(fg).as_bool()
            || !IsWindowVisible(fg).as_bool()
            || IsZoomed(fg).as_bool()
                && GetWindowLongW(fg, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0
            || cloaked(fg)
        {
            return None;
        }
        let mut rect = RECT::default();
        let mut origin = POINT::default();
        GetClientRect(fg, &mut rect).ok()?;
        if !ClientToScreen(fg, &mut origin).as_bool() {
            return None;
        }
        let mut area = bounds(rect);
        area.x += origin.x;
        area.y += origin.y;
        Some(area)
    }
}

struct Scan<'a> {
    monitors: &'a [(HMONITOR, Display)],
    shell: HWND,
    foreground: HWND,
    owner: HWND,
    paths: HashMap<u32, Option<PathBuf>>,
    windows: Vec<Window>,
}

impl Scan<'_> {
    fn visit(&mut self, hwnd: HWND) {
        let process = pid(hwnd);
        if process == 0 || process == std::process::id() || hwnd == self.shell {
            return;
        }
        unsafe {
            let owner = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
            if !IsWindowVisible(hwnd).as_bool()
                || !task_style(
                    GetWindowLongW(hwnd, GWL_STYLE) as u32,
                    GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
                    !owner.is_invalid(),
                )
                || cloaked(hwnd)
                || shell_window(hwnd)
            {
                return;
            }
            let mut text = [0; 1024];
            if GetWindowTextW(hwnd, &mut text) <= 0 {
                return;
            }
            let title = from_wide(&text).trim().replace(['\r', '\n', '\t'], " ");
            if title.is_empty() {
                return;
            }
            let path = self
                .paths
                .entry(process)
                .or_insert_with(|| pulse_ui::native::executable(process))
                .clone();
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let display = self
                .monitors
                .iter()
                .find(|(h, _)| *h == monitor)
                .map(|(_, d)| d.id.clone())
                .unwrap_or_default();
            self.windows.push(Window {
                id: WindowId {
                    hwnd: hwnd.0 as isize,
                    pid: process,
                },
                title,
                path,
                display,
                minimized: IsIconic(hwnd).as_bool(),
                active: hwnd == self.foreground || hwnd == self.owner,
            });
        }
    }
}

fn snapshot(previous: Option<&Desktop>) -> Result<Desktop> {
    unsafe extern "system" fn visit(hwnd: HWND, param: LPARAM) -> BOOL {
        // The pointer is valid only for this synchronous EnumWindows call.
        unsafe { &mut *(param.0 as *mut Scan<'_>) }.visit(hwnd);
        BOOL(1)
    }
    let monitors = display_list()?;
    let fg = unsafe { GetForegroundWindow() };
    let ours = pid(fg) == std::process::id();
    let mut scan = Scan {
        monitors: &monitors,
        shell: unsafe { GetShellWindow() },
        foreground: fg,
        owner: unsafe { GetAncestor(fg, GA_ROOTOWNER) },
        paths: HashMap::new(),
        windows: Vec::new(),
    };
    unsafe { EnumWindows(Some(visit), LPARAM(&raw mut scan as isize)) }
        .context("Cannot read the window list")?;
    if ours && let Some(active) = previous.and_then(|d| d.windows.iter().find(|w| w.active)) {
        for w in &mut scan.windows {
            w.active = w.id == active.id && !w.minimized;
        }
    } else if let Some(i) = scan.windows.iter().position(|w| w.id.hwnd == fg.0 as isize) {
        for (j, w) in scan.windows.iter_mut().enumerate() {
            w.active = i == j;
        }
    }
    let fullscreen =
        fullscreen_client(fg).filter(|area| monitors.iter().any(|(_, d)| area.covers(d.bounds)));
    Ok(Desktop {
        windows: scan.windows,
        displays: monitors.into_iter().map(|(_, d)| d).collect(),
        fullscreen,
    })
}

/// Only style and move our own strip. Yield Z-order instead of hiding the
/// viewport, so redraws and automatic recovery still work under full screen.
pub fn place_strip(own: isize, target: Bounds, yield_to_fullscreen: bool) -> Result<()> {
    let hwnd = HWND(own as _);
    ensure!(
        pid(hwnd) == std::process::id(),
        "Cannot find the Bar window"
    );
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let desired = (ex | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
        let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        if ex != desired {
            SetWindowLongW(hwnd, GWL_EXSTYLE, desired as i32);
            flags |= SWP_FRAMECHANGED;
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const round).cast(),
                size_of_val(&round) as u32,
            );
        }
        let mut current = RECT::default();
        GetWindowRect(hwnd, &mut current)?;
        let change_level = (ex & WS_EX_TOPMOST.0 != 0) == yield_to_fullscreen;
        if !change_level && bounds(current) == target && ex == desired {
            return Ok(());
        }
        if !change_level {
            flags |= SWP_NOZORDER;
        }
        let level = if yield_to_fullscreen {
            HWND_BOTTOM
        } else {
            HWND_TOPMOST
        };
        SetWindowPos(
            hwnd,
            Some(level),
            target.x,
            target.y,
            target.w,
            target.h,
            flags,
        )?;
    }
    Ok(())
}

/// Re-check identity and the actual foreground at click time, not at the
/// previous scan. The strip itself does not take activation from the target.
pub fn act(id: WindowId, intent: Intent) -> Result<()> {
    let hwnd = HWND(id.hwnd as _);
    unsafe {
        ensure!(
            valid(id) && IsWindowVisible(hwnd).as_bool() && !cloaked(hwnd),
            "That window is no longer available"
        );
        let minimized = IsIconic(hwnd).as_bool();
        let foreground = GetForegroundWindow();
        let active = foreground == hwnd || GetAncestor(foreground, GA_ROOTOWNER) == hwnd;
        if intent.should_minimize(active, minimized) {
            ensure!(
                ShowWindowAsync(hwnd, SW_MINIMIZE).as_bool(),
                "Windows declined to minimize this window"
            );
            return Ok(());
        }
        if intent == Intent::Minimize {
            return Ok(());
        }
        if minimized {
            ensure!(
                ShowWindowAsync(hwnd, SW_RESTORE).as_bool(),
                "Windows declined to restore this window"
            );
        }
        let popup = GetLastActivePopup(hwnd);
        let target = if !IsWindowEnabled(hwnd).as_bool()
            && pid(popup) == id.pid
            && IsWindowVisible(popup).as_bool()
        {
            popup
        } else {
            hwnd
        };
        ensure!(
            SetForegroundWindow(target).as_bool() || GetForegroundWindow() == target,
            "Windows blocked the focus change. Try Alt+Tab or the Windows taskbar."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taskbar_skips_owned_popups_tools_and_no_activate_windows() {
        assert!(!task_style(WS_CHILD.0, 0, false));
        assert!(!task_style(0, WS_EX_NOACTIVATE.0, false));
        assert!(!task_style(0, WS_EX_TOOLWINDOW.0, false));
        assert!(!task_style(0, 0, true));
        assert!(task_style(0, WS_EX_APPWINDOW.0, true));
        assert!(task_style(WS_MINIMIZE.0, 0, false));
    }

    #[test]
    fn read_only_monitor_api_returns_valid_work_areas() {
        let list = displays().unwrap();
        assert!(list.iter().any(|d| d.primary));
        assert!(
            list.iter()
                .all(|d| d.bounds.covers(d.work) && d.scale() >= 1.)
        );
    }
}
