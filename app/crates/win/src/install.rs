//! Installs the program for this user, and removes it again. No admin rights, no other program:
//! the app's own file is the installer.
//!
//! What it leaves behind, all of it the user's own: one folder with the program, a Start menu
//! entry, the line in "Installed apps", and the start-up entry if wanted.

use crate::desktop;
use bud_core::moving;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, CoTaskMemFree, IDispatch, IPersistFile, IServiceProvider, STGM_READ,
};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    CSIDL_DESKTOP, FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, IShellBrowser, IShellDispatch2, IShellFolderViewDual,
    IShellLinkW, IShellWindows, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SID_STopLevelBrowser, SVGIO_BACKGROUND, SWC_DESKTOP,
    SWFO_NEEDDISPATCH, ShellLink, ShellWindows,
};
use windows::core::{BSTR, GUID, HSTRING, Interface, PWSTR, Result};

/// The first version that understands `--quit`. Older ones would open their window.
const QUITS_ON_REQUEST: [u32; 3] = [0, 3, 0];
const QUIT_LIMIT: Duration = Duration::from_secs(2);
/// How long Explorer may take to start the app.
const START_LIMIT: Duration = Duration::from_secs(3);
/// A virus scanner may hold a new file for a moment.
const FILE_LIMIT: Duration = Duration::from_secs(4);

pub struct Program {
    /// Also the name of the folder, the shortcut and the registry entries.
    pub name: &'static str,
    pub version: &'static str,
    pub about: &'static str,
    /// The folder of its settings and its log.
    pub data: &'static str,
    /// The same program under earlier names. `install` replaces it.
    pub former: &'static [Former],
}

pub struct Former {
    pub name: &'static str,
    pub data: &'static str,
}

impl Former {
    fn program(&self) -> Program {
        Program { name: self.name, version: "", about: "", data: self.data, former: &[] }
    }
}

/// What went wrong, in words for the user, and the system's own.
#[derive(Debug)]
pub struct Problem(pub &'static str, pub String);

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.0, self.1)
    }
}

fn or<T, E: std::fmt::Display>(r: std::result::Result<T, E>, what: &'static str) -> std::result::Result<T, Problem> {
    r.map_err(|e| Problem(what, e.to_string()))
}

fn known(id: &GUID) -> Result<PathBuf> {
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let path = text.to_string();
        CoTaskMemFree(Some(text.0.cast()));
        Ok(PathBuf::from(path?))
    }
}

fn numbers(version: &str) -> [u32; 3] {
    let mut parts = version.split('.').map(|p| p.parse().unwrap_or(0));
    std::array::from_fn(|_| parts.next().unwrap_or(0))
}

/// Tries again while something else still holds the file.
fn patiently(mut f: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let from = Instant::now();
    loop {
        match f() {
            Err(_) if from.elapsed() < FILE_LIMIT => std::thread::sleep(Duration::from_millis(50)),
            other => return other,
        }
    }
}

fn gone(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

impl Program {
    fn folder(&self) -> Result<PathBuf> {
        Ok(known(&FOLDERID_LocalAppData)?.join(self.name))
    }

    pub fn exe(&self) -> Result<PathBuf> {
        Ok(self.folder()?.join(format!("{}.exe", self.name.to_lowercase())))
    }

    fn entry(&self) -> HSTRING {
        HSTRING::from(format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}", self.name))
    }

    fn shortcut(&self) -> Result<PathBuf> {
        Ok(known(&FOLDERID_Programs)?.join(format!("{}.lnk", self.name)))
    }

    /// The version that is installed now.
    pub fn installed(&self) -> Option<String> {
        if !self.exe().ok()?.exists() {
            return None;
        }
        desktop::read_text(&self.entry(), "DisplayVersion")
    }

    /// The name and version that are installed now, under this name or an earlier one.
    pub fn found(&self) -> Option<(&'static str, String)> {
        let now = self.installed().map(|v| (self.name, v));
        now.or_else(|| self.former.iter().find_map(|f| Some((f.name, f.program().installed()?))))
    }

    pub fn data_of(&self, name: &str) -> &'static str {
        self.former.iter().find(|f| f.name == name).map_or(self.data, |f| f.data)
    }

    /// Where the settings and the log are.
    fn data_folder(&self) -> Result<PathBuf> {
        Ok(known(&FOLDERID_LocalAppData)?.join(self.data))
    }

    /// Copies this program to its place and starts it there, in the background.
    pub fn install(&self, start_with_windows: bool) -> std::result::Result<(), Problem> {
        let folder = or(self.folder(), "Windows did not say where programs go")?;
        let exe = or(self.exe(), "Windows did not say where programs go")?;
        let new = exe.with_extension("new");
        // Read and written, not copied: a copy would also take over the mark "from the internet",
        // and Windows would warn about the installed app again and again.
        let program = or(std::env::current_exe().and_then(std::fs::read), "The installer could not read itself")?;
        or(std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&new, &program)), "The program could not be copied")?;
        let gentle = self.installed().is_some_and(|v| numbers(&v) >= QUITS_ON_REQUEST);
        stop(&exe, gentle);
        for old in self.former.iter().map(Former::program) {
            // It writes its settings when it ends, so it ends first.
            let gentle = old.installed().is_some_and(|v| numbers(&v) >= QUITS_ON_REQUEST);
            stop(&or(old.exe(), "Windows did not say where programs go")?, gentle);
            let (from, to) = or(old.data_folder().and_then(|f| Ok((f, self.data_folder()?))), "Windows did not say where settings go")?;
            or(moving::take_over(&from, &old.name.to_lowercase(), &to, &self.name.to_lowercase()), "The settings could not be taken over")?;
        }
        // Replaces the old file in one step, or leaves it as it was.
        or(patiently(|| std::fs::rename(&new, &exe)), "The old version is still open")?;

        or(self.make_shortcut(&exe), "The Start menu entry could not be made")?;
        or(self.register(&folder, &exe, program.len()), "Windows did not take the entry for Installed apps")?;
        or(desktop::set_start_with_windows_at(self.name, start_with_windows.then_some(&exe)), "The start-up entry could not be made")?;
        self.remove_the_former();
        // Run as administrator, the installer would hand its rights on to the app.
        if desktop::has_admin_rights() && ask_explorer(&exe, "--background").is_ok() && runs_soon(&exe) {
            return Ok(());
        }
        or(Command::new(&exe).arg("--background").current_dir(&folder).spawn(), "Installed, but it did not start")?;
        Ok(())
    }

    /// Shows the window of the app that was just installed. As administrator Explorer does it, or an app
    /// that is not up yet would get the installer's rights.
    pub fn open(&self) -> std::result::Result<(), Problem> {
        let exe = or(self.exe(), "Windows did not say where programs go")?;
        if desktop::has_admin_rights() {
            return or(ask_explorer(&exe, "--open"), "Explorer did not start it");
        }
        or(Command::new(&exe).arg("--open").spawn(), "It did not start").map(drop)
    }

    fn make_shortcut(&self, exe: &Path) -> Result<()> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe))?;
            link.SetArguments(&HSTRING::from("--open"))?;
            link.SetDescription(&HSTRING::from(self.about))?;
            link.SetIconLocation(&HSTRING::from(exe), 0)?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(self.shortcut()?.as_path()), true)
        }
    }

    fn register(&self, folder: &Path, exe: &Path, size: usize) -> Result<()> {
        let key = self.entry();
        let quoted = format!("\"{}\"", exe.display());
        for (name, text) in [
            ("DisplayName", self.name.to_owned()),
            ("DisplayVersion", self.version.to_owned()),
            ("DisplayIcon", quoted.clone()),
            ("InstallLocation", folder.display().to_string()),
            ("UninstallString", format!("{quoted} --uninstall")),
            ("QuietUninstallString", format!("{quoted} --uninstall")),
        ] {
            desktop::write_text(&key, name, &text)?;
        }
        for (name, value) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", (size / 1024) as u32)] {
            desktop::write_number(&key, name, value)?;
        }
        Ok(())
    }

    /// The new one is in place. If something of the old one resists, it still works, and Windows' list of
    /// programs still has an entry for the rest.
    fn remove_the_former(&self) {
        for old in self.former.iter().map(Former::program) {
            if let Ok(folder) = old.folder() {
                old.clean_up_after_0_2(&folder);
            }
            let _ = old.uninstall();
            if let (Ok(from), Ok(to)) = (old.data_folder(), self.data_folder()) {
                moving::clear(&from, &old.name.to_lowercase(), &to, &self.name.to_lowercase());
            }
        }
    }

    /// Versions up to 0.2 came with another installer, which kept a program and notes of its own.
    fn clean_up_after_0_2(&self, folder: &Path) {
        let _ = gone(&folder.join("uninstall.exe"));
        unsafe {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &self.entry(), windows::core::w!("Publisher"));
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &self.entry(), windows::core::w!("MainBinaryName"));
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"Software\github\{}", self.name)));
        }
    }

    /// Everything `install` made. Settings and log stay; `leftovers` says where they are.
    pub fn uninstall(&self) -> std::result::Result<(), Problem> {
        let folder = or(self.folder(), "Windows did not say where programs go")?;
        let exe = or(self.exe(), "Windows did not say where programs go")?;
        stop(&exe, true);
        let _ = desktop::set_start_with_windows_at(self.name, None);
        for place in [self.shortcut(), known(&FOLDERID_Desktop).map(|d| d.join(format!("{}.lnk", self.name)))].into_iter().flatten() {
            if leads_to(&place, &exe) {
                let _ = gone(&place);
            }
        }
        // A running program cannot delete itself, but it can be moved out of the way. Windows
        // empties the folder for temporary files by itself. The one before a new name is not running.
        let aside = std::env::temp_dir().join(format!("{}-removed-{}.exe", self.name.to_lowercase(), std::process::id()));
        if exe.exists() {
            let removed = gone(&exe).or_else(|_| std::fs::rename(&exe, &aside)).or_else(|_| patiently(|| gone(&exe)));
            or(removed, "The program could not be removed")?;
        }
        let _ = gone(&exe.with_extension("new"));
        let _ = gone(&folder.join("uninstall.exe"));
        // Not with its contents: whatever else is in there is not ours.
        let _ = std::fs::remove_dir(&folder);
        let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &self.entry()) };
        or(desktop::gone_is_fine(r), "The entry in Installed apps could not be removed")
    }
}

/// Explorer runs with the rights of the user, and so does what it starts: the way of Raymond Chen,
/// devblogs.microsoft.com/oldnewthing/20131118-00/?p=2643.
fn ask_explorer(exe: &Path, flag: &str) -> Result<()> {
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let (mut window, nothing) = (0, VARIANT::default());
        let here = VARIANT::from(CSIDL_DESKTOP as i32);
        let desktop = all.FindWindowSW(&here, &nothing, SWC_DESKTOP, &mut window, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let folder: IDispatch = browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = folder.cast::<IShellFolderViewDual>()?.Application()?.cast()?;
        shell.ShellExecute(&BSTR::from(exe.to_string_lossy().as_ref()), &VARIANT::from(flag), &nothing, &nothing, &nothing)
    }
}

fn runs_soon(exe: &Path) -> bool {
    let from = Instant::now();
    while from.elapsed() < START_LIMIT {
        let copies = running(exe);
        if !copies.is_empty() {
            copies.into_iter().for_each(|h| drop(unsafe { CloseHandle(h) }));
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn leads_to(shortcut: &Path, exe: &Path) -> bool {
    let target = || -> Result<String> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(&HSTRING::from(shortcut), STGM_READ)?;
            let mut path = [0u16; 1024];
            link.GetPath(&mut path, std::ptr::null_mut(), 0)?;
            let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
            Ok(String::from_utf16_lossy(&path[..end]))
        }
    };
    target().is_ok_and(|t| same(Path::new(&t), exe))
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// The running copies of exactly this file, without this process.
fn running(exe: &Path) -> Vec<windows::Win32::Foundation::HANDLE> {
    let mut found = Vec::new();
    let wanted = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut p).is_ok();
        while more {
            let end = p.szExeFile.iter().position(|&c| c == 0).unwrap_or(p.szExeFile.len());
            let name = String::from_utf16_lossy(&p.szExeFile[..end]).to_lowercase();
            if name == wanted && p.th32ProcessID != std::process::id() {
                let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE;
                if let Ok(h) = OpenProcess(rights, false, p.th32ProcessID) {
                    let mut path = [0u16; 1024];
                    let mut len = path.len() as u32;
                    let known = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len).is_ok();
                    if known && same(Path::new(&String::from_utf16_lossy(&path[..len as usize])), exe) {
                        found.push(h);
                    } else {
                        let _ = CloseHandle(h);
                    }
                }
            }
            more = Process32NextW(list, &mut p).is_ok();
        }
        let _ = CloseHandle(list);
    }
    found
}

/// Ends the installed app. `gentle`: ask first, so that its icon leaves the taskbar with it.
fn stop(exe: &Path, gentle: bool) {
    let copies = running(exe);
    if copies.is_empty() {
        return;
    }
    if gentle {
        let _ = Command::new(exe).arg("--quit").spawn();
    }
    let from = Instant::now();
    for h in copies {
        let left = if gentle { QUIT_LIMIT.saturating_sub(from.elapsed()) } else { Duration::ZERO };
        unsafe {
            if WaitForSingleObject(h, left.as_millis() as u32) != WAIT_OBJECT_0 {
                let _ = TerminateProcess(h, 0);
                WaitForSingleObject(h, 3_000);
            }
            let _ = CloseHandle(h);
        }
    }
}
