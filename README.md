<p align="center"><img src="docs/icon.png" alt="" width="112" height="112"></p>

<h1 align="center">MoliVan</h1>

<p align="center">
  <strong>Valorant blocked by Vanguard? Press FIX.</strong><br>
  A single <code>.exe</code>, nothing to install. Windows 10 and 11.
</p>

<p align="center">
  <a href="https://github.com/Molinays/MoliVan/releases/latest"><img alt="Version" src="https://img.shields.io/github/v/release/Molinays/MoliVan?style=flat-square&label=version&color=2F7BFF"></a>
  <a href="https://github.com/Molinays/MoliVan/actions/workflows/test.yml"><img alt="Tests" src="https://img.shields.io/github/actions/workflow/status/Molinays/MoliVan/test.yml?branch=main&style=flat-square&label=tests"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-2F7BFF?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://github.com/Molinays/MoliVan/releases/latest/download/MoliVan.exe"><strong>Download MoliVan.exe</strong></a>
</p>

<p align="center"><img src="docs/blocked.png" alt="MoliVan reporting a disabled Vanguard service, with the FIX button" width="820"></p>

## When you need it

- Riot asks for a restart, you restart, and it asks again.
- Play works, but Valorant stops with **VAN 57**.
- You optimized or debloated Windows and the Vanguard service ended up disabled.

## How to use it

1. Open `MoliVan.exe`. It checks your PC without changing anything.
2. Press **FIX** and accept the administrator prompt.
3. Press **Play** in Riot. MoliVan reads Valorant's log and tells you whether Vanguard was accepted.

FIX closes Riot, and the game if it is open. It warns you first if a game is running.

## Do I have to restart?

| Problem | After FIX |
|---|---|
| Vanguard service disabled or stopped | Play right away |
| Service set to Manual | You can already play. FIX prevents a block at the next boot |
| Driver disabled but still loaded in this session | You can already play. FIX prevents a block at the next boot |
| Driver did not load at boot | One restart |
| Vanguard closed or started after boot | One restart |
| Vanguard missing | Riot reinstalls it |

Valorant only accepts Vanguard if its driver has been running since you turned on the PC. When it hasn't, no program can save that session without deceiving the anti-cheat, and MoliVan doesn't do that. It explains why, asks for one restart, and reopens by itself afterwards.

<p align="center"><img src="docs/restart.png" alt="MoliVan explaining why a restart is needed, with Restart now and Later" width="820"></p>

## Why one restart is sometimes not enough

When the `vgk` driver loads, it marks the start as unconfirmed. The `vgc` service then confirms it. If `vgc` doesn't run, the driver confirms itself after about **3 minutes**.

If you restart sooner, the driver may refuse to load at the next boot. While stopped it can't confirm itself, so the block survives further restarts until `vgc` runs.

MoliVan sets `vgc` to Automatic, so confirmation takes a few seconds. It is the same setting [Riot recommends for VAN 57](https://support.riotgames.com/riot/performance/error-van-57).

> The 3 minutes and the steps above come from measurements and logs on one Windows 10 PC. Riot doesn't document this mechanism and may change it.

## What it changes

- The start type of two services: `vgk` (System) and `vgc` (Automatic). Then it restarts `vgc`.
- If you choose **Restart now**, a `RunOnce` entry so it can reopen once.
- If you turn on **Check Vanguard at every boot**, a `Run` entry. It is off by default, and the same switch removes it.

It doesn't modify Vanguard or game files, read process memory, or connect to the internet.

## Signature and Windows warning

The exe is signed **Molinays** with a self-signed certificate, not one issued by a recognized authority. The signature reveals whether the file was altered, but Windows still shows "Unknown publisher", and **"Windows protected your PC"** may appear: choose **More info**, then **Run anyway**.

To verify the file, compare its SHA-256 hash with the one on the [release page](https://github.com/Molinays/MoliVan/releases/latest):

```powershell
Get-FileHash .\MoliVan.exe
```

## What has been tested

Tested with Valorant on Windows 10 22H2, creating the faults on purpose. **Not yet tested** on Windows 11, with League of Legends, or with Vanguard uninstalled. If you use it there, [tell me how it went](https://github.com/Molinays/MoliVan/issues/new/choose).

## Build it yourself

You need [Rust](https://rustup.rs) with the Visual Studio C++ tools and [Node.js](https://nodejs.org).

```powershell
npm install
npm test
npm run build
```

The exe is written to `src-tauri\target\release\molivan.exe`.

| File | Contents |
|---|---|
| [`diagnosis.rs`](src-tauri/src/diagnosis.rs) | Decides what to do. No access to Windows, tested on 27,648 combinations |
| [`system.rs`](src-tauri/src/system.rs) | Reads the state of the PC and repairs the services |
| [`main.rs`](src-tauri/src/main.rs) | Connects the interface to the system |
| [`ui/`](ui) | Interface in HTML, CSS and JavaScript |

## License

[MIT](LICENSE) © 2026 Molinays

MoliVan is not affiliated with or endorsed by Riot Games. Valorant, Vanguard and League of Legends are trademarks of their respective owners.
