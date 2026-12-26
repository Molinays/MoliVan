const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

const MOTIVI = {
  tutto_ok: ['Puoi giocare', 'Vanguard è attivo dall\'accensione. Se Valorant fa ancora storie, premi FIX.'],
  partenza_non_verificata: ['Dovresti poter giocare', 'Vanguard è attivo, ma non riesco a sapere se lo era già all\'accensione. Se Valorant dà VAN 57 serve un riavvio.'],
  vgc_manuale: ['Puoi giocare', 'Il servizio di Vanguard però è su Manuale: è così che nasce il doppio riavvio. FIX lo sistema.'],
  vgk_spento_prossima_volta: ['Puoi giocare, solo per ora', 'Il driver di Vanguard è disattivato: alla prossima accensione Valorant non partirebbe. FIX lo sistema.'],
  requisiti_windows11: ['Windows 11 non è a posto', 'Vanguard qui vuole Secure Boot e TPM 2.0. Si attivano dal BIOS: FIX non può farlo.'],
  vgc_disattivato: ['Valorant è bloccato', 'Il servizio di Vanguard è disattivato. FIX lo riattiva, senza riavviare.'],
  vgk_disattivato: ['Serve un riavvio', 'Il driver di Vanguard era disattivato, quindi non è partito all\'accensione. FIX lo riattiva, poi basta un riavvio.'],
  vgk_fallito: ['Serve un riavvio', 'Vanguard non è partito all\'accensione. Di solito succede se riavvii prima che abbia finito di avviarsi. FIX sistema la causa, poi basta un riavvio.'],
  vgk_chiuso: ['Serve un riavvio', 'Vanguard era partito, poi qualcuno lo ha chiuso, magari dalla sua icona vicino all\'orologio. Riaprirlo non basta: Valorant darebbe VAN 57.'],
  vgk_in_ritardo: ['Serve un riavvio', 'Vanguard è partito dopo l\'accensione. Riot sbloccherebbe Gioca, ma Valorant darebbe VAN 57.'],
  non_installato: ['Vanguard non c\'è', 'Manca un pezzo di Vanguard. Apri Riot e premi Gioca: lo reinstalla da solo.'],
};
const TONI = { pronto: 'ok', avviso: 'avviso', riparabile: 'male', riavvio: 'male', mancante: 'male' };

let ultimo = null;
let occupato = false;
let guardia = 0;

function mostra(tono, titolo, testo, azioni = [], errore = '') {
  $('esito').dataset.tono = tono;
  $('titolo').textContent = titolo;
  $('testo').textContent = testo;
  $('errore').textContent = errore;
  $('errore').hidden = !errore;
  $('azioni').replaceChildren(...azioni.map(([nome, fai, classe]) => {
    const b = document.createElement('button');
    b.textContent = nome;
    b.className = classe || '';
    b.addEventListener('click', fai);
    return b;
  }));
}

function righe(f) {
  const avvio = { 0: 'boot', 1: 'di sistema', 2: 'Automatico', 3: 'Manuale', 4: 'Disattivato' };
  const tardi = f.vgk_ritardo_s !== null && f.vgk_ritardo_s > 120;
  const lista = [
    [!f.vgk_attivo || tardi ? 'male' : f.vgk_avvio === 1 ? 'ok' : 'avviso', 'Driver di Vanguard',
      f.vgk_avvio === null ? 'Non installato'
        : !f.vgk_attivo ? (f.vgk_partito_al_boot ? 'Chiuso dopo l\'accensione' : f.vgk_avvio === 1 ? 'Non è partito' : 'Disattivato')
        : tardi ? 'Partito dopo l\'accensione'
        : f.vgk_avvio === 1 ? 'Attivo dall\'accensione' : 'Attivo, ma spento dalla prossima accensione'],
    [f.vgc_avvio === 2 ? 'ok' : f.vgc_avvio === 3 ? 'avviso' : 'male', 'Servizio di Vanguard',
      f.vgc_avvio === null ? 'Non installato' : `${avvio[f.vgc_avvio] ?? 'Sconosciuto'}, ${f.vgc_attivo ? 'attivo' : 'fermo'}`],
    [f.conferma === 'in_attesa' ? 'avviso' : f.conferma === 'sconosciuto' ? 'info' : 'ok', 'Avvio confermato',
      { confermato: 'Sì', in_attesa: 'Non ancora: aspetta prima di riavviare', spento_bene: 'Sì', assente: 'Nessun blocco', sconosciuto: 'Non leggibile' }[f.conferma]],
    [f.secure_boot && f.tpm2 ? 'ok' : f.windows_11 ? 'male' : 'info', 'Secure Boot e TPM 2.0',
      f.secure_boot && f.tpm2 ? 'Attivi' : f.windows_11 ? 'Mancano: servono su Windows 11' : 'Non attivi, su Windows 10 non servono'],
    [f.riot_trovato ? 'ok' : 'male', 'Client Riot', f.riot_trovato ? 'Trovato' : 'Non trovato'],
  ];
  $('righe').replaceChildren(...lista.map(([tono, nome, valore]) => {
    const li = document.createElement('li');
    li.dataset.tono = tono;
    const d = document.createElement('div');
    const b = document.createElement('b');
    const s = document.createElement('span');
    b.textContent = nome;
    s.textContent = valore;
    d.append(b, s);
    li.append(d);
    return li;
  }));
}

function disegna(s, errore = '') {
  ultimo = s;
  righe(s.fatti);
  $('controllo').checked = s.controllo;
  const { esito, motivo } = s.diagnosi;
  const [titolo, testo] = MOTIVI[motivo];
  const azioni = [];
  if (esito === 'mancante') azioni.push(['Apri Riot', gioca, 'primo']);

  else azioni.push(['FIX', fix, 'primo fix']);
  if (esito === 'pronto' || esito === 'avviso') azioni.push(['Apri Valorant', gioca]);
  mostra(TONI[esito], titolo, testo, azioni, errore);
}

function fix() {
  if (ultimo?.fatti.gioco_aperto) {
    mostra('avviso', 'Valorant o LoL è aperto', 'FIX chiude il gioco e il client Riot. Se sei in partita, la perdi.',
      [['Chiudi e ripara', ripara, 'primo'], ['Annulla', () => disegna(ultimo)]]);
  } else ripara();
}

async function ripara() {
  if (occupato) return;
  occupato = true;
  guardia++;
  const prima = ultimo;
  mostra('attesa', 'Riparo Vanguard…', 'Accetta la richiesta di Windows. Ci vogliono pochi secondi.');
  try {
    const s = await invoke('ripara');
    occupato = false;
    if (s.diagnosi.esito === 'riavvio') chiediRiavvio(s, prima);
    else if (s.diagnosi.esito === 'pronto' || s.diagnosi.esito === 'avviso') { ultimo = s; righe(s.fatti); await gioca(); }
    else disegna(s, 'FIX non è bastato. Reinstalla Vanguard da App e funzionalità, poi apri Riot.');
  } catch (e) {
    occupato = false;
    disegna(await invoke('stato'), String(e));
  }
}

const PERCHE = {
  vgk_disattivato: 'Il driver di Vanguard era disattivato quando hai acceso il PC.',
  vgk_fallito: 'Vanguard non è partito quando hai acceso il PC.',
  vgk_chiuso: 'Vanguard è stato chiuso dopo l\'accensione, e Valorant non accetta che riparta a metà.',
  vgk_in_ritardo: 'Vanguard è partito dopo l\'accensione, e Valorant vuole che ci sia dall\'inizio.',
};

function chiediRiavvio(s, prima) {
  ultimo = s;
  righe(s.fatti);
  const motivo = PERCHE[prima?.diagnosi.motivo] ?? PERCHE[s.diagnosi.motivo];
  mostra('avviso', 'Riparato. Ora un riavvio', `${motivo} La causa è sistemata: basta un riavvio, poi riapro io Riot.`,
    [['Riavvia ora', riavvia, 'primo'], ['Più tardi', () => disegna(ultimo)]]);
}

async function riavvia() {
  try {
    await invoke('riavvia');
    mostra('attesa', 'Il PC si riavvia tra 10 secondi', 'Al rientro mi riapro da solo e controllo Vanguard.');
    occupato = true;
  } catch (e) { disegna(ultimo, String(e)); }
}

async function gioca() {
  const dal = Date.now();
  try { await invoke('apri_riot'); } catch (e) { return disegna(ultimo, String(e)); }
  if (ultimo?.diagnosi.esito === 'mancante') return mostra('attesa', 'Riot è aperto', 'Premi Gioca: Vanguard si reinstalla. Poi riavvia il PC.', [['Ricontrolla', aggiorna]]);
  mostra('ok', 'Premi Gioca in Riot', 'Resto a guardare e ti dico se Valorant accetta Vanguard.', [['Ricontrolla', aggiorna]]);
  seguiGioco(dal);
}

// L'ultima parola è di Valorant: il client Riot a volte sblocca Gioca per niente.
async function seguiGioco(dal) {
  const mia = ++guardia;
  let avviato = 0;
  while (mia === guardia && Date.now() - dal < 15 * 60 * 1000) {
    await new Promise((r) => setTimeout(r, 1500));
    const e = await invoke('esito_gioco', { dalMs: dal });
    if (mia !== guardia) return;
    if (e.startsWith('guasto:')) {
      const s = await invoke('stato');
      if (e === 'guasto:VanguardNeedsReboot') return chiediRiavvio(s, s.diagnosi.esito === 'riavvio' ? s : { diagnosi: { motivo: 'vgk_in_ritardo' } });
      return disegna(s, `Valorant si è fermato: ${e.slice(7)}. Premi FIX; se si ripete, reinstalla Vanguard.`);
    }
    if (e === 'avviato' && !avviato) avviato = Date.now();
    if (avviato && Date.now() - avviato > 15000) {
      const s = await invoke('stato');
      ultimo = s;
      righe(s.fatti);
      return mostra('ok', 'Valorant è partito', 'Nessun errore di Vanguard. Buona partita.', [['Ricontrolla', aggiorna]]);
    }
  }
}

async function aggiorna() {
  guardia++;
  disegna(await invoke('stato'));
}

$('controllo').addEventListener('change', async (e) => {
  const attivo = e.target.checked;
  try { e.target.checked = await invoke('imposta_controllo', { attivo }); } catch (x) { e.target.checked = !attivo; disegna(ultimo, String(x)); }
});

async function dopoRiavvio() {
  mostra('attesa', 'Controllo Vanguard dopo il riavvio…', 'Aspetto che finisca di avviarsi.');
  let s;
  for (let i = 0; i < 30; i++) {
    s = await invoke('stato');
    righe(s.fatti);
    if (['pronto', 'avviso'].includes(s.diagnosi.esito) && s.fatti.conferma !== 'in_attesa') { disegna(s); return gioca(); }
    await new Promise((r) => setTimeout(r, 2000));
  }
  disegna(s, 'Il riavvio non è bastato. Non riavviare ancora: disinstalla Riot Vanguard da App e funzionalità, poi apri Riot e lascialo reinstallare.');
}

(async () => {
  const s = await invoke('stato');
  $('controllo').checked = s.controllo;
  if (s.dopo_riavvio) return dopoRiavvio();
  disegna(s);
  setInterval(async () => {
    if (occupato || document.hidden || $('azioni').textContent.indexOf('FIX') < 0) return;
    const n = await invoke('stato');
    if (!occupato && $('azioni').textContent.indexOf('FIX') >= 0 && $('errore').hidden) disegna(n);
  }, 5000);
})();
