const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

const REASONS = {
  all_good: ['You can play', 'Vanguard has been running since boot. If Valorant still complains, press FIX.'],
  load_time_unknown: ['You should be able to play', 'Vanguard is running, but I can\'t tell whether it was there since boot. If Valorant shows VAN 57, you need a restart.'],
  vgc_manual: ['You can play', 'The Vanguard service is set to Manual, though, and that is how restart loops begin. FIX corrects it.'],
  vgk_off_next_boot: ['You can play, for now', 'The Vanguard driver is disabled: Valorant would not start after the next boot. FIX corrects it.'],
  windows11_requirements: ['Windows 11 is not ready', 'Vanguard needs Secure Boot and TPM 2.0 here. You turn them on in the BIOS: FIX can\'t do that.'],
  vgc_disabled: ['Valorant is blocked', 'The Vanguard service is disabled. FIX turns it back on, without restarting.'],
  vanguard_error: ['Vanguard stopped with an error', 'It lost contact with Riot. FIX reconnects it, without restarting the PC.'],
  vgk_disabled: ['Restart needed', 'The Vanguard driver was disabled, so it did not load at boot. FIX turns it back on, then one restart is enough.'],
  vgk_failed: ['Restart needed', 'Vanguard did not load at boot. This usually happens when you restart before it has finished starting. FIX corrects the cause, then one restart is enough.'],
  vgk_closed: ['Restart needed', 'Vanguard was running, then it was closed, perhaps from its icon near the clock. Reopening it is not enough: Valorant would show VAN 57.'],
  vgk_late: ['Restart needed', 'Vanguard started after boot. Riot would let you press Play, but Valorant would show VAN 57.'],
  not_installed: ['Vanguard is missing', 'Part of Vanguard is not there. Open Riot and press Play: it reinstalls Vanguard.'],
};
const TONES = { ready: 'ok', warning: 'warning', repairable: 'bad', needs_restart: 'bad', missing: 'bad' };

let last = null;
let busy = false;
let watch = 0;
let lastRepair = 0;
// True while the screen shows the plain status, which refreshes by itself.
let live = false;

function show(tone, title, text, actions = [], error = '') {
  live = false;
  $('verdict').dataset.tone = tone;
  $('title').textContent = title;
  $('text').textContent = text;
  $('error').textContent = error;
  $('error').hidden = !error;
  $('actions').replaceChildren(...actions.map(([label, run, style]) => {
    const b = document.createElement('button');
    b.textContent = label;
    b.className = style || '';
    b.addEventListener('click', run);
    return b;
  }));
}

function rows(f) {
  const start = { 0: 'Boot', 1: 'System', 2: 'Automatic', 3: 'Manual', 4: 'Disabled' };
  const late = f.vgk_delay_s !== null && f.vgk_delay_s > 120;
  const list = [
    [!f.vgk_running || late ? 'bad' : f.vgk_start === 1 ? 'ok' : 'warning', 'Vanguard driver',
      f.vgk_start === null ? 'Not installed'
        : !f.vgk_running ? (f.vgk_loaded_at_boot ? 'Closed after boot' : f.vgk_start === 1 ? 'Did not load' : 'Disabled')
        : late ? 'Started after boot'
        : f.vgk_start === 1 ? 'Running since boot' : 'Running, but off from the next boot'],
    [f.vgc_start === 2 ? 'ok' : f.vgc_start === 3 ? 'warning' : 'bad', 'Vanguard service',
      f.vgc_start === null ? 'Not installed' : `${start[f.vgc_start] ?? 'Unknown'}, ${f.vgc_running ? 'running' : 'stopped'}`],
    [f.confirmation === 'pending' ? 'warning' : f.confirmation === 'unknown' ? 'info' : 'ok', 'Startup confirmed',
      { confirmed: 'Yes', pending: 'Not yet: wait before restarting', clean_stop: 'Yes', absent: 'Nothing pending', unknown: 'Can\'t be read' }[f.confirmation]],
    [f.secure_boot && f.tpm2 ? 'ok' : f.windows_11 ? 'bad' : 'info', 'Secure Boot and TPM 2.0',
      f.secure_boot && f.tpm2 ? 'On' : f.windows_11 ? 'Missing: required on Windows 11' : 'Off, not required on Windows 10'],
    [f.riot_found ? 'ok' : 'bad', 'Riot Client', f.riot_found ? 'Found' : 'Not found'],
  ];
  $('rows').replaceChildren(...list.map(([tone, name, value]) => {
    const li = document.createElement('li');
    li.dataset.tone = tone;
    const d = document.createElement('div');
    const b = document.createElement('b');
    const s = document.createElement('span');
    b.textContent = name;
    s.textContent = value;
    d.append(b, s);
    li.append(d);
    return li;
  }));
}

function render(s, error = '') {
  last = s;
  rows(s.facts);
  $('check').checked = s.check;
  const { outcome, reason } = s.diagnosis;
  let [title, text] = REASONS[reason];
  if (reason === 'vanguard_error') title = `Vanguard stopped: VAN ${s.facts.van_code}`;
  const actions = outcome === 'missing' ? [['Open Riot', play, 'primary']] : [['FIX', fix, 'primary fix']];
  if (outcome === 'ready' || outcome === 'warning') actions.push(['Open Valorant', play]);
  if (outcome !== 'missing' && outcome !== 'needs_restart') actions.push(['I see VAN 68', connection]);
  show(TONES[outcome], title, text, actions, error);
  live = true;
}

async function fix() {
  const s = await invoke('status');
  last = s;
  if (s.facts.game_open) {
    show('warning', 'A Riot game is open', 'FIX closes the game and the Riot Client. If you are in a match, you will leave it.',
      [['Close and repair', repair, 'primary'], ['Cancel', () => render(last)]]);
  } else repair();
}

async function repair() {
  if (busy) return;
  busy = true;
  watch++;
  const before = last;
  show('waiting', 'Repairing Vanguard…', 'If Windows asks for permission, accept it. It takes a few seconds.');
  try {
    const s = await invoke('repair');
    lastRepair = Date.now();
    busy = false;
    const { outcome } = s.diagnosis;
    if (outcome === 'needs_restart') askRestart(s, before);
    else if (outcome === 'ready' || outcome === 'warning') { last = s; rows(s.facts); await play(); }
    else render(s, 'FIX was not enough. Uninstall Riot Vanguard from Windows Settings, then open Riot to reinstall it.');
  } catch (e) {
    busy = false;
    render(await invoke('status'), String(e));
  }
}

const WHY = {
  vgk_disabled: 'The Vanguard driver was disabled when you turned on the PC.',
  vgk_failed: 'Vanguard did not load when you turned on the PC.',
  vgk_closed: 'Vanguard was closed after boot, and Valorant does not accept it starting again midway.',
  vgk_late: 'Vanguard started after boot, and Valorant wants it there from the beginning.',
};

function askRestart(s, before) {
  last = s;
  rows(s.facts);
  const why = WHY[before?.diagnosis.reason] ?? WHY[s.diagnosis.reason];
  show('warning', 'Repaired. Now restart', `${why} The cause is fixed: one restart is enough, then I reopen Riot for you.`,
    [['Restart now', restart, 'primary'], ['Later', () => render(last)]]);
}

async function restart() {
  try {
    await invoke('restart');
    show('waiting', 'Restarting in 10 seconds', 'I will reopen by myself afterwards and check Vanguard.');
    busy = true;
  } catch (e) { render(last, String(e)); }
}

async function play() {
  const since = Date.now();
  try { await invoke('open_riot'); } catch (e) { return render(last, String(e)); }
  if (last?.diagnosis.outcome === 'missing') return show('waiting', 'Riot is open', 'Press Play to reinstall Vanguard, then restart the PC.', [['Check again', refresh]]);
  show('ok', 'Press Play in Riot', 'I keep watching and tell you whether Valorant accepts Vanguard.', [['Check again', refresh]]);
  watchGame(since);
}

// Valorant has the last word: the Riot Client sometimes enables Play for nothing.
async function watchGame(since) {
  const mine = ++watch;
  let started = 0;
  while (mine === watch && Date.now() - since < 15 * 60 * 1000) {
    await new Promise((r) => setTimeout(r, 1500));
    const result = await invoke('game_result', { sinceMs: since });
    if (mine !== watch) return;
    if (result.startsWith('fault:')) {
      const s = await invoke('status');
      if (result === 'fault:VanguardNeedsReboot') return askRestart(s, s.diagnosis.outcome === 'needs_restart' ? s : { diagnosis: { reason: 'vgk_late' } });
      return vanguardDropped(s);
    }
    if (result === 'started' && !started) started = Date.now();
    if (started && Date.now() - started > 15000) {
      const s = await invoke('status');
      last = s;
      rows(s.facts);
      show('ok', 'Valorant started', 'No Vanguard errors. Leave me open and I will tell you if Vanguard drops while you play.', [['Check again', refresh]]);
      return watchMatch(mine);
    }
  }
}

// VAN 59 can also appear in the middle of a session.
async function watchMatch(mine) {
  while (mine === watch) {
    await new Promise((r) => setTimeout(r, 5000));
    const health = await invoke('game_health');
    if (mine !== watch) return;
    if (health.startsWith('fault:')) {
      const s = await invoke('status');
      return s.diagnosis.outcome === 'needs_restart' ? askRestart(s, s) : vanguardDropped(s);
    }
    if (health === 'closed') return refresh();
  }
}

function vanguardDropped(s) {
  last = s;
  rows(s.facts);
  const code = s.facts.van_code ? `VAN ${s.facts.van_code}` : 'an error such as VAN 59';
  // Riot's order: reconnect first, reinstall Vanguard only if it comes back.
  if (lastRepair && Date.now() - lastRepair < 60 * 60 * 1000) return askReinstall();
  show('bad', 'Vanguard dropped out', `Valorant lost contact with Vanguard and shows ${code}. FIX closes the game, reconnects Vanguard and reopens Riot, without restarting the PC.`,
    [['FIX', fix, 'primary fix'], ['I see VAN 68', connection]]);
}

// VAN 68: Vanguard lost its connection or session.
function connection() {
  watch++;
  show('warning', 'VAN 68 is about the connection', 'Vanguard lost its connection or session. FIX restarts Vanguard and Riot. The connection test takes about 10 seconds and shows whether the problem is your home network or your provider.',
    [['Test connection', testConnection, 'primary'], ['FIX', fix], ['Back', refresh]]);
}

const LINES = {
  good: ['ok', 'Your connection looks stable', 'The line is probably not the cause right now. Press FIX. If VAN 68 comes back, reset the network.'],
  home_network: ['bad', 'The problem is in your home', 'Data gets lost between this PC and the router. Use a network cable, or move closer to the router. Resetting Windows will not fix a weak Wi-Fi signal.'],
  provider: ['bad', 'The problem is your line', 'The router answers well, but the internet connection beyond it is unstable. Stop downloads and streaming, turn off any VPN, and restart the router. If it stays like this, contact your provider.'],
  unstable: ['bad', 'Your connection is unstable', 'Data gets lost, but the router does not say where. Try a network cable first, stop downloads, turn off any VPN, then restart the router.'],
  offline: ['bad', 'No answer from the internet', 'Check that the PC is online. A firewall or VPN that blocks pings can also cause this result.'],
};

async function testConnection() {
  show('waiting', 'Testing the connection…', 'About 10 seconds. A very poor line takes longer.');
  const mine = ++watch;
  const r = await invoke('test_connection');
  if (mine !== watch) return;
  const [tone, title, text] = LINES[r.line];
  const lost = (p) => `${Math.round((p.lost / p.sent) * 100)}% lost, ${p.average_ms} ms`;
  const numbers = r.line === 'offline' ? '' : ` Internet: ${lost(r.internet)}.${r.router && r.router.lost < r.router.sent ? ` Router: ${lost(r.router)}.` : ''}`;
  show(tone, title, text + numbers, [['Test again', testConnection, 'primary'], ['FIX', fix], ['Reset network', askReset], ['Back', refresh]]);
}

function askReset() {
  show('warning', 'Reset the network?', 'This clears the DNS cache, syncs the clock and resets the Windows network settings, as Riot suggests. It needs a restart. If you set a fixed IP address by hand, note it down first: you may have to enter it again. VPN programs may need repairing too.',
    [['Reset network', resetNetwork, 'primary'], ['Back', connection]]);
}

async function resetNetwork() {
  if (busy) return;
  busy = true;
  show('waiting', 'Resetting the network…', 'Accept the Windows prompt.');
  try {
    await invoke('reset_network');
    show('warning', 'Network reset. Now restart', 'The new settings take effect after a restart, then I reopen Riot for you.', [['Restart now', restart, 'primary'], ['Later', refresh]]);
  } catch (e) { render(await invoke('status'), String(e)); }
  busy = false;
}

function askReinstall() {
  show('warning', 'It happened again', 'Test the connection first: a weak line causes these drops too. If it is stable, reinstall Vanguard: uninstall Riot Vanguard from the Windows list, restart the PC, then open Riot and press Play. The clean copy needs one more restart.',
    [['Test connection', testConnection, 'primary'], ['Open Windows apps', openApps], ['Try FIX again', fix]]);
}

async function openApps() {
  try { await invoke('open_apps_settings'); } catch (e) { render(last, String(e)); }
}

async function refresh() {
  watch++;
  render(await invoke('status'));
}

$('check').addEventListener('change', async (e) => {
  const enabled = e.target.checked;
  try { e.target.checked = await invoke('set_check', { enabled }); } catch (x) { render(last, String(x)); }
});

async function afterRestart() {
  show('waiting', 'Checking Vanguard after the restart…', 'Waiting for it to finish starting.');
  let s;
  for (let i = 0; i < 30; i++) {
    s = await invoke('status');
    rows(s.facts);
    if (['ready', 'warning'].includes(s.diagnosis.outcome) && s.facts.confirmation !== 'pending') { render(s); return play(); }
    await new Promise((r) => setTimeout(r, 2000));
  }
  render(s, 'The restart was not enough. Don\'t restart again yet: uninstall Riot Vanguard from Windows Settings, then open Riot and let it reinstall.');
}

const waitingForFix = () => live && !busy && $('error').hidden;

(async () => {
  const s = await invoke('status');
  $('check').checked = s.check;
  if (s.after_restart) return afterRestart();
  render(s);
  setInterval(async () => {
    if (document.hidden || !waitingForFix()) return;
    const fresh = await invoke('status');
    if (waitingForFix()) render(fresh);
  }, 5000);
})();
