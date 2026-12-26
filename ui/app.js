const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

const REASONS = {
  all_good: ['You can play', 'Vanguard has been running since boot. If Valorant still complains, press FIX.'],
  load_time_unknown: ['You should be able to play', 'Vanguard is running, but I can\'t tell whether it was there since boot. If Valorant shows VAN 57, you need a restart.'],
  vgc_manual: ['You can play', 'The Vanguard service is set to Manual, though, and that is how restart loops begin. FIX corrects it.'],
  vgk_off_next_boot: ['You can play, for now', 'The Vanguard driver is disabled: Valorant would not start after the next boot. FIX corrects it.'],
  windows11_requirements: ['Windows 11 is not ready', 'Vanguard needs Secure Boot and TPM 2.0 here. You turn them on in the BIOS: FIX can\'t do that.'],
  vgc_disabled: ['Valorant is blocked', 'The Vanguard service is disabled. FIX turns it back on, without restarting.'],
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

function show(tone, title, text, actions = [], error = '') {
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
  const [title, text] = REASONS[reason];
  const actions = outcome === 'missing' ? [['Open Riot', play, 'primary']] : [['FIX', fix, 'primary fix']];
  if (outcome === 'ready' || outcome === 'warning') actions.push(['Open Valorant', play]);
  show(TONES[outcome], title, text, actions, error);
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
  show('waiting', 'Repairing Vanguard…', 'Accept the Windows prompt. It takes a few seconds.');
  try {
    const s = await invoke('repair');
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
      return render(s, `Valorant stopped: ${result.slice(6)}. Press FIX. If it happens again, reinstall Vanguard.`);
    }
    if (result === 'started' && !started) started = Date.now();
    if (started && Date.now() - started > 15000) {
      const s = await invoke('status');
      last = s;
      rows(s.facts);
      return show('ok', 'Valorant started', 'No Vanguard errors. Have a good game.', [['Check again', refresh]]);
    }
  }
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

const waitingForFix = () => !busy && $('error').hidden && !!document.querySelector('button.fix');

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
