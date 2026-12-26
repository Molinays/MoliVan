<p align="center"><img src="docs/icona.png" alt="" width="112" height="112"></p>

<h1 align="center">MoliVan</h1>

<p align="center">
  <strong>Valorant non parte per colpa di Vanguard? Premi FIX.</strong><br>
  Un solo <code>.exe</code>, niente da installare. Windows 10 e 11.
</p>

<p align="center">
  <a href="https://github.com/Molinays/MoliVan/releases/latest"><img alt="Versione" src="https://img.shields.io/github/v/release/Molinays/MoliVan?style=flat-square&label=versione&color=2F7BFF"></a>
  <a href="https://github.com/Molinays/MoliVan/actions/workflows/test.yml"><img alt="Test" src="https://img.shields.io/github/actions/workflow/status/Molinays/MoliVan/test.yml?branch=main&style=flat-square&label=test"></a>
  <a href="LICENSE"><img alt="Licenza MIT" src="https://img.shields.io/badge/licenza-MIT-2F7BFF?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://github.com/Molinays/MoliVan/releases/latest/download/MoliVan.exe"><strong>Scarica MoliVan.exe</strong></a>
  &nbsp;·&nbsp; <a href="README.en.md">English</a>
</p>

<p align="center"><img src="docs/bloccato.png" alt="MoliVan segnala che il servizio di Vanguard è disattivato e propone il tasto FIX" width="820"></p>

## Quando serve

- Riot ti chiede di riavviare il PC, riavvii e te lo chiede di nuovo.
- Il tasto Gioca funziona, ma Valorant si ferma con **VAN 57**.
- Hai ottimizzato Windows e il servizio di Vanguard è finito disattivato.

## Come si usa

1. Apri `MoliVan.exe`. Il controllo parte da solo e non modifica nulla.
2. Premi **FIX** e accetta la richiesta di amministratore.
3. Premi **Gioca** in Riot. MoliVan legge il log di Valorant e ti dice se Vanguard è stato accettato.

FIX chiude Riot, e anche il gioco se è aperto: in quel caso ti avvisa prima.

## Serve riavviare?

| Problema | Dopo FIX |
|---|---|
| Servizio di Vanguard disattivato o fermo | Giochi subito |
| Servizio su Manuale | Giochi già: FIX evita il blocco alla prossima accensione |
| Driver disattivato, ma ancora attivo in questa sessione | Giochi già: FIX evita il blocco alla prossima accensione |
| Driver non partito all'accensione | Un riavvio |
| Vanguard chiuso o ripartito dopo l'accensione | Un riavvio |
| Vanguard mancante | Lo reinstalla Riot |

Valorant accetta Vanguard solo se il driver è attivo da quando hai acceso il PC. Se non lo era, nessun programma può rimediare senza ingannare l'anticheat, e MoliVan non lo fa. Ti spiega il motivo, ti chiede un riavvio e al rientro si riapre da solo.

<p align="center"><img src="docs/riavvio.png" alt="MoliVan spiega perché serve un riavvio e propone Riavvia ora o Più tardi" width="820"></p>

## Perché a volte un riavvio non basta

Quando parte, il driver `vgk` segna l'avvio come "non confermato". A confermarlo è il servizio `vgc`. Se `vgc` non parte, il driver si conferma da solo dopo circa **3 minuti**.

Se riavvii prima, all'accensione dopo il driver può rifiutarsi di partire. Da fermo non può confermarsi, quindi il blocco resta anche ai riavvii successivi, finché non parte `vgc`.

MoliVan mette `vgc` su Automatico, così la conferma arriva in pochi secondi. È la stessa impostazione che [Riot indica per VAN 57](https://support.riotgames.com/riot/performance/error-van-57).

> I 3 minuti e i passaggi qui sopra vengono da misure e log su un PC Windows 10. Riot non documenta questo meccanismo e potrebbe cambiarlo.

## Cosa modifica

- L'avvio di due servizi: `vgk` (Sistema) e `vgc` (Automatico). Poi riavvia `vgc`.
- Se scegli **Riavvia ora**, una voce `RunOnce` per riaprirsi una volta sola.
- Se attivi **Controlla Vanguard a ogni accensione**, una voce `Run`. È spento di base e si toglie dallo stesso interruttore.

Non modifica i file di Vanguard o del gioco, non legge la memoria dei processi e non si collega a internet.

## Firma e avviso di Windows

L'exe è firmato **Molinays** con un certificato autofirmato, non rilasciato da un'autorità riconosciuta. La firma permette di accorgersi se il file è stato alterato, ma Windows mostra comunque "Autore sconosciuto" e può comparire **"PC protetto da Windows"**: premi **Ulteriori informazioni**, poi **Esegui comunque**.

Per controllare il file, confronta l'impronta SHA-256 con quella nella [pagina della versione](https://github.com/Molinays/MoliVan/releases/latest):

```powershell
Get-FileHash .\MoliVan.exe
```

## Cosa è stato provato

Provato con Valorant su Windows 10 22H2, creando apposta i guasti. **Non ancora provato** su Windows 11, con League of Legends e con Vanguard disinstallato. Se lo usi lì, [racconta com'è andata](https://github.com/Molinays/MoliVan/issues/new/choose).

## Compilarlo

Servono [Rust](https://rustup.rs) con gli strumenti C++ di Visual Studio e [Node.js](https://nodejs.org).

```powershell
npm install
npm test
npm run build
```

L'exe finisce in `src-tauri\target\release\molivan.exe`.

| File | Contenuto |
|---|---|
| [`diagnosi.rs`](src-tauri/src/diagnosi.rs) | Decide cosa fare. Nessun accesso a Windows, provato su 27.648 combinazioni |
| [`sistema.rs`](src-tauri/src/sistema.rs) | Legge lo stato del PC e ripara i servizi |
| [`main.rs`](src-tauri/src/main.rs) | Collega interfaccia e sistema |
| [`ui/`](ui) | Interfaccia in HTML, CSS e JavaScript |

## Licenza

[MIT](LICENSE) © 2026 Molinays

MoliVan non è affiliato a Riot Games né approvato da Riot Games. Valorant, Vanguard e League of Legends sono marchi dei rispettivi proprietari.
