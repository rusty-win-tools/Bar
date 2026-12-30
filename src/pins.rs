use crate::{
    model::{Pin, app_name, check_path},
    native::from_wide,
};
use anyhow::{Context as _, Result, ensure};
use pulse_ui::{Latest, egui::Context};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
    thread,
};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        Storage::FileSystem::{GetBinaryTypeW, GetDriveTypeW},
        System::{Com::*, WindowsProgramming::*},
        UI::{
            Input::KeyboardAndMouse::GetActiveWindow,
            Shell::{Common::COMDLG_FILTERSPEC, *},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HSTRING, Interface, PCWSTR, PWSTR, w},
};

#[derive(Clone, Copy)]
pub enum Folder {
    Home,
    Desktop,
    Documents,
    Downloads,
    Pictures,
}

pub enum Job {
    Choose,
    Inspect(PathBuf),
    Launch(PathBuf),
    Folder(Folder),
}

pub enum Outcome {
    Cancelled,
    Preview(Pin),
    Opened,
}

pub type Pending = Arc<Latest<Result<Outcome>>>;

impl Job {
    pub fn start(self, ctx: &Context, root: isize) -> Result<Pending> {
        // GetActiveWindow is thread-local. Prefer the panel as the picker owner.
        let active = unsafe { GetActiveWindow() };
        let owner = if active.is_invalid() {
            root
        } else {
            active.0 as isize
        };
        let pending = Latest::new(ctx);
        let answer = pending.clone();
        thread::Builder::new()
            .name("Bar shortcuts".into())
            .spawn(move || {
                let result = unsafe {
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
                }
                .ok()
                .context("Cannot initialize Windows Shell")
                .and_then(|()| {
                    let outcome = self.run(HWND(owner as _));
                    unsafe { CoUninitialize() };
                    outcome
                });
                answer.post(result);
            })?;
        Ok(pending)
    }

    fn run(self, owner: HWND) -> Result<Outcome> {
        match self {
            Self::Choose => match choose(owner)? {
                Some(path) => inspect(&path),
                None => Ok(Outcome::Cancelled),
            },
            Self::Inspect(path) => inspect(&path),
            Self::Launch(path) => {
                let exe = local_executable(&path).context(
                    "This pin is unavailable. If the app moved, unpin it and choose it again",
                )?;
                ensure!(
                    exe.as_os_str().eq_ignore_ascii_case(path.as_os_str()),
                    "This pin points somewhere new. Unpin it and review the new application."
                );
                open(owner, &exe)
            }
            Self::Folder(folder) => {
                let id = match folder {
                    Folder::Home => FOLDERID_Profile,
                    Folder::Desktop => FOLDERID_Desktop,
                    Folder::Documents => FOLDERID_Documents,
                    Folder::Downloads => FOLDERID_Downloads,
                    Folder::Pictures => FOLDERID_Pictures,
                };
                let path = take_path(unsafe { SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) }?);
                ensure!(path.is_dir(), "That Windows folder is unavailable");
                open(owner, &path)
            }
        }
    }
}

fn take_path(value: PWSTR) -> PathBuf {
    // Both IShellItem::GetDisplayName and SHGetKnownFolderPath use the COM allocator.
    unsafe {
        let path = OsString::from_wide(value.as_wide());
        CoTaskMemFree(Some(value.0.cast()));
        path.into()
    }
}

fn choose(owner: HWND) -> Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetTitle(w!("Choose a trusted app to pin"))?;
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: w!("Applications and shortcuts"),
            pszSpec: w!("*.exe;*.lnk"),
        }])?;
        dialog.SetOptions(
            dialog.GetOptions()?
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT
                | FOS_FORCEFILESYSTEM
                | FOS_FILEMUSTEXIST
                | FOS_PATHMUSTEXIST
                | FOS_NODEREFERENCELINKS,
        )?;
        if let Err(e) = dialog.Show(Some(owner)) {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(None);
            }
            return Err(e.into());
        }
        Ok(Some(take_path(
            dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?,
        )))
    }
}

fn shortcut(path: &Path) -> Result<PathBuf> {
    let mut target = vec![0; 32768];
    let mut args = vec![0; 32768];
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let persist: IPersistFile = link.cast()?;
        persist.Load(&HSTRING::from(path), STGM_READ)?;
        // Do not Resolve, execute or save the link. In particular, avoid network
        // searches, repair prompts, tracking updates and argument forwarding.
        link.GetArguments(&mut args)?;
        link.GetPath(&mut target, ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
    }
    shortcut_target(&from_wide(&target), &from_wide(&args))
}

fn shortcut_target(target: &str, args: &str) -> Result<PathBuf> {
    ensure!(
        args.is_empty(),
        "Shortcuts with arguments aren’t supported. Choose the .exe instead."
    );
    let path = PathBuf::from(target);
    check_path(&path, "exe").context("The shortcut must point directly to a local app")?;
    Ok(path)
}

fn local_drive(path: &Path) -> bool {
    let Some(root) = path.to_str().and_then(|s| s.get(..3)) else {
        return false;
    };
    matches!(
        unsafe { GetDriveTypeW(&HSTRING::from(root)) },
        DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK
    )
}

pub fn local_file(path: &Path, ext: &str) -> Result<PathBuf> {
    check_path(path, ext)?;
    ensure!(local_drive(path), "Choose a local drive");
    let canonical = std::fs::canonicalize(path).context("File not found or access denied")?;
    let value = canonical.to_str().context("Invalid file name")?;
    let resolved = PathBuf::from(value.strip_prefix(r"\\?\").unwrap_or(value));
    check_path(&resolved, ext)?;
    ensure!(
        local_drive(&resolved) && resolved.is_file(),
        "Choose a local file"
    );
    Ok(resolved)
}

fn local_executable(path: &Path) -> Result<PathBuf> {
    let exe = local_file(path, "exe")?;
    let mut kind = 0;
    unsafe { GetBinaryTypeW(&HSTRING::from(exe.as_path()), &mut kind) }
        .context("Choose a Windows application (.exe)")?;
    ensure!(
        matches!(kind, SCS_32BIT_BINARY | SCS_64BIT_BINARY),
        "Not a Windows desktop app"
    );
    Ok(exe)
}

fn inspect(source: &Path) -> Result<Outcome> {
    let path = if source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
    {
        let target = shortcut(&local_file(source, "lnk")?).context("Cannot use this shortcut")?;
        local_executable(&target)?
    } else {
        local_executable(source)?
    };
    Ok(Outcome::Preview(Pin {
        name: app_name(source),
        path,
    }))
}

/// Only a verified executable or Windows known folder ever reaches this API.
/// The file and verb are separate; parameters are always null.
fn open(owner: HWND, path: &Path) -> Result<Outcome> {
    let code = unsafe {
        ShellExecuteW(
            Some(owner),
            w!("open"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    }
    .0 as isize;
    ensure!(
        code > 32,
        "Windows could not open this item (code {code}). Check access or the app’s location."
    );
    Ok(Outcome::Opened)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_only_imported_as_plain_app_targets() {
        let path = r"C:\Tools with spaces\Editor.EXE";
        assert_eq!(shortcut_target(path, "").unwrap(), PathBuf::from(path));
        assert!(shortcut_target(path, "--profile work").is_err());
        for target in [
            "",
            r"C:\Links\Another.lnk",
            "shell:AppsFolder",
            r"%APPDATA%\App.exe",
        ] {
            assert!(shortcut_target(target, "").is_err());
        }
    }
}
