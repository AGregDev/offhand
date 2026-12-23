'use strict';

const $ = (id) => document.getElementById(id);

// The key stays after the # so that adding the page to the home screen keeps it, and is stored
// for when the address is opened without it.
let key = location.hash.slice(1);
try {
  if (key) localStorage.setItem('key', key);
  else key = localStorage.getItem('key') ?? '';
} catch { /* Storage is off: the address alone carries the key. */ }

const doing = { shutdown: 'Shutting down', restart: 'Restarting', sleep: 'Going to sleep' };
const asking = { shutdown: 'Shut down', restart: 'Restart', sleep: 'Sleep' };
const refused = { shutdown: 'shut down', restart: 'restart', sleep: 'sleep' };

let chosen = null;     // the action whose times are shown
let due = null;        // when the waiting action happens, by this phone's clock
let lastAction = null; // the action that was waiting when the PC last answered
let newest = 0;        // number of the latest request, so an older answer never wins
let dragging = false;

function say(text) {
  if ($('message').textContent !== text) $('message').textContent = text;
}

function choose(action) {
  chosen = action;
  for (const b of document.querySelectorAll('[data-power]')) b.setAttribute('aria-expanded', String(b.dataset.power === action));
  $('when').hidden = action === null;
  if (action === null) return;
  $('when-title').textContent = asking[action];
  $('warning').hidden = action === 'sleep';
}

function showLeft() {
  if (due === null) return;
  const s = Math.max(0, Math.ceil((due - Date.now()) / 1000));
  const two = (n) => String(n).padStart(2, '0');
  const h = Math.floor(s / 3600);
  const m = Math.floor(s / 60) % 60;
  $('left').textContent = h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

function show(state) {
  $('name').textContent = state.name;
  document.title = state.name;
  say(state.failed ? `Windows refused to ${refused[state.failed]}` : 'Connected');
  $('controls').hidden = false;

  const { pending, sound } = state;
  const wasWaiting = !$('waiting').hidden;
  $('waiting').hidden = !pending;
  $('power').hidden = !!pending;
  lastAction = pending ? pending.action : null;
  if (pending) {
    const next = Date.now() + pending.left * 1000;
    // The PC sends whole seconds: keep our own count unless it is really off.
    if (due === null || Math.abs(next - due) > 1500) due = next;
    $('waiting-title').textContent = doing[pending.action];
    choose(null);
    showLeft();
    if (!wasWaiting) $('cancel').focus({ preventScroll: true });
  } else {
    due = null;
    if (wasWaiting) $('shutdown').focus({ preventScroll: true });
  }

  $('sound').hidden = !sound;
  if (sound) {
    if (!dragging) {
      $('volume').value = sound.level;
      $('level').textContent = sound.level;
    }
    $('mute').setAttribute('aria-pressed', String(sound.muted));
  }
}

async function ask(method, path) {
  const mine = ++newest;
  let answer;
  let state;
  try {
    answer = await fetch(`/api/${path}`, { method, headers: { Authorization: `Bearer ${key}` }, signal: AbortSignal.timeout(4000) });
    state = await answer.json();
  } catch {
    if (mine !== newest) return;
    $('controls').hidden = true;
    due = null;
    say(lastAction ? 'Your PC stopped answering, as you asked' : 'Your PC does not answer. It may be off or asleep, or on another network.');
    return;
  }
  if (mine !== newest) return;
  if (answer.status === 401) {
    $('controls').hidden = true;
    say('This phone is not paired. Open Offhand on your PC and scan the code.');
  } else if (answer.ok) {
    show(state);
  } else {
    say('Your PC could not do that');
  }
}

const post = (path) => ask('POST', path);

for (const b of document.querySelectorAll('[data-power]')) {
  b.addEventListener('click', () => choose(chosen === b.dataset.power ? null : b.dataset.power));
}
for (const b of document.querySelectorAll('[data-in]')) {
  b.addEventListener('click', () => { if (chosen) post(`power/${chosen}?in=${b.dataset.in}`); });
}
for (const b of document.querySelectorAll('[data-post]')) {
  b.addEventListener('click', () => post(b.dataset.post));
}
$('cancel').addEventListener('click', () => post('cancel'));
$('mute').addEventListener('click', () => post(`mute?to=${$('mute').getAttribute('aria-pressed') === 'true' ? 0 : 1}`));

// While the slider moves, one request is out at a time and the last position always gets sent.
let sending = false;
async function sendVolume() {
  if (sending) return;
  sending = true;
  let sent;
  do {
    sent = $('volume').value;
    await post(`volume?to=${sent}`);
  } while (sent !== $('volume').value);
  sending = false;
  dragging = false;
}
$('volume').addEventListener('input', () => {
  dragging = true;
  $('level').textContent = $('volume').value;
  sendVolume();
});

// In a browser on Android: hands this pairing to the app, or opens its download page.
if (/Android/.test(navigator.userAgent) && !/OffhandApp/.test(navigator.userAgent)) {
  const download = encodeURIComponent('https://github.com/AGregDev/offhand/releases/latest');
  $('app').href = `intent://${location.host}/${key}#Intent;scheme=offhand;package=dev.agreg.offhand;S.browser_fallback_url=${download};end`;
  $('app').hidden = false;
}

const refresh = () => { if (!document.hidden && !dragging) ask('GET', 'state'); };
document.addEventListener('visibilitychange', refresh);
addEventListener('hashchange', () => location.reload());
setInterval(refresh, 3000);
setInterval(showLeft, 250);
refresh();
