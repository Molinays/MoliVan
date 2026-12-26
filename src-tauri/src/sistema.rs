//! Lettura dello stato di Windows e riparazione dei servizi di Vanguard.
//! Non tocca mai i file di Vanguard: cambia solo l'avvio dei suoi servizi e li fa partire.

use crate::diagnosi::{Conferma, Fatti, AVVIO_AUTOMATICO, AVVIO_SISTEMA, MARGINE_AVVIO_S};
use std::ffi::OsStr;
use std::fs;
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

const FILE_STATO: &str = r"C:\Windows\vgkbootstatus.dat";
const CHIAVE_RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const CHIAVE_RUNONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
const NOME_AVVIO: &str = "MoliVan";
const SENZA_FINESTRA: u32 = 0x0800_0000;

const GIOCHI: [&str; 4] = ["valorant.exe", "valorant-win64-shipping.exe", "league of legends.exe", "leagueclient.exe"];
const CLIENT_RIOT: [&str; 6] = [
    "riotclientservices.exe", "riot client.exe", "riotclientux.exe",
    "riotclientuxrender.exe", "riotclientcrashhandler.exe", "leagueclientux.exe",
];

/// Codici d'uscita del processo con permessi di amministratore.
pub mod codice {
    pub const OK: i32 = 0;
    pub const MANCANTE: i32 = 10;
    pub const CONFIGURAZIONE: i32 = 11;
    pub const VGC_NON_PARTE: i32 = 12;
    pub const NON_CONFERMATO: i32 = 13;
    pub const ANNULLATO: i32 = 1223;
}

fn largo(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

fn chiave_servizio(nome: &str) -> Option<RegKey> {
    RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"SYSTEM\CurrentControlSet\Services\{nome}")).ok()
}

fn avvio_servizio(nome: &str) -> Option<u32> {
    chiave_servizio(nome)?.get_value("Start").ok()
}

/// Cartella di Vanguard, ricavata dal servizio e non da un percorso fisso.
fn cartella_vanguard() -> PathBuf {
    chiave_servizio("vgc")
        .and_then(|k| k.get_value::<String, _>("ImagePath").ok())
        .and_then(|p| Path::new(p.trim_matches('"')).parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\Riot Vanguard"))
}

struct Servizio(SC_HANDLE);
impl Drop for Servizio {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

fn apri_servizio(nome: &str, accesso: u32) -> Option<Servizio> {
    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return None;
        }
        let scm = Servizio(scm);
        let s = OpenServiceW(scm.0, largo(nome).as_ptr(), accesso);
        (!s.is_null()).then_some(Servizio(s))
    }
}

fn stato_servizio(nome: &str) -> u32 {
    let Some(s) = apri_servizio(nome, SERVICE_QUERY_STATUS) else { return 0 };
    unsafe {
        let mut st: SERVICE_STATUS = std::mem::zeroed();
        if QueryServiceStatus(s.0, &mut st) == 0 { 0 } else { st.dwCurrentState }
    }
}

fn attivo(nome: &str) -> bool {
    stato_servizio(nome) == SERVICE_RUNNING
}

fn attendi(max: Duration, f: impl Fn() -> bool) -> bool {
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

fn imposta_avvio(nome: &str, tipo: u32) -> bool {
    let Some(s) = apri_servizio(nome, SERVICE_CHANGE_CONFIG) else { return false };
    unsafe {
        ChangeServiceConfigW(s.0, SERVICE_NO_CHANGE, tipo, SERVICE_NO_CHANGE, null(), null(), null_mut(), null(), null(), null(), null()) != 0
    }
}

pub fn conferma() -> Conferma {
    match fs::read(FILE_STATO) {
        Ok(b) => match b.first() {
            Some(1) => Conferma::Confermato,
            Some(0) => Conferma::InAttesa,
            Some(3) => Conferma::SpentoBene,
            _ => Conferma::Sconosciuto,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Conferma::Assente,
        Err(_) => Conferma::Sconosciuto,
    }
}

fn accensione() -> SystemTime {
    SystemTime::now() - Duration::from_millis(unsafe { GetTickCount64() })
}

fn secondi_tra(da: SystemTime, a: SystemTime) -> i64 {
    match a.duration_since(da) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}

/// Un avvio fallito del driver lascia un log di 722 byte, uno riuscito supera i 4000.
const LOG_FALLITO_MAX: u64 = 1000;

/// Il driver crea un log ogni volta che parte. Per ogni log di questa accensione:
/// secondi dall'accensione e dimensione, dal più vecchio.
fn avvii_driver() -> Vec<(i64, u64)> {
    let acceso = accensione();
    let mut v: Vec<_> = fs::read_dir(cartella_vanguard().join("Logs")).into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().starts_with("vgk_"))
        .filter_map(|f| {
            let m = f.metadata().ok()?;
            Some((secondi_tra(acceso, m.created().ok()?), m.len()))
        })
        // Un log di un'accensione precedente non dice niente su questa.
        .filter(|(s, _)| *s > -10)
        .collect();
    v.sort();
    v
}

fn processi() -> Vec<(u32, String)> {
    let mut lista = Vec::new();
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return lista;
        }
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(h, &mut p);
        while ok != 0 {
            let n = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            lista.push((p.th32ProcessID, String::from_utf16_lossy(&p.szExeFile[..n]).to_lowercase()));
            ok = Process32NextW(h, &mut p);
        }
        CloseHandle(h);
    }
    lista
}

pub fn gioco_aperto() -> bool {
    processi().iter().any(|(_, n)| GIOCHI.contains(&n.as_str()))
}

/// Chiude client e giochi Riot. Vanguard non viene toccato.
pub fn chiudi_riot() -> bool {
    let da_chiudere = || {
        processi().into_iter()
            .filter(|(_, n)| CLIENT_RIOT.contains(&n.as_str()) || GIOCHI.contains(&n.as_str()))
            .collect::<Vec<_>>()
    };
    for (pid, _) in da_chiudere() {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                TerminateProcess(h, 0);
                CloseHandle(h);
            }
        }
    }
    attendi(Duration::from_secs(8), || da_chiudere().is_empty())
}

fn installazioni() -> Option<serde_json::Value> {
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let testo = fs::read_to_string(Path::new(&base).join(r"Riot Games\RiotClientInstalls.json")).ok()?;
    serde_json::from_str(testo.trim_start_matches('\u{feff}')).ok()
}

pub fn client_riot() -> Option<PathBuf> {
    let v = installazioni()?;
    ["rc_live", "rc_default"].iter()
        .filter_map(|k| v.get(k)?.as_str().map(PathBuf::from))
        .find(|p| p.is_file())
}

fn valorant_installato() -> bool {
    installazioni()
        .and_then(|v| Some(v.get("associated_client")?.as_object()?.keys().any(|k| k.to_lowercase().contains("valorant"))))
        .unwrap_or(false)
}

pub fn apri_riot() -> Result<(), String> {
    let exe = client_riot().ok_or("Client Riot non trovato.")?;
    let mut c = Command::new(exe);
    if valorant_installato() {
        c.args(["--launch-product=valorant", "--launch-patchline=live"]);
    }
    c.spawn().map(|_| ()).map_err(|e| format!("Il client Riot non si apre: {e}"))
}

fn build_windows() -> u32 {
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

pub fn leggi() -> Fatti {
    let dir = cartella_vanguard();
    let vgk_attivo = attivo("vgk");
    let avvii = avvii_driver();
    Fatti {
        file_presenti: dir.join("vgk.sys").is_file() && dir.join("vgc.exe").is_file(),
        vgk_avvio: avvio_servizio("vgk"),
        vgk_attivo,
        vgk_partito_al_boot: avvii.first().is_some_and(|(s, byte)| *s <= MARGINE_AVVIO_S && *byte > LOG_FALLITO_MAX),
        vgk_ritardo_s: avvii.last().filter(|_| vgk_attivo).map(|(s, _)| *s),
        vgc_avvio: avvio_servizio("vgc"),
        vgc_attivo: attivo("vgc"),
        conferma: conferma(),
        gioco_aperto: gioco_aperto(),
        windows_11: build_windows() >= 22000,
        secure_boot: secure_boot(),
        tpm2: tpm2(),
        riot_trovato: client_riot().is_some(),
    }
}

/// Gira con permessi di amministratore, senza finestra. Non riceve parametri.
pub fn ripara_servizi() -> i32 {
    if avvio_servizio("vgk").is_none() || avvio_servizio("vgc").is_none() {
        return codice::MANCANTE;
    }
    if avvio_servizio("vgk") != Some(AVVIO_SISTEMA) && !imposta_avvio("vgk", AVVIO_SISTEMA) {
        return codice::CONFIGURAZIONE;
    }
    if avvio_servizio("vgc") != Some(AVVIO_AUTOMATICO) && !imposta_avvio("vgc", AVVIO_AUTOMATICO) {
        return codice::CONFIGURAZIONE;
    }
    let Some(s) = apri_servizio("vgc", SERVICE_START | SERVICE_STOP) else { return codice::CONFIGURAZIONE };
    // vgc riparte da capo: copre anche il caso in cui sia bloccato.
    if stato_servizio("vgc") != SERVICE_STOPPED {
        unsafe {
            let mut st: SERVICE_STATUS = std::mem::zeroed();
            ControlService(s.0, SERVICE_CONTROL_STOP, &mut st);
        }
        attendi(Duration::from_secs(10), || stato_servizio("vgc") == SERVICE_STOPPED);
    }
    let driver_attivo = attivo("vgk");
    unsafe { StartServiceW(s.0, 0, null()) };
    let partito = attendi(Duration::from_secs(15), || attivo("vgc"));
    // Con il driver fermo vgc può chiudersi subito: conta che abbia confermato lo stato.
    let confermato = attendi(Duration::from_secs(10), || matches!(conferma(), Conferma::Confermato | Conferma::Assente));
    if driver_attivo && !partito {
        codice::VGC_NON_PARTE
    } else if !confermato {
        codice::NON_CONFERMATO
    } else {
        codice::OK
    }
}

/// Rilancia questo stesso programma come amministratore e aspetta che finisca.
pub fn ripara_come_admin() -> i32 {
    let Ok(exe) = std::env::current_exe() else { return codice::CONFIGURAZIONE };
    let (verbo, file, arg) = (largo("runas"), largo(exe), largo("--ripara"));
    unsafe {
        let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOCLOSEPROCESS;
        i.lpVerb = verbo.as_ptr();
        i.lpFile = file.as_ptr();
        i.lpParameters = arg.as_ptr();
        i.nShow = SW_HIDE;
        if ShellExecuteExW(&mut i) == 0 {
            return if GetLastError() == ERROR_CANCELLED { codice::ANNULLATO } else { codice::CONFIGURAZIONE };
        }
        WaitForSingleObject(i.hProcess, 60_000);
        let mut c = codice::CONFIGURAZIONE as u32;
        GetExitCodeProcess(i.hProcess, &mut c);
        CloseHandle(i.hProcess);
        c as i32
    }
}

fn comando_con(arg: &str) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" {arg}", exe.display()))
}

/// Riavvio completo: `/r` non usa l'avvio rapido. Al rientro l'app si riapre da sola.
pub fn riavvia() -> Result<(), String> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(CHIAVE_RUNONCE).map_err(|e| e.to_string())?;
    k.set_value(NOME_AVVIO, &comando_con("--dopo-riavvio")?).map_err(|e| e.to_string())?;
    let s = Command::new("shutdown.exe")
        .args(["/r", "/t", "10", "/c", "MoliVan riavvia il PC per far ripartire Vanguard."])
        .creation_flags(SENZA_FINESTRA)
        .status().map_err(|e| e.to_string())?;
    if s.success() {
        Ok(())
    } else {
        let _ = k.delete_value(NOME_AVVIO);
        Err("Windows non ha accettato il riavvio.".into())
    }
}

pub fn controllo_attivo() -> bool {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(CHIAVE_RUN).ok()
        .and_then(|k| k.get_value::<String, _>(NOME_AVVIO).ok()).is_some()
}

pub fn imposta_controllo(attivo: bool) -> Result<(), String> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(CHIAVE_RUN).map_err(|e| e.to_string())?;
    if attivo {
        k.set_value(NOME_AVVIO, &comando_con("--controllo")?).map_err(|e| e.to_string())
    } else if controllo_attivo() {
        k.delete_value(NOME_AVVIO).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

/// Senza WebView2 la finestra non si può disegnare: meglio dirlo che chiudersi in silenzio.
pub fn avviso_webview2() {
    let testo = "MoliVan ha bisogno di Microsoft Edge WebView2, che su questo PC manca.\n\nScaricalo da Microsoft, poi riapri MoliVan:\nhttps://go.microsoft.com/fwlink/p/?LinkId=2124703";
    unsafe { MessageBoxW(null_mut(), largo(testo).as_ptr(), largo("MoliVan").as_ptr(), MB_ICONWARNING) };
}

/// Cosa dice Valorant stesso, letto dal suo log dopo `dal`.
pub fn esito_gioco(dal: SystemTime) -> String {
    let Ok(base) = std::env::var("LOCALAPPDATA") else { return "attesa".into() };
    let f = Path::new(&base).join(r"VALORANT\Saved\Logs\ShooterGame.log");
    let recente = fs::metadata(&f).and_then(|m| m.modified()).is_ok_and(|m| m > dal);
    if !recente {
        return "attesa".into();
    }
    let testo = String::from_utf8_lossy(&fs::read(&f).unwrap_or_default()).into_owned();
    valuta_log(&testo)
}

fn valuta_log(testo: &str) -> String {
    const GUASTO: &str = "Marking Platform Faulted for Reason: ";
    if let Some(p) = testo.rfind(GUASTO) {
        let motivo: String = testo[p + GUASTO.len()..].chars().take_while(|c| c.is_alphanumeric()).collect();
        return format!("guasto:{motivo}");
    }
    if testo.contains("Initialized: VanguardManager") { "avviato".into() } else { "attesa".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legge_il_log_del_gioco() {
        assert_eq!(valuta_log("x"), "attesa");
        let ok = "LogPlatformInitializerV2: Initialized: VanguardManager in 0.004s\n";
        assert_eq!(valuta_log(ok), "avviato");
        let ko = format!("{ok}LogAresClientEvents: Error: Marking Platform Faulted for Reason: VanguardNeedsReboot\r\nfine");
        assert_eq!(valuta_log(&ko), "guasto:VanguardNeedsReboot");
    }

    #[test]
    fn secondi_anche_negativi() {
        let t = SystemTime::now();
        assert_eq!(secondi_tra(t, t + Duration::from_secs(7)), 7);
        assert_eq!(secondi_tra(t + Duration::from_secs(7), t), -7);
    }

    // Sola lettura, sul PC vero.
    #[test]
    #[ignore = "legge il PC: cargo test -- --ignored --nocapture"]
    fn fatti_di_questo_pc() {
        let f = leggi();
        println!("{f:#?}\n{:?}", crate::diagnosi::diagnosi(&f));
    }
}
