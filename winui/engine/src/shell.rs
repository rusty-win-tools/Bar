use crate::{
    desktop::{local_app, local_file, wide},
    model::{Pin, app_name, check_path},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr,
};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::*,
        UI::{
            Shell::{Common::COMDLG_FILTERSPEC, *},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HSTRING, Interface, PCWSTR, PWSTR, w},
};

fn shell<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
        .ok()
        .context("Cannot initialize Windows Shell.")?;
    let result = f();
    unsafe { CoUninitialize() };
    result
}

fn shell_path(value: PWSTR) -> PathBuf {
    unsafe {
        let path = OsString::from_wide(value.as_wide());
        CoTaskMemFree(Some(value.0.cast()));
        path.into()
    }
}

pub fn choose(owner: isize) -> Result<Option<PathBuf>> {
    shell(|| unsafe {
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
        if let Err(error) = dialog.Show(Some(HWND(owner as _))) {
            if error.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(None);
            }
            return Err(error.into());
        }
        Ok(Some(shell_path(
            dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?,
        )))
    })
}

fn direct_target(path: &str, args: &str) -> Result<PathBuf> {
    ensure!(
        args.is_empty(),
        "Shortcuts with arguments aren't supported. Choose the .exe instead."
    );
    let target = PathBuf::from(path);
    check_path(&target, "exe").context("Select a shortcut directly to a local desktop app.")?;
    Ok(target)
}

fn shortcut(source: &Path) -> Result<PathBuf> {
    local_file(source, "lnk")?;
    ensure!(
        (1..=1024 * 1024).contains(&source.metadata()?.len()),
        "Choose a shortcut up to 1 MB."
    );
    shell(|| unsafe {
        let mut target = vec![0; 32768];
        let mut args = vec![0; 32768];
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(&HSTRING::from(source), STGM_READ)?;
        // Inspect raw metadata only: never resolve, repair, save or execute a link.
        link.GetArguments(&mut args)?;
        link.GetPath(&mut target, ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
        direct_target(&wide(&target), &wide(&args))
    })
}

pub fn inspect(paths: &[PathBuf]) -> Result<Pin> {
    let [source] = paths else {
        bail!("Choose one application or shortcut to pin.");
    };
    let path = if source
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
    {
        shortcut(source)?
    } else {
        source.clone()
    };
    local_app(&path)?;
    Ok(Pin {
        name: app_name(source),
        path,
    })
}

pub fn folder(which: &str) -> Result<()> {
    let id = match which {
        "Home" => FOLDERID_Profile,
        "Downloads" => FOLDERID_Downloads,
        "Desktop" => FOLDERID_Desktop,
        "Pictures" => FOLDERID_Pictures,
        "Documents" => FOLDERID_Documents,
        _ => bail!("Choose a Windows folder."),
    };
    shell(|| unsafe {
        let path = shell_path(SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None)?);
        ensure!(path.is_dir(), "This Windows folder is unavailable.");
        let code = ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(path.as_path()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
        .0 as isize;
        ensure!(
            code > 32,
            "Explorer couldn't open this folder (code {code})."
        );
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_arguments_and_indirection_are_not_importable() {
        let path = r"C:\Tools\Editor.exe";
        assert_eq!(direct_target(path, "").unwrap(), Path::new(path));
        assert!(direct_target(path, "--open").is_err());
        for invalid in [
            r"C:\Tools\run.lnk",
            r"C:\Tools\..\run.exe",
            r"\\remote\app.exe",
            "shell:AppsFolder",
        ] {
            assert!(direct_target(invalid, "").is_err());
        }
        assert!(inspect(&[]).is_err());
        assert!(inspect(&[path.into(), path.into()]).is_err());
    }
}
