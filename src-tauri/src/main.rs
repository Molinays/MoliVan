#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod diagnosis;
mod network;
mod system;

use diagnosis::{diagnose, Diagnosis, Outcome, Facts};
use serde::Serialize;
use system::exit_code;
use std::time::{Duration, Instant, UNIX_EPOCH};
use tauri::Manager;

#[derive(Serialize)]
struct Status {
    facts: Facts,
    diagnosis: Diagnosis,
    check: bool,
    after_restart: bool,
}

fn has_arg(a: &str) -> bool {
    std::env::args().skip(1).any(|x| x == a)
}

#[tauri::command(async)]
fn status() -> Status {
    let facts = system::read_facts();
    Status { diagnosis: diagnose(&facts), facts, check: system::check_enabled(), after_restart: has_arg("--after-restart") }
}

/// Closes Riot, repairs the services and reads the state again. Opens nothing.
#[tauri::command(async)]
fn repair() -> Result<Status, String> {
    if !system::close_riot() {
        return Err("Riot could not be closed. Close it yourself and try again.".into());
    }
    match system::repair() {
        exit_code::OK => Ok(status()),
        exit_code::CANCELLED => Err("Vanguard can't be repaired without administrator permission.".into()),
        exit_code::MISSING => Err("The Vanguard services no longer exist. Open Riot: it reinstalls them.".into()),
        exit_code::VGC_NOT_STARTING => Err("The Vanguard service doesn't start. Reinstall Vanguard.".into()),
        exit_code::NOT_CONFIRMED => Err("Vanguard did not confirm its state. Wait 3 minutes and try again, without restarting.".into()),
        c => Err(format!("Windows refused the change to the services (code {c}).")),
    }
}

#[tauri::command(async)]
fn open_riot() -> Result<(), String> {
    system::open_riot()
}

#[tauri::command(async)]
fn restart() -> Result<(), String> {
    system::restart()
}

#[tauri::command(async)]
fn set_check(enabled: bool) -> Result<bool, String> {
    system::set_check(enabled)?;
    Ok(system::check_enabled())
}

#[tauri::command(async)]
fn game_result(since_ms: u64) -> String {
    system::game_result(UNIX_EPOCH + Duration::from_millis(since_ms))
}

#[tauri::command(async)]
fn game_health() -> String {
    system::game_health()
}

#[tauri::command(async)]
fn test_connection() -> network::Report {
    network::test()
}

#[tauri::command(async)]
fn reset_network() -> Result<(), String> {
    match system::reset_network_as_admin() {
        exit_code::OK => Ok(()),
        exit_code::CANCELLED => Err("The network can't be reset without administrator permission.".into()),
        c => Err(format!("Windows refused the network reset (code {c}).")),
    }
}

#[tauri::command(async)]
fn open_apps_settings() -> Result<(), String> {
    system::open_apps_settings()
}

/// At boot: nothing is shown when Vanguard is fine.
fn silent_check_ok() -> bool {
    let t = Instant::now();
    loop {
        let e = diagnose(&system::read_facts()).outcome;
        if matches!(e, Outcome::Ready | Outcome::Warning) {
            return true;
        }
        if t.elapsed() > Duration::from_secs(60) {
            return false;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn main() {
    if has_arg("--repair") {
        std::process::exit(system::repair_services());
    }
    if has_arg("--reset-network") {
        std::process::exit(system::reset_network());
    }
    if has_arg("--check") && silent_check_ok() {
        return;
    }
    if tauri::webview_version().is_err() {
        return system::warn_webview2();
    }
    tauri::Builder::default()
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                w.show()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![status, repair, open_riot, restart, set_check, game_result, game_health, open_apps_settings, test_connection, reset_network])
        .run(tauri::generate_context!())
        .expect("MoliVan failed to start");
}
