//! Decides what to do from the facts read on the PC. No access to Windows here,
//! so every combination can be tested.

use serde::Serialize;

/// Service start types, as stored in the Windows registry.
pub const START_SYSTEM: u32 = 1;
pub const START_AUTO: u32 = 2;
pub const START_MANUAL: u32 = 3;

/// The driver must load within this time from boot, otherwise
/// Valorant rejects it with VAN 57.
pub const BOOT_MARGIN_S: i64 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confirmation {
    Confirmed,
    Pending,
    CleanStop,
    Absent,
    Unknown,
}

#[derive(Clone, Debug, Serialize)]
pub struct Facts {
    pub files_present: bool,
    /// `None` if the service no longer exists.
    pub vgk_start: Option<u32>,
    pub vgk_running: bool,
    /// The driver loaded correctly at boot, even if it is stopped now.
    pub vgk_loaded_at_boot: bool,
    /// Seconds between boot and the driver loading, when known.
    pub vgk_delay_s: Option<i64>,
    pub vgc_start: Option<u32>,
    pub vgc_running: bool,
    /// VAN code left by `vgc` when it stopped with an error, such as 59.
    pub van_code: Option<u32>,
    pub confirmation: Confirmation,
    pub game_open: bool,
    pub windows_11: bool,
    pub secure_boot: bool,
    pub tpm2: bool,
    pub riot_found: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Playable.
    Ready,
    /// Playable, but something would break a future boot.
    Warning,
    /// FIX solves it in this session.
    Repairable,
    /// A restart is needed: Vanguard was not running since boot.
    NeedsRestart,
    /// Vanguard is missing or broken: Riot reinstalls it.
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    AllGood,
    LoadTimeUnknown,
    VgcManual,
    VgkOffNextBoot,
    VgcDisabled,
    /// `vgc` stopped with a VAN error while the driver was fine.
    VanguardError,
    VgkDisabled,
    VgkFailed,
    /// Loaded at boot, then closed by someone.
    VgkClosed,
    VgkLate,
    NotInstalled,
    Windows11Requirements,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Diagnosis {
    pub outcome: Outcome,
    pub reason: Reason,
}

pub fn diagnose(f: &Facts) -> Diagnosis {
    let d = |outcome, reason| Diagnosis { outcome, reason };
    let (Some(vgk), Some(vgc)) = (f.vgk_start, f.vgc_start) else {
        return d(Outcome::Missing, Reason::NotInstalled);
    };
    if !f.files_present {
        return d(Outcome::Missing, Reason::NotInstalled);
    }

    // Driver first: if it was not there since boot, nothing else is enough.
    if !f.vgk_running {
        let reason = if f.vgk_loaded_at_boot {
            Reason::VgkClosed
        } else if vgk == START_SYSTEM {
            Reason::VgkFailed
        } else {
            Reason::VgkDisabled
        };
        return d(Outcome::NeedsRestart, reason);
    }
    if f.vgk_delay_s.is_some_and(|s| s > BOOT_MARGIN_S) {
        return d(Outcome::NeedsRestart, Reason::VgkLate);
    }

    // vgc on Manual is fine for playing: Riot starts it.
    if vgc != START_AUTO && vgc != START_MANUAL {
        return d(Outcome::Repairable, Reason::VgcDisabled);
    }
    if f.van_code.is_some() && !f.vgc_running {
        return d(Outcome::Repairable, Reason::VanguardError);
    }
    if f.windows_11 && !(f.secure_boot && f.tpm2) {
        return d(Outcome::Warning, Reason::Windows11Requirements);
    }
    if vgk != START_SYSTEM {
        return d(Outcome::Warning, Reason::VgkOffNextBoot);
    }
    if vgc == START_MANUAL {
        return d(Outcome::Warning, Reason::VgcManual);
    }
    if f.vgk_delay_s.is_none() {
        return d(Outcome::Warning, Reason::LoadTimeUnknown);
    }
    d(Outcome::Ready, Reason::AllGood)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy() -> Facts {
        Facts {
            files_present: true,
            vgk_start: Some(START_SYSTEM),
            vgk_running: true,
            vgk_loaded_at_boot: true,
            vgk_delay_s: Some(7),
            vgc_start: Some(START_AUTO),
            vgc_running: true,
            van_code: None,
            confirmation: Confirmation::Confirmed,
            game_open: false,
            windows_11: false,
            secure_boot: true,
            tpm2: true,
            riot_found: true,
        }
    }

    fn expect(f: Facts, outcome: Outcome, reason: Reason) {
        assert_eq!(diagnose(&f), Diagnosis { outcome, reason }, "{f:?}");
    }

    // Cases reproduced on a real PC on 2026-12-26.
    #[test]
    fn real_cases() {
        expect(healthy(), Outcome::Ready, Reason::AllGood);
        expect(Facts { vgk_running: false, vgk_loaded_at_boot: false, vgc_start: Some(3), vgc_running: false, ..healthy() }, Outcome::NeedsRestart, Reason::VgkFailed);
        // Driver closed mid-session.
        expect(Facts { vgk_running: false, vgc_running: false, ..healthy() }, Outcome::NeedsRestart, Reason::VgkClosed);
        // Driver reloaded 36 minutes later: Riot enables Play, the game shows VAN 57.
        expect(Facts { vgk_delay_s: Some(36 * 60), ..healthy() }, Outcome::NeedsRestart, Reason::VgkLate);
        // vgc disabled: repaired without a restart.
        expect(Facts { vgc_start: Some(4), vgc_running: false, ..healthy() }, Outcome::Repairable, Reason::VgcDisabled);
        // vgc manual and vgk disabled but loaded: Valorant started.
        expect(Facts { vgc_start: Some(3), vgc_running: false, vgk_start: Some(4), ..healthy() }, Outcome::Warning, Reason::VgkOffNextBoot);
    }

    #[test]
    fn other_cases() {
        expect(Facts { vgc_start: Some(3), ..healthy() }, Outcome::Warning, Reason::VgcManual);
        expect(Facts { vgk_running: false, vgk_loaded_at_boot: false, vgk_start: Some(4), ..healthy() }, Outcome::NeedsRestart, Reason::VgkDisabled);
        expect(Facts { vgk_delay_s: None, ..healthy() }, Outcome::Warning, Reason::LoadTimeUnknown);
        expect(Facts { vgk_start: None, ..healthy() }, Outcome::Missing, Reason::NotInstalled);
        expect(Facts { vgc_start: None, ..healthy() }, Outcome::Missing, Reason::NotInstalled);
        expect(Facts { files_present: false, ..healthy() }, Outcome::Missing, Reason::NotInstalled);
        expect(Facts { windows_11: true, secure_boot: false, ..healthy() }, Outcome::Warning, Reason::Windows11Requirements);
        expect(Facts { windows_11: false, secure_boot: false, tpm2: false, ..healthy() }, Outcome::Ready, Reason::AllGood);
    }

    #[test]
    fn van_errors() {
        // VAN 59: the driver is fine, only vgc stopped.
        expect(Facts { vgc_running: false, van_code: Some(59), ..healthy() }, Outcome::Repairable, Reason::VanguardError);
        // An old code does not matter once vgc is running again.
        expect(Facts { van_code: Some(59), ..healthy() }, Outcome::Ready, Reason::AllGood);
        // The driver still comes first.
        expect(Facts { vgk_running: false, vgk_loaded_at_boot: false, vgc_running: false, van_code: Some(57), ..healthy() }, Outcome::NeedsRestart, Reason::VgkFailed);
    }

    // Every combination: never "you can play" when the game would fail.
    #[test]
    fn no_false_green_light() {
        let starts = [None, Some(0), Some(1), Some(2), Some(3), Some(4)];
        let delays = [None, Some(-3), Some(0), Some(120), Some(121), Some(99_999)];
        let mut tried = 0;
        for vgk_start in starts {
            for vgc_start in starts {
                for vgk_delay_s in delays {
                    for bit in 0u32..256 {
                        let b = |n: u32| bit >> n & 1 == 1;
                        let f = Facts {
                            files_present: b(0), vgk_start, vgk_running: b(1), vgk_delay_s, vgc_start,
                            vgc_running: b(2), game_open: b(3), windows_11: b(4), secure_boot: b(5), tpm2: b(6),
                            van_code: b(7).then_some(59),
                            ..healthy()
                        };
                        let r = diagnose(&f);
                        let playable = f.files_present && f.vgk_running && vgk_start.is_some()
                            && matches!(vgc_start, Some(2 | 3)) && (f.van_code.is_none() || f.vgc_running) && !matches!(vgk_delay_s, Some(s) if s > 120);
                        assert_eq!(matches!(r.outcome, Outcome::Ready | Outcome::Warning), playable, "{f:?} -> {r:?}");
                        // A restart is requested only if the driver was not running since boot.
                        if r.outcome == Outcome::NeedsRestart {
                            assert!(!f.vgk_running || matches!(vgk_delay_s, Some(s) if s > 120), "{f:?}");
                        }
                        tried += 1;
                    }
                }
            }
        }
        assert_eq!(tried, 6 * 6 * 6 * 256);
    }
}
