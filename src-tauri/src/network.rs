//! Connection test for VAN 68. Runs only when the user asks for it: it pings the
//! router and a public server, to tell a home network problem from a line problem.

use serde::Serialize;
use std::thread::{sleep, spawn};
use std::time::Duration;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::NetworkManagement::IpHelper::*;

/// Cloudflare, chosen because it answers pings from almost everywhere.
const PUBLIC_SERVER: [u8; 4] = [1, 1, 1, 1];
const PINGS: u32 = 40;
const TIMEOUT_MS: u32 = 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Probe {
    pub sent: u32,
    pub lost: u32,
    pub average_ms: u32,
    pub worst_ms: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Line {
    Good,
    /// Packets are lost before leaving the house: Wi-Fi, cable or router.
    HomeNetwork,
    /// The router answers well, the line beyond it does not.
    Provider,
    /// The line is bad, but the router does not answer pings: can't tell where.
    Unstable,
    Offline,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub line: Line,
    pub router: Option<Probe>,
    pub internet: Probe,
}

fn unstable(p: &Probe, slow_ms: u32) -> bool {
    // One lost ping out of 40 can be chance, two are a sign.
    p.lost >= 2 || p.average_ms > slow_ms
}

pub fn judge(router: Option<Probe>, internet: Probe) -> Line {
    let answers = |p: &Probe| p.lost < p.sent;
    let router = router.filter(answers);
    if !answers(&internet) {
        return Line::Offline;
    }
    if !unstable(&internet, 150) {
        return Line::Good;
    }
    match router {
        Some(r) if unstable(&r, 30) => Line::HomeNetwork,
        Some(_) => Line::Provider,
        None => Line::Unstable,
    }
}

fn ping(address: u32) -> Probe {
    let mut p = Probe::default();
    let mut total = 0;
    unsafe {
        let h = IcmpCreateFile();
        if h == INVALID_HANDLE_VALUE {
            return p;
        }
        let data = [0u8; 32];
        // u64 keeps the buffer aligned for ICMP_ECHO_REPLY.
        let mut reply = [0u64; 32];
        for _ in 0..PINGS {
            p.sent += 1;
            let n = IcmpSendEcho(h, address, data.as_ptr().cast(), data.len() as u16, std::ptr::null(), reply.as_mut_ptr().cast(), std::mem::size_of_val(&reply) as u32, TIMEOUT_MS);
            let r = &*(reply.as_ptr() as *const ICMP_ECHO_REPLY);
            if n > 0 && r.Status == IP_SUCCESS {
                total += r.RoundTripTime;
                p.worst_ms = p.worst_ms.max(r.RoundTripTime);
            } else {
                p.lost += 1;
                // A dead line should not take a minute to be recognized.
                if p.lost == 8 && p.sent == 8 {
                    break;
                }
            }
            sleep(Duration::from_millis(100));
        }
        IcmpCloseHandle(h);
    }
    p.average_ms = total / (p.sent - p.lost).max(1);
    p
}

fn router() -> Option<u32> {
    unsafe {
        let mut row: MIB_IPFORWARDROW = std::mem::zeroed();
        let ok = GetBestRoute(u32::from_ne_bytes(PUBLIC_SERVER), 0, &mut row) == 0;
        (ok && row.dwForwardNextHop != 0).then_some(row.dwForwardNextHop)
    }
}

pub fn test() -> Report {
    let router = router().map(|a| spawn(move || ping(a)));
    let internet = ping(u32::from_ne_bytes(PUBLIC_SERVER));
    let router = router.and_then(|t| t.join().ok());
    Report { line: judge(router, internet), router, internet }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(lost: u32, average_ms: u32) -> Probe {
        Probe { sent: 40, lost, average_ms, worst_ms: average_ms }
    }

    #[test]
    fn tells_where_the_problem_is() {
        assert_eq!(judge(Some(p(0, 1)), p(0, 20)), Line::Good);
        assert_eq!(judge(Some(p(0, 1)), p(1, 20)), Line::Good);
        assert_eq!(judge(Some(p(6, 4)), p(7, 40)), Line::HomeNetwork);
        assert_eq!(judge(Some(p(0, 80)), p(3, 120)), Line::HomeNetwork);
        assert_eq!(judge(Some(p(0, 1)), p(5, 40)), Line::Provider);
        assert_eq!(judge(Some(p(0, 1)), p(0, 400)), Line::Provider);
        // Some routers never answer pings: that alone is not a fault.
        assert_eq!(judge(Some(p(40, 0)), p(0, 20)), Line::Good);
        assert_eq!(judge(Some(p(40, 0)), p(5, 20)), Line::Unstable);
        assert_eq!(judge(None, p(5, 20)), Line::Unstable);
        assert_eq!(judge(Some(p(0, 1)), Probe { sent: 8, lost: 8, ..p(0, 0) }), Line::Offline);
    }

    #[test]
    #[ignore = "uses the network: cargo test -- --ignored --nocapture"]
    fn this_connection() {
        println!("{:?}", test());
    }
}
