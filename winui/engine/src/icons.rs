use crate::{
    desktop::{local_file, pid},
    model::{Group, Settings},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{ptr, slice};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Gdi::*,
        UI::{Shell::ExtractIconExW, WindowsAndMessaging::*},
    },
    core::{HSTRING, Owned},
};

fn task_icon(group: &Group, settings: &Settings) -> Option<Owned<HICON>> {
    if let Some(window) = group.windows.first() {
        let hwnd = HWND(window.id.hwnd as _);
        if pid(hwnd) != window.id.pid {
            return None;
        }
        for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
            let mut icon = 0;
            let ok = unsafe {
                SendMessageTimeoutW(
                    hwnd,
                    WM_GETICON,
                    WPARAM(kind as usize),
                    LPARAM(0),
                    SMTO_BLOCK | SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                    45,
                    Some(&mut icon),
                )
            };
            if ok.0 == 0 {
                break;
            }
            if let Some(owned) = copy(icon) {
                return Some(owned);
            }
        }
        for kind in [GCLP_HICON, GCLP_HICONSM] {
            if let Some(owned) = copy(unsafe { GetClassLongPtrW(hwnd, kind) }) {
                return Some(owned);
            }
        }
    }
    let path = group.path(settings)?;
    local_file(path, "exe").ok()?;
    let mut icon = HICON::default();
    let count = unsafe { ExtractIconExW(&HSTRING::from(path), 0, Some(&mut icon), None, 1) };
    (count == 1 && !icon.is_invalid()).then(|| unsafe { Owned::new(icon) })
}

fn copy(value: usize) -> Option<Owned<HICON>> {
    let icon = HICON(value as _);
    if icon.is_invalid() {
        return None;
    }
    Some(unsafe { Owned::new(CopyIcon(icon).ok()?) })
}

pub fn read(group: &Group, settings: &Settings) -> Option<String> {
    let icon = task_icon(group, settings)?;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 32,
            biHeight: -32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut data = ptr::null_mut();
    unsafe {
        let bitmap =
            Owned::new(CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut data, None, 0).ok()?);
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let old = SelectObject(dc, (*bitmap).into());
        let render = |fill: u8| {
            ptr::write_bytes(data.cast::<u8>(), fill, 4096);
            DrawIconEx(dc, 0, 0, *icon, 32, 32, 0, None, DI_NORMAL).ok()?;
            let _ = GdiFlush();
            Some(slice::from_raw_parts(data.cast::<u8>(), 4096).to_vec())
        };
        let pair = (!old.is_invalid())
            .then(|| render(0).zip(render(255)))
            .flatten();
        if !old.is_invalid() {
            SelectObject(dc, old);
        }
        let _ = DeleteDC(dc);
        let (mut dark, light) = pair?;
        // Two backgrounds also recover alpha for old mask-only icons.
        for (d, l) in dark
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(light.as_chunks::<4>().0)
        {
            d[3] = 255 - l[0].saturating_sub(d[0]);
        }
        Some(STANDARD.encode(dark))
    }
}
