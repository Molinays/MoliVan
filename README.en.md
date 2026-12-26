<p align="center"><img src="docs/icona.png" alt="" width="112" height="112"></p>

<h1 align="center">MoliVan</h1>

<p align="center">
  <strong>Valorant blocked by Vanguard? Press FIX.</strong><br>
  A single <code>.exe</code>, nothing to install. Windows 10 and 11. The interface is in Italian.
</p>

<p align="center">
  <a href="https://github.com/Molinays/MoliVan/releases/latest/download/MoliVan.exe"><strong>Download MoliVan.exe</strong></a>
  &nbsp;·&nbsp; <a href="README.md">Italiano</a>
</p>

<p align="center"><img src="docs/bloccato.png" alt="MoliVan reporting a disabled Vanguard service, with the FIX button" width="820"></p>

## When you need it

- Riot asks for a restart, you restart, and it asks again.
- Play works, but Valorant stops with **VAN 57**.
- You debloated Windows and the Vanguard service ended up disabled.

## How to use it

1. Open `MoliVan.exe`. It checks your PC without changing anything.
2. Press **FIX** and accept the administrator prompt.
3. Press **Play** in Riot. MoliVan reads Valorant's log and tells you whether Vanguard was accepted.

FIX closes Riot, and the game if it is open. It warns you first.

## Do I have to restart?

| Problem | After FIX |
|---|---|
| Vanguard service disabled or stopped | You can play right away |
| Service set to Manual | You can already play: FIX prevents a block at the next boot |
| Driver disabled but still loaded in this session | You can already play: FIX prevents a block at the next boot |
| Driver did not load at boot | One restart |
| Vanguard closed or started after boot | One restart |
| Vanguard missing | Riot reinstalls it |

Valorant only accepts Vanguard if its driver has been running since boot. When it hasn't, no program can fix that session without deceiving the anti-cheat, and MoliVan does not do that. It explains why, asks for one restart, and reopens by itself afterwards.

## Why one restart is sometimes not enough

At boot the `vgk` driver marks the start as unconfirmed, and the `vgc` service confirms it. Without `vgc`, the driver confirms itself after about **3 minutes**. If you restart sooner, the driver may refuse to load at the next boot and keep refusing until `vgc` runs.

MoliVan sets `vgc` to Automatic, the setting [Riot recommends for VAN 57](https://support.riotgames.com/riot/performance/error-van-57). This behaviour was measured on one Windows 10 PC; Riot does not document it.

## What it changes

- The startup type of `vgk` (System) and `vgc` (Automatic), then it restarts `vgc`.
- A `RunOnce` entry if you choose to restart, and a `Run` entry only if you turn on the check at every boot.

It does not modify Vanguard or game files, read process memory, or connect to the internet.

## Signature

The exe is signed **Molinays** with a self-signed certificate. It lets you detect tampering, but Windows still shows "Unknown publisher" and SmartScreen may appear: choose **More info**, then **Run anyway**. The SHA-256 hash is on the [release page](https://github.com/Molinays/MoliVan/releases/latest).

## Tested on

Valorant on Windows 10 22H2, with faults created on purpose. Not yet tested on Windows 11, with League of Legends, or with Vanguard uninstalled.

## Build

You need [Rust](https://rustup.rs) with the Visual Studio C++ tools and [Node.js](https://nodejs.org).

```powershell
npm install
npm test
npm run build
```

## License

[MIT](LICENSE) © 2026 Molinays. Not affiliated with or endorsed by Riot Games. Valorant, Vanguard and League of Legends are trademarks of their respective owners.
