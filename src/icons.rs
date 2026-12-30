use crate::{
    model::{Group, Key, Settings, WindowId},
    native, pins,
};
use pulse_ui::egui::{ColorImage, Context, TextureHandle, TextureOptions, ViewportId};
use std::{collections::HashMap, path::PathBuf, ptr, slice, sync::mpsc, thread};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Gdi::*,
        UI::{Shell::ExtractIconExW, WindowsAndMessaging::*},
    },
    core::{HSTRING, Owned},
};

#[derive(Clone)]
struct Request {
    key: Key,
    window: Option<WindowId>,
    path: Option<PathBuf>,
}

struct Entry {
    window: Option<WindowId>,
    texture: Option<TextureHandle>,
}

pub struct Icons {
    requests: mpsc::Sender<Request>,
    results: mpsc::Receiver<(Request, Option<ColorImage>)>,
    cache: HashMap<Key, Entry>,
}

impl Icons {
    pub fn start(ctx: &Context) -> std::io::Result<Self> {
        let (requests, rx) = mpsc::channel::<Request>();
        let (tx, results) = mpsc::channel();
        let ctx = ctx.clone();
        thread::Builder::new()
            .name("Bar icons".into())
            .spawn(move || {
                while let Ok(request) = rx.recv() {
                    let image = request.icon().and_then(|icon| rasterize(*icon));
                    if tx.send((request, image)).is_err() {
                        break;
                    }
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
            })?;
        Ok(Self {
            requests,
            results,
            cache: HashMap::new(),
        })
    }

    pub fn sync(&mut self, groups: &[Group], settings: &Settings) {
        let mut old = std::mem::take(&mut self.cache);
        for group in groups {
            let window = group.windows.first().map(|w| w.id);
            let mut entry = old.remove(&group.key);
            if entry.as_ref().is_none_or(|e| e.window != window) {
                let _ = self.requests.send(Request {
                    key: group.key.clone(),
                    window,
                    path: group.path(settings).map(PathBuf::from),
                });
                entry = Some(Entry {
                    window,
                    texture: entry.and_then(|e| e.texture),
                });
            }
            self.cache.insert(group.key.clone(), entry.unwrap());
        }
    }

    pub fn receive(&mut self, ctx: &Context) {
        for (request, image) in self.results.try_iter() {
            if let Some(entry) = self.cache.get_mut(&request.key)
                && entry.window == request.window
            {
                entry.texture =
                    image.map(|image| ctx.load_texture("task icon", image, TextureOptions::LINEAR));
            }
        }
    }

    pub fn get(&self, key: &Key) -> Option<&TextureHandle> {
        self.cache.get(key)?.texture.as_ref()
    }
}

impl Request {
    fn icon(&self) -> Option<Owned<HICON>> {
        if let Some(window) = self.window
            && native::valid(window)
        {
            let hwnd = HWND(window.hwnd as _);
            for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
                let mut raw = 0;
                let ok = unsafe {
                    SendMessageTimeoutW(
                        hwnd,
                        WM_GETICON,
                        WPARAM(kind as usize),
                        LPARAM(0),
                        SMTO_BLOCK | SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                        45,
                        Some(&mut raw),
                    )
                };
                if ok.0 == 0 {
                    break;
                }
                if let Some(icon) = copy_icon(raw) {
                    return Some(icon);
                }
            }
            for kind in [GCLP_HICON, GCLP_HICONSM] {
                if let Some(icon) = copy_icon(unsafe { GetClassLongPtrW(hwnd, kind) }) {
                    return Some(icon);
                }
            }
        }
        let local = pins::local_file(self.path.as_deref()?, "exe").ok()?;
        let mut icon = HICON::default();
        let count =
            unsafe { ExtractIconExW(&HSTRING::from(local.as_path()), 0, Some(&mut icon), None, 1) };
        (count == 1 && !icon.is_invalid()).then(|| unsafe { Owned::new(icon) })
    }
}

// WM_GETICON and class icons are borrowed from the application.
fn copy_icon(raw: usize) -> Option<Owned<HICON>> {
    let icon = HICON(raw as _);
    if icon.is_invalid() {
        return None;
    }
    Some(unsafe { Owned::new(CopyIcon(icon).ok()?) })
}

const SIDE: usize = 64;

fn rasterize(icon: HICON) -> Option<ColorImage> {
    let size = SIDE as i32;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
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
            ptr::write_bytes(data.cast::<u8>(), fill, SIDE * SIDE * 4);
            DrawIconEx(dc, 0, 0, icon, size, size, 0, None, DI_NORMAL).ok()?;
            let _ = GdiFlush();
            Some(slice::from_raw_parts(data.cast::<u8>(), SIDE * SIDE * 4).to_vec())
        };
        let result = (!old.is_invalid())
            .then(|| render(0).zip(render(255)))
            .flatten();
        if !old.is_invalid() {
            SelectObject(dc, old);
        }
        let _ = DeleteDC(dc);
        let (mut dark, white) = result?;
        // Recover coverage from the two backgrounds. This also handles classic
        // mask icons whose GDI alpha byte is zero even on opaque pixels.
        for (p, light) in dark
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(white.as_chunks::<4>().0)
        {
            p[3] = 255 - light[0].saturating_sub(p[0]);
            p.swap(0, 2);
        }
        Some(ColorImage::from_rgba_premultiplied([SIDE, SIDE], &dark))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_icon_renders_in_memory_with_coverage() {
        let system = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap();
        let icon = copy_icon(system.0 as usize).unwrap();
        let image = rasterize(*icon).unwrap();
        assert!(image.pixels.iter().any(|p| p.a() > 0));
        assert!(image.pixels.iter().any(|p| p.a() == 0));
    }
}
