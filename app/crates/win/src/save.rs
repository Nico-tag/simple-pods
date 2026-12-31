//! Windows' own window for saving a file.

use std::path::PathBuf;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOLDERID_Downloads, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FileSaveDialog, IFileSaveDialog, IShellItem, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN_FILESYSPATH,
};
use windows::core::{HSTRING, Result, w};

/// Asks where to put a text file called `name`, in Downloads unless another place was used before.
/// `None`: cancelled. `owner`: the window it belongs to.
pub fn ask(owner: Option<isize>, name: &str) -> Result<Option<PathBuf>> {
    let name = HSTRING::from(name);
    // The dialog needs a thread of the other kind than the rest of this crate.
    std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let answer = show(owner, &name);
        CoUninitialize();
        answer
    })
    .join()
    .unwrap_or_else(|_| Err(windows::core::Error::from_thread()))
}

unsafe fn show(owner: Option<isize>, name: &HSTRING) -> Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM)?;
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Text"), pszSpec: w!("*.txt") }])?;
        dialog.SetDefaultExtension(w!("txt"))?;
        dialog.SetFileName(name)?;
        if let Ok(downloads) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) {
            let _ = dialog.SetDefaultFolder(&downloads);
        }
        match dialog.Show(owner.map(|h| HWND(h as *mut _))) {
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            other => other?,
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(PathBuf::from(text?)))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "needs a hand on the keyboard"]
    fn asks() {
        println!("{:?}", super::ask(None, "Simple-pods-log"));
    }
}
