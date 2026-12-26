#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod diagnosi;
mod sistema;

use diagnosi::{diagnosi, Diagnosi, Esito, Fatti};
use serde::Serialize;
use sistema::codice;
use std::time::{Duration, Instant, UNIX_EPOCH};
use tauri::Manager;

#[derive(Serialize)]
struct Stato {
    fatti: Fatti,
    diagnosi: Diagnosi,
    controllo: bool,
    dopo_riavvio: bool,
}

fn ha_argomento(a: &str) -> bool {
    std::env::args().skip(1).any(|x| x == a)
}

#[tauri::command(async)]
fn stato() -> Stato {
    let fatti = sistema::leggi();
    Stato { diagnosi: diagnosi(&fatti), fatti, controllo: sistema::controllo_attivo(), dopo_riavvio: ha_argomento("--dopo-riavvio") }
}

/// Chiude Riot, ripara i servizi e rilegge lo stato. Non apre niente.
#[tauri::command(async)]
fn ripara() -> Result<Stato, String> {
    if !sistema::chiudi_riot() {
        return Err("Non riesco a chiudere Riot. Chiudilo a mano e riprova.".into());
    }
    match sistema::ripara_come_admin() {
        codice::OK => Ok(stato()),
        codice::ANNULLATO => Err("Senza il permesso di amministratore non posso riparare Vanguard.".into()),
        codice::MANCANTE => Err("I servizi di Vanguard non esistono più. Apri Riot: lo reinstalla da solo.".into()),
        codice::VGC_NON_PARTE => Err("Il servizio di Vanguard non parte. Va reinstallato.".into()),
        codice::NON_CONFERMATO => Err("Vanguard non ha confermato lo stato. Aspetta 3 minuti e riprova, senza riavviare.".into()),
        c => Err(format!("Windows ha rifiutato la modifica ai servizi (codice {c}).")),
    }
}

#[tauri::command(async)]
fn apri_riot() -> Result<(), String> {
    sistema::apri_riot()
}

#[tauri::command(async)]
fn riavvia() -> Result<(), String> {
    sistema::riavvia()
}

#[tauri::command(async)]
fn imposta_controllo(attivo: bool) -> Result<bool, String> {
    sistema::imposta_controllo(attivo)?;
    Ok(sistema::controllo_attivo())
}

#[tauri::command(async)]
fn esito_gioco(dal_ms: u64) -> String {
    sistema::esito_gioco(UNIX_EPOCH + Duration::from_millis(dal_ms))
}

/// All'accensione: se Vanguard è a posto non si vede niente.
fn controllo_silenzioso_ok() -> bool {
    let t = Instant::now();
    loop {
        let e = diagnosi(&sistema::leggi()).esito;
        if matches!(e, Esito::Pronto | Esito::Avviso) {
            return true;
        }
        if t.elapsed() > Duration::from_secs(60) {
            return false;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn main() {
    if ha_argomento("--ripara") {
        std::process::exit(sistema::ripara_servizi());
    }
    if ha_argomento("--controllo") && controllo_silenzioso_ok() {
        return;
    }
    if tauri::webview_version().is_err() {
        return sistema::avviso_webview2();
    }
    tauri::Builder::default()
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                w.show()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![stato, ripara, apri_riot, riavvia, imposta_controllo, esito_gioco])
        .run(tauri::generate_context!())
        .expect("MoliVan non si avvia");
}
