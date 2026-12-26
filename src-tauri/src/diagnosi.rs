//! Decide cosa fare partendo dai fatti letti dal PC. Nessun accesso a Windows:
//! così ogni combinazione si può provare nei test.

use serde::Serialize;

/// Tipi di avvio di un servizio, come nel registro di Windows.
pub const AVVIO_SISTEMA: u32 = 1;
pub const AVVIO_AUTOMATICO: u32 = 2;
pub const AVVIO_MANUALE: u32 = 3;

/// Il driver deve partire entro questo tempo dall'accensione, altrimenti
/// Valorant lo rifiuta con VAN 57.
pub const MARGINE_AVVIO_S: i64 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Conferma {
    Confermato,
    InAttesa,
    SpentoBene,
    Assente,
    Sconosciuto,
}

#[derive(Clone, Debug, Serialize)]
pub struct Fatti {
    pub file_presenti: bool,
    /// `None` se il servizio non esiste più.
    pub vgk_avvio: Option<u32>,
    pub vgk_attivo: bool,
    /// Il driver era partito bene all'accensione, anche se ora è fermo.
    pub vgk_partito_al_boot: bool,
    /// Secondi tra l'accensione e la partenza del driver, se si riesce a saperlo.
    pub vgk_ritardo_s: Option<i64>,
    pub vgc_avvio: Option<u32>,
    pub vgc_attivo: bool,
    pub conferma: Conferma,
    pub gioco_aperto: bool,
    pub windows_11: bool,
    pub secure_boot: bool,
    pub tpm2: bool,
    pub riot_trovato: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Esito {
    /// Si può giocare.
    Pronto,
    /// Si può giocare, ma qualcosa romperebbe una prossima accensione.
    Avviso,
    /// FIX risolve in questa sessione.
    Riparabile,
    /// Serve un riavvio: Vanguard non era attivo dall'accensione.
    Riavvio,
    /// Vanguard manca o è rotto: lo reinstalla Riot.
    Mancante,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Motivo {
    TuttoOk,
    PartenzaNonVerificata,
    VgcManuale,
    VgkSpentoProssimaVolta,
    VgcDisattivato,
    VgkDisattivato,
    VgkFallito,
    /// Partito all'accensione, poi chiuso da qualcuno.
    VgkChiuso,
    VgkInRitardo,
    NonInstallato,
    RequisitiWindows11,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Diagnosi {
    pub esito: Esito,
    pub motivo: Motivo,
}

pub fn diagnosi(f: &Fatti) -> Diagnosi {
    let d = |esito, motivo| Diagnosi { esito, motivo };
    let (Some(vgk), Some(vgc)) = (f.vgk_avvio, f.vgc_avvio) else {
        return d(Esito::Mancante, Motivo::NonInstallato);
    };
    if !f.file_presenti {
        return d(Esito::Mancante, Motivo::NonInstallato);
    }

    // Prima il driver: se non c'era dall'accensione, il resto non basta.
    if !f.vgk_attivo {
        let motivo = if f.vgk_partito_al_boot {
            Motivo::VgkChiuso
        } else if vgk == AVVIO_SISTEMA {
            Motivo::VgkFallito
        } else {
            Motivo::VgkDisattivato
        };
        return d(Esito::Riavvio, motivo);
    }
    if f.vgk_ritardo_s.is_some_and(|s| s > MARGINE_AVVIO_S) {
        return d(Esito::Riavvio, Motivo::VgkInRitardo);
    }

    // vgc su Manuale va bene per giocare: lo avvia Riot.
    if vgc != AVVIO_AUTOMATICO && vgc != AVVIO_MANUALE {
        return d(Esito::Riparabile, Motivo::VgcDisattivato);
    }
    if f.windows_11 && !(f.secure_boot && f.tpm2) {
        return d(Esito::Avviso, Motivo::RequisitiWindows11);
    }
    if vgk != AVVIO_SISTEMA {
        return d(Esito::Avviso, Motivo::VgkSpentoProssimaVolta);
    }
    if vgc == AVVIO_MANUALE {
        return d(Esito::Avviso, Motivo::VgcManuale);
    }
    if f.vgk_ritardo_s.is_none() {
        return d(Esito::Avviso, Motivo::PartenzaNonVerificata);
    }
    d(Esito::Pronto, Motivo::TuttoOk)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sano() -> Fatti {
        Fatti {
            file_presenti: true,
            vgk_avvio: Some(AVVIO_SISTEMA),
            vgk_attivo: true,
            vgk_partito_al_boot: true,
            vgk_ritardo_s: Some(7),
            vgc_avvio: Some(AVVIO_AUTOMATICO),
            vgc_attivo: true,
            conferma: Conferma::Confermato,
            gioco_aperto: false,
            windows_11: false,
            secure_boot: true,
            tpm2: true,
            riot_trovato: true,
        }
    }

    fn atteso(f: Fatti, esito: Esito, motivo: Motivo) {
        assert_eq!(diagnosi(&f), Diagnosi { esito, motivo }, "{f:?}");
    }

    // I casi visti davvero sul PC il 26/12/2026.
    #[test]
    fn casi_reali() {
        atteso(sano(), Esito::Pronto, Motivo::TuttoOk);
        atteso(Fatti { vgk_attivo: false, vgk_partito_al_boot: false, vgc_avvio: Some(3), vgc_attivo: false, ..sano() }, Esito::Riavvio, Motivo::VgkFallito);
        // Driver chiuso a metà sessione.
        atteso(Fatti { vgk_attivo: false, vgc_attivo: false, ..sano() }, Esito::Riavvio, Motivo::VgkChiuso);
        // Driver ricaricato 36 minuti dopo: Riot sblocca Gioca, il gioco dà VAN 57.
        atteso(Fatti { vgk_ritardo_s: Some(36 * 60), ..sano() }, Esito::Riavvio, Motivo::VgkInRitardo);
        // vgc disattivato: riparato senza riavvio.
        atteso(Fatti { vgc_avvio: Some(4), vgc_attivo: false, ..sano() }, Esito::Riparabile, Motivo::VgcDisattivato);
        // vgc manuale e vgk disattivato ma caricato: Valorant è partito.
        atteso(Fatti { vgc_avvio: Some(3), vgc_attivo: false, vgk_avvio: Some(4), ..sano() }, Esito::Avviso, Motivo::VgkSpentoProssimaVolta);
    }

    #[test]
    fn altri_casi() {
        atteso(Fatti { vgc_avvio: Some(3), ..sano() }, Esito::Avviso, Motivo::VgcManuale);
        atteso(Fatti { vgk_attivo: false, vgk_partito_al_boot: false, vgk_avvio: Some(4), ..sano() }, Esito::Riavvio, Motivo::VgkDisattivato);
        atteso(Fatti { vgk_ritardo_s: None, ..sano() }, Esito::Avviso, Motivo::PartenzaNonVerificata);
        atteso(Fatti { vgk_avvio: None, ..sano() }, Esito::Mancante, Motivo::NonInstallato);
        atteso(Fatti { vgc_avvio: None, ..sano() }, Esito::Mancante, Motivo::NonInstallato);
        atteso(Fatti { file_presenti: false, ..sano() }, Esito::Mancante, Motivo::NonInstallato);
        atteso(Fatti { windows_11: true, secure_boot: false, ..sano() }, Esito::Avviso, Motivo::RequisitiWindows11);
        atteso(Fatti { windows_11: false, secure_boot: false, tpm2: false, ..sano() }, Esito::Pronto, Motivo::TuttoOk);
    }

    // Tutte le combinazioni: mai "puoi giocare" quando il gioco darebbe errore.
    #[test]
    fn nessun_falso_via_libera() {
        let avvii = [None, Some(0), Some(1), Some(2), Some(3), Some(4)];
        let ritardi = [None, Some(-3), Some(0), Some(120), Some(121), Some(99_999)];
        let mut provate = 0;
        for vgk_avvio in avvii {
            for vgc_avvio in avvii {
                for vgk_ritardo_s in ritardi {
                    for bit in 0u32..128 {
                        let b = |n: u32| bit >> n & 1 == 1;
                        let f = Fatti {
                            file_presenti: b(0), vgk_avvio, vgk_attivo: b(1), vgk_ritardo_s, vgc_avvio,
                            vgc_attivo: b(2), gioco_aperto: b(3), windows_11: b(4), secure_boot: b(5), tpm2: b(6),
                            ..sano()
                        };
                        let r = diagnosi(&f);
                        let giocabile = f.file_presenti && f.vgk_attivo && vgk_avvio.is_some()
                            && matches!(vgc_avvio, Some(2 | 3)) && !matches!(vgk_ritardo_s, Some(s) if s > 120);
                        assert_eq!(matches!(r.esito, Esito::Pronto | Esito::Avviso), giocabile, "{f:?} -> {r:?}");
                        // Riavvio chiesto solo se il driver non era attivo dall'accensione.
                        if r.esito == Esito::Riavvio {
                            assert!(!f.vgk_attivo || matches!(vgk_ritardo_s, Some(s) if s > 120), "{f:?}");
                        }
                        provate += 1;
                    }
                }
            }
        }
        assert_eq!(provate, 6 * 6 * 6 * 128);
    }
}
