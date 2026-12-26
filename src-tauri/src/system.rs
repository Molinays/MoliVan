//! Reads the state of Windows and repairs the Vanguard services.
//! Never touches Vanguard files: it only changes how its services start, and starts them.

use crate::diagnosis::{Confirmation, Facts, START_AUTO, START_SYSTEM, BOOT_MARGIN_S};
use std::ffi::OsStr;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::TpmBaseServices::{Tbsi_GetDeviceInfo, TPM_DEVICE_INFO};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, SW_HIDE};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

const STATE_FILE: &str = r"C:\Windows\vgkbootstatus.dat";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUNONCE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
const STARTUP_NAME: &str = "MoliVan";
const NO_WINDOW: u32 = 0x0800_0000;

const GAMES: [&str; 4] = ["valorant.exe", "valorant-win64-shipping.exe", "league of legends.exe", "leagueclient.exe"];
const RIOT_CLIENT: [&str; 6] = [
    "riotclientservices.exe", "riot client.exe", "riotclientux.exe",
    "riotclientuxrender.exe", "riotclientcrashhandler.exe", "leagueclientux.exe",
];

/// Exit codes of the elevated process.
pub mod exit_code {
    pub const OK: i32 = 0;
    pub const MISSING: i32 = 10;
    pub const CONFIG: i32 = 11;
    pub const VGC_NOT_STARTING: i32 = 12;
    pub const NOT_CONFIRMED: i32 = 13;
    pub const CANCELLED: i32 = 1223;
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

fn service_key(name: &str) -> Option<RegKey> {
    RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"SYSTEM\CurrentControlSet\Services\{name}")).ok()
}

fn service_start(name: &str) -> Option<u32> {
    service_key(name)?.get_value("Start").ok()
}

/// Vanguard folder, taken from the service rather than a fixed path.
fn vanguard_dir() -> PathBuf {
    service_key("vgc")
        .and_then(|k| k.get_value::<String, _>("ImagePath").ok())
        .and_then(|p| Path::new(p.trim_matches('"')).parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\Riot Vanguard"))
}

struct Service(SC_HANDLE);
impl Drop for Service {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

fn open_service(name: &str, access: u32) -> Option<Service> {
    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return None;
        }
        let scm = Service(scm);
        let s = OpenServiceW(scm.0, wide(name).as_ptr(), access);
        (!s.is_null()).then_some(Service(s))
    }
}

fn service_state(name: &str) -> u32 {
    let Some(s) = open_service(name, SERVICE_QUERY_STATUS) else { return 0 };
    unsafe {
        let mut st: SERVICE_STATUS = std::mem::zeroed();
        if QueryServiceStatus(s.0, &mut st) == 0 { 0 } else { st.dwCurrentState }
    }
}

/// Vanguard leaves the VAN code as the exit code of `vgc`. Larger numbers are other errors.
fn van_code() -> Option<u32> {
    let s = open_service("vgc", SERVICE_QUERY_STATUS)?;
    unsafe {
        let mut st: SERVICE_STATUS = std::mem::zeroed();
        let read = QueryServiceStatus(s.0, &mut st) != 0;
        let failed = st.dwCurrentState == SERVICE_STOPPED && st.dwWin32ExitCode != 0;
        (read && failed && (1..10_000).contains(&st.dwServiceSpecificExitCode)).then_some(st.dwServiceSpecificExitCode)
    }
}

fn running(name: &str) -> bool {
    service_state(name) == SERVICE_RUNNING
}

fn wait_for(max: Duration, f: impl Fn() -> bool) -> bool {
    let t = Instant::now();
    loop {
        if f() {
            return true;
        }
        if t.elapsed() > max {
            return false;
        }
        sleep(Duration::from_millis(250));
    }
}

fn set_start(name: &str, kind: u32) -> bool {
    let Some(s) = open_service(name, SERVICE_CHANGE_CONFIG) else { return false };
    unsafe {
        ChangeServiceConfigW(s.0, SERVICE_NO_CHANGE, kind, SERVICE_NO_CHANGE, null(), null(), null_mut(), null(), null(), null(), null()) != 0
    }
}

pub fn confirmation() -> Confirmation {
    match fs::read(STATE_FILE) {
        Ok(b) => match b.first() {
            Some(1) => Confirmation::Confirmed,
            Some(0) => Confirmation::Pending,
            Some(3) => Confirmation::CleanStop,
            _ => Confirmation::Unknown,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Confirmation::Absent,
        Err(_) => Confirmation::Unknown,
    }
}

fn boot_time() -> SystemTime {
    SystemTime::now() - Duration::from_millis(unsafe { GetTickCount64() })
}

fn seconds_between(from: SystemTime, to: SystemTime) -> i64 {
    match to.duration_since(from) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}

/// A failed driver load leaves a 722-byte log, a successful one exceeds 4000.
const FAILED_LOG_MAX: u64 = 1000;

/// The driver creates a log every time it loads. For each log of this boot:
/// seconds since boot and size, oldest first.
fn driver_loads() -> Vec<(i64, u64)> {
    let booted = boot_time();
    let mut v: Vec<_> = fs::read_dir(vanguard_dir().join("Logs")).into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().starts_with("vgk_"))
        .filter_map(|f| {
            let m = f.metadata().ok()?;
            Some((seconds_between(booted, m.created().ok()?), m.len()))
        })
        // A log from a previous boot says nothing about this one.
        .filter(|(s, _)| *s > -10)
        .collect();
    v.sort();
    v
}

fn processes() -> Vec<(u32, String)> {
    let mut list = Vec::new();
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return list;
        }
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(h, &mut p);
        while ok != 0 {
            let n = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            list.push((p.th32ProcessID, String::from_utf16_lossy(&p.szExeFile[..n]).to_lowercase()));
            ok = Process32NextW(h, &mut p);
        }
        CloseHandle(h);
    }
    list
}

pub fn game_open() -> bool {
    processes().iter().any(|(_, n)| GAMES.contains(&n.as_str()))
}

/// Closes the Riot client and games. Vanguard is left alone.
pub fn close_riot() -> bool {
    let to_close = || {
        processes().into_iter()
            .filter(|(_, n)| RIOT_CLIENT.contains(&n.as_str()) || GAMES.contains(&n.as_str()))
            .collect::<Vec<_>>()
    };
    for (pid, _) in to_close() {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                TerminateProcess(h, 0);
                CloseHandle(h);
            }
        }
    }
    wait_for(Duration::from_secs(8), || to_close().is_empty())
}

fn installs() -> Option<serde_json::Value> {
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let text = fs::read_to_string(Path::new(&base).join(r"Riot Games\RiotClientInstalls.json")).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub fn riot_client() -> Option<PathBuf> {
    let v = installs()?;
    ["rc_live", "rc_default"].iter()
        .filter_map(|k| v.get(k)?.as_str().map(PathBuf::from))
        .find(|p| p.is_file())
}

fn valorant_installed() -> bool {
    installs()
        .and_then(|v| Some(v.get("associated_client")?.as_object()?.keys().any(|k| k.to_lowercase().contains("valorant"))))
        .unwrap_or(false)
}

pub fn open_riot() -> Result<(), String> {
    let exe = riot_client().ok_or("Riot Client not found.")?;
    let mut c = Command::new(exe);
    if valorant_installed() {
        c.args(["--launch-product=valorant", "--launch-patchline=live"]);
    }
    c.spawn().map(|_| ()).map_err(|e| format!("The Riot Client did not open: {e}"))
}

fn windows_build() -> u32 {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").ok()
        .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber").ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn secure_boot() -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State").ok()
        .and_then(|k| k.get_value::<u32, _>("UEFISecureBootEnabled").ok()) == Some(1)
}

fn tpm2() -> bool {
    unsafe {
        let mut i: TPM_DEVICE_INFO = std::mem::zeroed();
        Tbsi_GetDeviceInfo(std::mem::size_of::<TPM_DEVICE_INFO>() as u32, &mut i as *mut _ as *mut _) == 0 && i.tpmVersion == 2
    }
}

pub fn read_facts() -> Facts {
    let dir = vanguard_dir();
    let vgk_running = running("vgk");
    let starts = driver_loads();
    Facts {
        files_present: dir.join("vgk.sys").is_file() && dir.join("vgc.exe").is_file(),
        vgk_start: service_start("vgk"),
        vgk_running,
        vgk_loaded_at_boot: starts.first().is_some_and(|(s, byte)| *s <= BOOT_MARGIN_S && *byte > FAILED_LOG_MAX),
        vgk_delay_s: starts.last().filter(|_| vgk_running).map(|(s, _)| *s),
        vgc_start: service_start("vgc"),
        vgc_running: running("vgc"),
        van_code: van_code(),
        confirmation: confirmation(),
        game_open: game_open(),
        windows_11: windows_build() >= 22000,
        secure_boot: secure_boot(),
        tpm2: tpm2(),
        riot_found: riot_client().is_some(),
    }
}

/// Runs without a window and takes no parameters. Changing the start type needs elevation.
pub fn repair_services() -> i32 {
    if service_start("vgk").is_none() || service_start("vgc").is_none() {
        return exit_code::MISSING;
    }
    if service_start("vgk") != Some(START_SYSTEM) && !set_start("vgk", START_SYSTEM) {
        return exit_code::CONFIG;
    }
    if service_start("vgc") != Some(START_AUTO) && !set_start("vgc", START_AUTO) {
        return exit_code::CONFIG;
    }
    let Some(s) = open_service("vgc", SERVICE_START | SERVICE_STOP) else { return exit_code::CONFIG };
    // Restart vgc from scratch: this also covers a hung service.
    if service_state("vgc") != SERVICE_STOPPED {
        unsafe {
            let mut st: SERVICE_STATUS = std::mem::zeroed();
            ControlService(s.0, SERVICE_CONTROL_STOP, &mut st);
        }
        wait_for(Duration::from_secs(10), || service_state("vgc") == SERVICE_STOPPED);
    }
    let driver_running = running("vgk");
    unsafe { StartServiceW(s.0, 0, null()) };
    let started = wait_for(Duration::from_secs(15), || running("vgc"));
    // With the driver stopped, vgc may exit right away: what matters is that it confirmed the state.
    let confirmed = wait_for(Duration::from_secs(10), || matches!(confirmation(), Confirmation::Confirmed | Confirmation::Absent));
    if driver_running && !started {
        exit_code::VGC_NOT_STARTING
    } else if !confirmed {
        exit_code::NOT_CONFIRMED
    } else {
        exit_code::OK
    }
}

/// Restarting `vgc` alone usually needs no administrator prompt: try that first.
pub fn repair() -> i32 {
    let configured = service_start("vgk") == Some(START_SYSTEM) && service_start("vgc") == Some(START_AUTO);
    if configured && repair_services() == exit_code::OK {
        return exit_code::OK;
    }
    repair_as_admin()
}

/// Relaunches this same program as administrator and waits for it.
fn repair_as_admin() -> i32 {
    run_as_admin("--repair")
}

fn run_as_admin(argument: &str) -> i32 {
    let Ok(exe) = std::env::current_exe() else { return exit_code::CONFIG };
    let (verb, file, arg) = (wide("runas"), wide(exe), wide(argument));
    unsafe {
        let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOCLOSEPROCESS;
        i.lpVerb = verb.as_ptr();
        i.lpFile = file.as_ptr();
        i.lpParameters = arg.as_ptr();
        i.nShow = SW_HIDE;
        if ShellExecuteExW(&mut i) == 0 {
            return if GetLastError() == ERROR_CANCELLED { exit_code::CANCELLED } else { exit_code::CONFIG };
        }
        WaitForSingleObject(i.hProcess, 60_000);
        let mut c = exit_code::CONFIG as u32;
        GetExitCodeProcess(i.hProcess, &mut c);
        CloseHandle(i.hProcess);
        c as i32
    }
}

fn command_with(arg: &str) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" {arg}", exe.display()))
}

/// Full restart: `/r` does not use Fast Startup. The app reopens by itself afterwards.
pub fn restart() -> Result<(), String> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUNONCE_KEY).map_err(|e| e.to_string())?;
    k.set_value(STARTUP_NAME, &command_with("--after-restart")?).map_err(|e| e.to_string())?;
    let s = Command::new("shutdown.exe")
        .args(["/r", "/t", "10", "/c", "MoliVan is restarting the PC so Vanguard can load."])
        .creation_flags(NO_WINDOW)
        .status().map_err(|e| e.to_string())?;
    if s.success() {
        Ok(())
    } else {
        let _ = k.delete_value(STARTUP_NAME);
        Err("Windows refused the restart.".into())
    }
}

pub fn check_enabled() -> bool {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN_KEY).ok()
        .and_then(|k| k.get_value::<String, _>(STARTUP_NAME).ok()).is_some()
}

pub fn set_check(enabled: bool) -> Result<(), String> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY).map_err(|e| e.to_string())?;
    if enabled {
        k.set_value(STARTUP_NAME, &command_with("--check")?).map_err(|e| e.to_string())
    } else if check_enabled() {
        k.delete_value(STARTUP_NAME).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

/// The network reset Riot suggests, plus the Windows clock. Runs elevated.
/// It takes effect after a restart.
pub fn reset_network() -> i32 {
    let run = |program: &str, args: &[&str]| {
        Command::new(program).args(args).creation_flags(NO_WINDOW).status().is_ok_and(|s| s.success())
    };
    run("ipconfig.exe", &["/flushdns"]);
    run("sc.exe", &["start", "w32time"]);
    run("w32tm.exe", &["/resync"]);
    // Windows often reports an error here even when the reset worked.
    run("netsh.exe", &["int", "ip", "reset"]);
    if run("netsh.exe", &["winsock", "reset"]) { exit_code::OK } else { exit_code::CONFIG }
}

pub fn reset_network_as_admin() -> i32 {
    run_as_admin("--reset-network")
}

/// Windows' own list of apps, where Riot Vanguard can be uninstalled.
pub fn open_apps_settings() -> Result<(), String> {
    Command::new("explorer.exe").arg("ms-settings:appsfeatures").spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Without WebView2 the window cannot be drawn: better to say so than to exit silently.
pub fn warn_webview2() {
    let text = "MoliVan needs Microsoft Edge WebView2, which is missing on this PC.\n\nDownload it from Microsoft, then reopen MoliVan:\nhttps://go.microsoft.com/fwlink/p/?LinkId=2124703";
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("MoliVan").as_ptr(), MB_ICONWARNING) };
}

/// What Valorant itself reports, read from its log after `since`.
pub fn game_result(since: SystemTime) -> String {
    let Ok(base) = std::env::var("LOCALAPPDATA") else { return "waiting".into() };
    let f = Path::new(&base).join(r"VALORANT\Saved\Logs\ShooterGame.log");
    let recent = fs::metadata(&f).and_then(|m| m.modified()).is_ok_and(|m| m > since);
    if !recent {
        return "waiting".into();
    }
    parse_log(&String::from_utf8_lossy(&fs::read(&f).unwrap_or_default()))
}

/// While playing: reads only the end of the log, to stay light on the disk.
pub fn game_health() -> String {
    const TAIL: u64 = 256 * 1024;
    let read_tail = || -> std::io::Result<String> {
        let base = std::env::var("LOCALAPPDATA").map_err(std::io::Error::other)?;
        let mut f = fs::File::open(Path::new(&base).join(r"VALORANT\Saved\Logs\ShooterGame.log"))?;
        let len = f.metadata()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(TAIL)))?;
        let mut b = Vec::new();
        f.read_to_end(&mut b)?;
        Ok(String::from_utf8_lossy(&b).into_owned())
    };
    let result = parse_log(&read_tail().unwrap_or_default());
    if result.starts_with("fault:") {
        result
    } else if game_open() {
        "playing".into()
    } else {
        "closed".into()
    }
}

fn parse_log(text: &str) -> String {
    const FAULT: &str = "Marking Platform Faulted for Reason: ";
    if let Some(p) = text.rfind(FAULT) {
        let reason: String = text[p + FAULT.len()..].chars().take_while(|c| c.is_alphanumeric()).collect();
        return format!("fault:{reason}");
    }
    if text.contains("Initialized: VanguardManager") { "started".into() } else { "waiting".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_game_log() {
        assert_eq!(parse_log("x"), "waiting");
        let ok = "LogPlatformInitializerV2: Initialized: VanguardManager in 0.004s\n";
        assert_eq!(parse_log(ok), "started");
        let ko = format!("{ok}LogAresClientEvents: Error: Marking Platform Faulted for Reason: VanguardNeedsReboot\r\nend");
        assert_eq!(parse_log(&ko), "fault:VanguardNeedsReboot");
    }

    #[test]
    fn seconds_can_be_negative() {
        let t = SystemTime::now();
        assert_eq!(seconds_between(t, t + Duration::from_secs(7)), 7);
        assert_eq!(seconds_between(t + Duration::from_secs(7), t), -7);
    }

    // Read-only, on the real PC.
    #[test]
    #[ignore = "reads this PC: cargo test -- --ignored --nocapture"]
    fn facts_of_this_pc() {
        let f = read_facts();
        println!("{f:#?}\n{:?}", crate::diagnosis::diagnose(&f));
    }
}
