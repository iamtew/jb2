const commands = [
  { name: 'play', path: '/cmd/ytmd/play', methods: ['POST'], description: 'Change the player state to play' },
  { name: 'pause', path: '/cmd/ytmd/pause', methods: ['POST'], description: 'Change the player state to pause' },
  { name: 'toggle-play', path: '/cmd/ytmd/toggle-play', methods: ['POST'], description: 'Toggle play/pause' },
  { name: 'previous', path: '/cmd/ytmd/previous', methods: ['POST'], description: 'Play the previous song' },
  { name: 'next', path: '/cmd/ytmd/next', methods: ['POST'], description: 'Play the next song' },
  { name: 'like-state', path: '/cmd/ytmd/like-state', methods: ['GET'], description: 'Like state (unused)' },
  { name: 'like', path: '/cmd/ytmd/like', methods: ['POST'], description: 'Like (unused)' },
  { name: 'dislike', path: '/cmd/ytmd/dislike', methods: ['POST'], description: 'Dislike (unused)' },
  { name: 'seek-to', path: '/cmd/ytmd/seek-to', methods: ['POST'], description: 'Seek to a specific time' },
  { name: 'go-back', path: '/cmd/ytmd/go-back', methods: ['POST'], description: 'Move the current song backwards' },
  { name: 'go-forward', path: '/cmd/ytmd/go-forward', methods: ['POST'], description: 'Move the current song forwards' },
  { name: 'shuffle', path: '/cmd/ytmd/shuffle', methods: ['GET', 'POST'], description: 'Shuffle (unused)' },
  { name: 'repeat-mode', path: '/cmd/ytmd/repeat-mode', methods: ['GET'], description: 'Repeat mode (unused)' },
  { name: 'switch-repeat', path: '/cmd/ytmd/switch-repeat', methods: ['POST'], description: 'Switch repeat (unused)' },
  { name: 'volume', path: '/cmd/ytmd/volume', methods: ['GET', 'POST'], description: 'Get or set volume' },
  { name: 'fullscreen', path: '/cmd/ytmd/fullscreen', methods: ['GET', 'POST'], description: 'Fullscreen (unused)' },
  { name: 'toggle-mute', path: '/cmd/ytmd/toggle-mute', methods: ['POST'], description: 'Mute or restore the last volume' },
  { name: 'song', path: '/cmd/ytmd/song', methods: ['GET'], description: 'Get the current song details' },
  { name: 'queue', path: '/cmd/ytmd/queue', methods: ['GET', 'POST', 'PATCH', 'DELETE'], description: 'Get queue info or modify the queue' },
  { name: 'queue-next', path: '/cmd/ytmd/queue/next', methods: ['GET'], description: 'Next queue row (unused)' },
  { name: 'queue-index', path: '/cmd/ytmd/queue/{index}', methods: ['PATCH', 'DELETE'], description: 'Move or remove a queue item by index' },
  { name: 'search', path: '/cmd/ytmd/search', methods: ['POST'], description: 'Search' },
  { name: 'chat-commands', path: '/cmd/jb/commands', methods: ['GET'], description: 'Twitch chat commands on/off status' },
  { name: 'chat-commands-on', path: '/cmd/jb/commands/on', methods: ['GET'], description: 'Enable Twitch chat commands' },
  { name: 'chat-commands-off', path: '/cmd/jb/commands/off', methods: ['GET'], description: 'Disable Twitch chat commands' },
];

const CHAT_COMMAND_ROWS = [
  { id: 'sr', aliases: '!sr / !songrequest' },
  { id: 'q', aliases: '!q / !queue' },
  { id: 'si', aliases: '!si / !song / !songinfo' },
  { id: 'when', aliases: '!w / !when' },
  { id: 'wrongsong', aliases: '!ws / !wrongsong' },
  { id: 'skip', aliases: '!sk / !skip (mods)' },
  { id: 'jb', aliases: '!jb / !jukeboks' },
];

const CHAT_REPLY_GROUPS = [
  {
    title: 'Announce',
    uses: '{song} {user} {artist} {title} {videoId}',
    rows: [
      { key: 'announce', label: 'Now playing', fallback: 'Now playing: {song}' },
      { key: 'announceRequested', label: 'Now playing, requested', fallback: 'Now playing: {song} (requested by {user})' },
    ],
  },
  {
    title: '!jb',
    uses: '{user} {mention}',
    rows: [
      { key: 'jb', label: 'Help', fallback: '{mention}Jukeboks, request a song! !sr / !songrequest <song>, !q / !queue, !si / !song / !songinfo, !w / !when, !ws / !wrongsong, !jb / !jukeboks. Mods: !sk / !skip' },
    ],
  },
  {
    title: '!sr',
    uses: '{user} {mention} {song} {artist} {title} {videoId} {query} {position} {wait} {max} {duration} {maxDuration} {entry} {error}',
    rows: [
      { key: 'srUsage', label: 'Usage', fallback: 'usage: !sr <song>' },
      { key: 'srAdded', label: 'Added', fallback: '{mention}Added to queue: {song}. #{position} in queue ~{wait} until play.' },
      { key: 'srAddedNoPlace', label: 'Added, no place', fallback: '{mention}Added to queue: {song}.' },
      { key: 'srAlready', label: 'Already in queue', fallback: 'Song already in queue: {title} — {artist}.' },
      { key: 'srAlreadyTitle', label: 'Already, title only', fallback: 'Song already in queue: {title}.' },
      { key: 'srAlreadyBare', label: 'Already, no title', fallback: 'Song already in queue.' },
      { key: 'srNoMatch', label: 'No match', fallback: 'no close enough match on YouTube Music for "{query}"' },
      { key: 'srQueueFull', label: 'Queue full', fallback: 'queue is full' },
      { key: 'srUserCap', label: 'Viewer cap', fallback: 'you already have {max} songs waiting' },
      { key: 'srBlacklist', label: 'Blacklist', fallback: 'request blocked by blacklist entry "{entry}"' },
      { key: 'srDurationUnknown', label: 'Duration unknown', fallback: 'request blocked because song duration could not be verified' },
      { key: 'srDurationMax', label: 'Too long', fallback: 'request blocked because duration {duration} exceeds maxDuration {maxDuration}' },
      { key: 'srBannedId', label: 'Banned video id', fallback: 'request blocked by banned video id' },
      { key: 'srBadVideo', label: 'Not a Music song', fallback: 'bad video: not playable on YouTube Music' },
      { key: 'srBadUrl', label: 'Bad URL', fallback: 'unsupported or invalid YouTube URL' },
      { key: 'srSpotifyMiss', label: 'Spotify miss', fallback: 'sound wasn\'t found on YouTube Music' },
      { key: 'srSpotifyMissTitle', label: 'Spotify miss, title', fallback: 'sound wasn\'t found on YouTube Music: {title}' },
      { key: 'srSpotifyMissSong', label: 'Spotify miss, song', fallback: 'sound wasn\'t found on YouTube Music: {title} — {artist}' },
      { key: 'srNextPage', label: 'Next page failed', fallback: 'next page failed: {error}' },
      { key: 'srSpotifyResolve', label: 'Spotify lookup failed', fallback: 'failed to resolve Spotify track: {error}' },
      { key: 'srInputLong', label: 'Input too long', fallback: 'input too long' },
      { key: 'srError', label: 'Other error', fallback: '{error}' },
    ],
  },
  {
    title: '!q',
    uses: '{count}',
    rows: [
      { key: 'qCount', label: 'Queue count', fallback: '{count} in queue' },
      { key: 'qEmpty', label: 'Empty queue', fallback: 'Queue unavailable. No queue items were returned by the player.' },
    ],
  },
  {
    title: '!si',
    uses: '{song} {artist} {title} {videoId} {state}',
    rows: [
      { key: 'siOk', label: 'Now playing', fallback: 'Song: {title} — {artist}. Playback state: {state}.' },
      { key: 'siUnavailable', label: 'Nothing playing', fallback: 'Song unavailable. No current track information was returned by the player.' },
    ],
  },
  {
    title: '!when',
    uses: '{user} {mention} {song} {artist} {title} {position} {wait}',
    rows: [
      { key: 'whenWaiting', label: 'Waiting', fallback: '{mention}#{position} in queue ~{wait} until play. {song}' },
      { key: 'whenStill', label: 'Still in queue', fallback: '{mention}{song} is still in the queue.' },
      { key: 'whenPlaying', label: 'Playing now', fallback: '{mention}your song is playing now: {song}.' },
      { key: 'noSongWaiting', label: 'No song waiting', fallback: '{mention}you have no song waiting.' },
    ],
  },
  {
    title: '!wrongsong',
    uses: '{user} {mention} {song} {artist} {title}',
    note: 'No song waiting is the same field as !when.',
    rows: [
      { key: 'wrongsongRemoved', label: 'Removed', fallback: '{mention}removed {song} from the queue.' },
    ],
  },
  {
    title: '!skip',
    uses: '{user} {mention} {error}',
    rows: [
      { key: 'skipOk', label: 'Skipped', fallback: '{mention}skipped.' },
      { key: 'skipMods', label: 'Mods only', fallback: '{mention}mods only.' },
      { key: 'skipNothing', label: 'Nothing playing', fallback: '{mention}nothing is playing.' },
      { key: 'skipError', label: 'Skip error', fallback: '{mention}{error}' },
    ],
  },
  {
    title: 'Busy',
    uses: '{user} {mention}',
    rows: [
      { key: 'cmdBusy', label: 'Chat busy', fallback: '{mention}chat is busy. Try that command again.' },
    ],
  },
];

const select = document.getElementById('commandSelect');
const output = document.getElementById('commandOutput');
const argInput = document.getElementById('argInput');
const runButton = document.getElementById('runCommand');
const urlInput = document.getElementById('commandUrl');
const copyButton = document.getElementById('copyUrl');
const pages = document.querySelectorAll('.page');
const ADMIN_PAGES = {
  queue: 'music',
  search: 'music',
  seed: 'music',
  chat: 'twitch',
  commands: 'twitch',
  twitch: 'twitch',
  youtube: 'jb2',
  settings: 'jb2',
  api: 'jb2',
  about: 'jb2',
};
const queueList = document.getElementById('queueList');
const queueCount = document.getElementById('queueCount');
const clearQueueButton = document.getElementById('clearQueueButton');
const previousToggle = document.getElementById('previousToggle');
const showPreviousInput = document.getElementById('showPrevious');
const maxQueueInput = document.getElementById('maxQueueInput');
const maxPerUserInput = document.getElementById('maxPerUserInput');
const bannedVideoInput = document.getElementById('bannedVideoInput');
const bannedVideoList = document.getElementById('bannedVideoList');
const blacklistInput = document.getElementById('blacklistInput');
const addBlacklistButton = document.getElementById('addBlacklistButton');
const blacklistList = document.getElementById('blacklistList');
const settingsFeedback = document.getElementById('settingsFeedback');
const maxDurationInput = document.getElementById('maxDurationInput');
const settingsSaveBar = document.getElementById('settingsSaveBar');
const settingsSaveScrim = document.getElementById('settingsSaveScrim');
const settingsSaveButton = document.getElementById('settingsSave');
const settingsResetButton = document.getElementById('settingsReset');
const currentMeta = document.getElementById('currentMeta');
const playState = document.getElementById('playState');
const currentTime = document.getElementById('currentTime');
const totalTime = document.getElementById('totalTime');
const progressBar = document.getElementById('progressBar');
const playBusy = document.getElementById('playBusy');
const playStatus = document.getElementById('playStatus');
const currentHeadline = currentMeta?.parentElement || null;
const playerButtons = {
  prev: document.getElementById('prevButton'),
  back: document.getElementById('backButton'),
  play: document.getElementById('playButton'),
  pause: document.getElementById('pauseButton'),
  forward: document.getElementById('forwardButton'),
  next: document.getElementById('nextButton'),
};
const dockEl = document.querySelector('.dock');
const dockFold = document.getElementById('dockFold');
const compactPrev = document.getElementById('compactPrev');
const compactPlay = document.getElementById('compactPlay');
const compactNext = document.getElementById('compactNext');
const DOCK_FOLD_KEY = 'jb2-admin-dock-folded';
const THEME_KEY = 'jb2-admin-theme';
const PREVIOUS_OPEN_KEY = 'jb2-admin-previous-open';
const THEME_IDS = new Set([
  'dark',
  'gold',
  'oxide',
  'grove',
  'siren',
  'hearth',
  'harbor',
  'ember',
  'wine',
  'cyber',
  'cyber-neon',
]);
const songRequestInput = document.getElementById('songRequestInput');
const songRequestForm = document.getElementById('songRequestForm');
const songSearchPopup = document.getElementById('songSearchPopup');
const pageSearchForm = document.getElementById('pageSearchForm');
const pageSearchInput = document.getElementById('pageSearchInput');
const pageSearchKinds = document.getElementById('pageSearchKinds');
const pageSearchArtistNav = document.getElementById('pageSearchArtistNav');
const pageSearchCrumb = document.getElementById('pageSearchCrumb');
const pageSearchBack = document.getElementById('pageSearchBack');
const pageSearchCrumbLabel = document.getElementById('pageSearchCrumbLabel');
const pageSearchStatus = document.getElementById('pageSearchStatus');
const pageSearchList = document.getElementById('pageSearchList');
const seedStatusLine = document.getElementById('seedStatusLine');
const seedPlaylistInput = document.getElementById('seedPlaylistInput');
const addSeedPlaylistButton = document.getElementById('addSeedPlaylistButton');
const seedInputFeedback = document.getElementById('seedInputFeedback');
const clearQueueOnRequestCheckbox = document.getElementById('clearQueueOnRequestCheckbox');
const seedPlaylistList = document.getElementById('seedPlaylistList');
const seedBusy = document.getElementById('seedBusy');
const confirmDialog = document.getElementById('confirmDialog');
const confirmDialogTitle = document.getElementById('confirmDialogTitle');
const confirmDialogText = document.getElementById('confirmDialogText');
const confirmDialogCancel = document.getElementById('confirmDialogCancel');
const confirmDialogOk = document.getElementById('confirmDialogOk');
const seedPage = document.getElementById('page-seed');
const seedPurgeInFlight = new Set();
const seedEnqueueInFlight = new Set();
let seedBusyDepth = 0;
let savedClearQueueOnRequest = null;
const twitchStatusLine = document.getElementById('twitchStatusLine');
const twitchIrcError = document.getElementById('twitchIrcError');
const twitchChannelInput = document.getElementById('twitchChannelInput');
const twitchLoginButton = document.getElementById('twitchLoginButton');
const twitchConnectButton = document.getElementById('twitchConnectButton');
const twitchDisconnectButton = document.getElementById('twitchDisconnectButton');
const twitchLogoutButton = document.getElementById('twitchLogoutButton');
const twitchSessionCard = document.getElementById('twitchSessionCard');
const twitchSessionPhoto = document.getElementById('twitchSessionPhoto');
const twitchSessionName = document.getElementById('twitchSessionName');
const twitchSessionHandle = document.getElementById('twitchSessionHandle');
const twitchSessionState = document.getElementById('twitchSessionState');
const twitchFormFeedback = document.getElementById('twitchFormFeedback');
const youtubeStatusLine = document.getElementById('youtubeStatusLine');
const youtubePlayError = document.getElementById('youtubePlayError');
const youtubeSessionCard = document.getElementById('youtubeSessionCard');
const youtubeSessionPhoto = document.getElementById('youtubeSessionPhoto');
const youtubeSessionName = document.getElementById('youtubeSessionName');
const youtubeSessionTier = document.getElementById('youtubeSessionTier');
const youtubeSessionHandle = document.getElementById('youtubeSessionHandle');
const youtubeSessionEmail = document.getElementById('youtubeSessionEmail');
const youtubeSessionState = document.getElementById('youtubeSessionState');
const youtubeFormFeedback = document.getElementById('youtubeFormFeedback');
const internalMusicOnlyInput = document.getElementById('internalMusicOnly');
const allowOfficialVideoInput = document.getElementById('allowOfficialVideo');
const allowUserVideoInput = document.getElementById('allowUserVideo');
let youtubeSwitchGen = 0;
let savedYoutubePlayback = null;
let savedTwitchChannel = null;
let savedChatCmdsEnabled = null;
const youtubeLoginButton = document.getElementById('youtubeLoginButton');
const youtubeLogoutButton = document.getElementById('youtubeLogoutButton');
const twitchChatLog = document.getElementById('twitchChatLog');
const twitchChatForm = document.getElementById('twitchChatForm');
const twitchChatInput = document.getElementById('twitchChatInput');
const chatFormFeedback = document.getElementById('chatFormFeedback');
const volumePill = document.getElementById('volumePill');
const volumePopup = document.getElementById('volumePopup');
const volumeSlider = document.getElementById('volumeSlider');
const volumeMute = document.getElementById('volumeMute');
const chatCmdsPill = document.getElementById('chatCmdsPill');
const chatCmdsEnabled = document.getElementById('chatCmdsEnabled');
const cmdCooldownRows = document.getElementById('cmdCooldownRows');
const cmdFeedback = document.getElementById('cmdFeedback');
const chatReplyGroups = document.getElementById('chatReplyGroups');
const chatReplyFeedback = document.getElementById('chatReplyFeedback');
const cmdHistoryLog = document.getElementById('cmdHistoryLog');
const importFileInput = document.getElementById('importFileInput');
const importConfigButton = document.getElementById('importConfigButton');
const importFeedback = document.getElementById('importFeedback');
const themeChips = document.querySelectorAll('.theme-chip');
const aboutVersion = document.getElementById('aboutVersion');

let adminEvents = null;
let twitchStickBottom = true;
let twitchLastChatKey = null;
let twitchLive = {};
let chatCmdsWanted = true;

// `{...}` is a JSON body. Anything else is a query string (`seconds=10`).
function commandQuery(raw) {
  const text = String(raw || '').trim();
  if (!text || text.startsWith('{')) return '';
  return text.startsWith('?') ? text : `?${text}`;
}

function updateSelection(selected) {
  if (!selected) return;

  // YTMD proxy encodes method as a path suffix; /cmd/jb/* is exact-match.
  const defaultMethod = selected.methods[0]?.toLowerCase() || 'get';
  const methodPath = selected.path.startsWith('/cmd/ytmd')
    ? `${selected.path}/${defaultMethod}`
    : selected.path;
  const query = commandQuery(argInput?.value);
  urlInput.value = `${window.location.origin}${methodPath}${query}`;
  output.textContent = `${selected.methods.join(', ')} ${methodPath}${query}\n\n${selected.description}`;
}

function renderCommands() {
  select.innerHTML = '';

  commands.forEach((cmd) => {
    const option = document.createElement('option');
    option.value = cmd.name;
    option.textContent = `${cmd.name} (${cmd.methods.join(', ')})`;
    select.appendChild(option);
  });

  select.addEventListener('change', () => {
    const selected = commands.find((cmd) => cmd.name === select.value);
    updateSelection(selected);
  });

  argInput?.addEventListener('input', () => {
    const selected = commands.find((cmd) => cmd.name === select.value);
    updateSelection(selected);
  });

  if (commands.length > 0) {
    const first = commands[0];
    select.value = first.name;
    updateSelection(first);
  }
}

async function runCommand() {
  const selected = commands.find((cmd) => cmd.name === select.value);
  if (!selected) return;

  const method = selected.methods[0];
  output.textContent = 'Running…';

  try {
    const raw = argInput.value.trim();
    const query = commandQuery(raw);
    const init = { method };
    if (raw.startsWith('{')) {
      init.headers = { 'Content-Type': 'application/json' };
      init.body = JSON.stringify(JSON.parse(raw));
    }

    const response = await fetch(`${selected.path}${query}`, init);
    const text = await response.text();

    let formattedText = text;
    try {
      const parsed = JSON.parse(text);
      formattedText = JSON.stringify(parsed, null, 2);
    } catch (_) {
      formattedText = text || `Status ${response.status}`;
    }

    output.textContent = formattedText;
    if (!response.ok) {
      output.textContent = `Request failed with status ${response.status}\n\n${formattedText}`;
    }
  } catch (err) {
    output.textContent = `Request failed: ${err.message}`;
  }
}

function activeAdminPage() {
  const id = document.querySelector('.page.active')?.id?.slice('page-'.length) || '';
  return ADMIN_PAGES[id] ? id : 'queue';
}

function closeTabMenus() {
  document.querySelectorAll('.tab[aria-expanded="true"]').forEach((btn) => {
    btn.setAttribute('aria-expanded', 'false');
  });
}

function markAdminNav(page) {
  const group = ADMIN_PAGES[page];
  document.querySelectorAll('.tab[data-group]').forEach((btn) => {
    btn.classList.toggle('active', btn.dataset.group === group);
  });
  document.querySelectorAll('.tab-menu__item[data-page]').forEach((item) => {
    item.classList.toggle('is-active', item.dataset.page === page);
  });
}

function showAdminPage(page) {
  closeTabMenus();
  markAdminNav(page);
  pages.forEach((el) => el.classList.toggle('active', el.id === `page-${page}`));
  if (page === 'queue') {
    refreshQueueFromProxy();
  }
  if (page === 'seed') {
    loadSeedPanel();
  }
  if (page === 'twitch') {
    loadTwitchPanel();
  } else if (page === 'chat') {
    loadTwitchLive();
  }
  if (page === 'youtube') {
    loadYoutubePanel();
  }
  if (page === 'commands') {
    loadCommandsPanel();
  }
  if (page === 'about') {
    loadAboutPanel();
  }
  if (page === 'search') {
    pageSearchInput?.focus();
  }
  // Boot fills the list once. A later visit has to see devices plugged in since then.
  // Do not read savedSettings here: openFromLocation runs before that let exists.
  if (page === 'settings') {
    fillSpeakerDevices(null);
  }
}

function adminPageId(hash) {
  const id = String(hash || '').replace(/^#/, '').trim().toLowerCase();
  return ADMIN_PAGES[id] ? id : '';
}

function goAdminPage(page) {
  if (holdLeaveNavigation(page)) {
    closeTabMenus();
    return;
  }
  if (window.location.hash !== `#${page}`) {
    window.location.hash = page;
    return;
  }
  showAdminPage(page);
}

document.querySelectorAll('.tab[data-group]').forEach((btn) => {
  btn.addEventListener('click', () => {
    const open = btn.getAttribute('aria-expanded') === 'true';
    closeTabMenus();
    if (open) return;
    btn.setAttribute('aria-expanded', 'true');
  });
});

document.querySelectorAll('.tab-menu__item[data-page]').forEach((item) => {
  item.addEventListener('click', () => goAdminPage(item.dataset.page));
});

document.addEventListener('click', (event) => {
  if (!event.target.closest('.tab-group')) closeTabMenus();
});

document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape') return;
  if (settingsSaveBar?.classList.contains('is-blocking')) return;
  closeTabMenus();
});

window.addEventListener('hashchange', () => {
  const page = adminPageId(window.location.hash);
  if (!page || holdLeaveNavigation(page)) return;
  if (page !== activeAdminPage()) showAdminPage(page);
});

function openFromLocation() {
  const params = new URLSearchParams(window.location.search);
  const msg = params.get('twitchLogin');
  const page = msg ? 'twitch' : adminPageId(window.location.hash);
  if (!page) return;
  showAdminPage(page);
  if (!msg) return;
  setTwitchFeedback(msg);
  history.replaceState(null, '', `${window.location.pathname}#twitch`);
}

openFromLocation();

function setSeedBusy(on) {
  seedBusyDepth += on ? 1 : -1;
  if (seedBusyDepth < 0) seedBusyDepth = 0;
  const busy = seedBusyDepth > 0;
  if (seedBusy) seedBusy.hidden = !busy;
  if (seedPage) seedPage.setAttribute('aria-busy', busy ? 'true' : 'false');
}

async function loadSeedPanel() {
  try {
    const response = await fetch('/api/seed/status');
    const payload = await readCommandEnvelope(response);
    renderSeedPanel(payload.data || {});
  } catch (err) {
    if (seedStatusLine) {
      seedStatusLine.textContent = `Seed mode: error (${err.message})`;
    }
  }
}

function renderSeedPanel(data) {
  if (seedStatusLine) {
    if (data.seedModeActive) {
      const requests = Number(data.activeRequestCount) || 0;
      const requestLabel = requests > 0
        ? `${requests} request${requests === 1 ? '' : 's'} waiting`
        : 'no requests waiting';
      let playingLabel = 'idle';
      if (data.playingKind === 'request') {
        playingLabel = 'playing a request';
      } else if (data.playingKind === 'seed') {
        playingLabel = 'playing seed';
      } else if (data.playingKind === 'other') {
        playingLabel = 'playing other track';
      }
      seedStatusLine.textContent = `Jukebox mode: Active · ${playingLabel} · ${requestLabel}`;
    } else {
      seedStatusLine.textContent = 'Jukebox mode: Inactive (seed fallback off)';
    }
    seedStatusLine.classList.toggle('seed-status--active', Boolean(data.seedModeActive));
  }
  if (clearQueueOnRequestCheckbox && !seedDirty()) {
    clearQueueOnRequestCheckbox.checked = Boolean(data.clearQueueOnRequest);
    savedClearQueueOnRequest = Boolean(data.clearQueueOnRequest);
  }
  renderSeedPlaylists(data.seedPlaylists || []);
}

function seedDirty() {
  return savedClearQueueOnRequest != null
    && Boolean(clearQueueOnRequestCheckbox?.checked) !== savedClearQueueOnRequest;
}

function renderSeedPlaylists(playlists) {
  if (!seedPlaylistList) return;
  seedPlaylistList.innerHTML = '';
  if (!playlists.length) {
    const item = document.createElement('li');
    item.className = 'seed-list__empty';
    item.textContent = 'No seed playlists saved yet';
    seedPlaylistList.appendChild(item);
    return;
  }

  playlists.forEach((playlist) => {
    const item = document.createElement('li');
    item.className = 'seed-list__item';

    const displayName = playlist.name || playlist.id || '';
    const trackCount = playlist.trackCount || 0;
    const label = document.createElement('span');
    label.className = 'seed-list__label';
    label.textContent = displayName;
    label.title = playlist.id && playlist.name && playlist.name !== playlist.id
      ? `${displayName} (${playlist.id})`
      : displayName;

    const count = document.createElement('span');
    count.className = 'seed-list__count';
    count.textContent = trackCount === 1 ? '1 track' : `${trackCount} tracks`;

    const addButton = document.createElement('button');
    addButton.type = 'button';
    addButton.className = 'seed-list__action';
    addButton.innerHTML = `${icon('plus')}Add`;
    addButton.addEventListener('click', () => enqueueSeedPlaylist(playlist.id, false));

    const shuffleButton = document.createElement('button');
    shuffleButton.type = 'button';
    shuffleButton.className = 'seed-list__action';
    shuffleButton.innerHTML = `${icon('arrows-shuffle')}Shuffle`;
    shuffleButton.addEventListener('click', () => enqueueSeedPlaylist(playlist.id, true));

    const purgeButton = document.createElement('button');
    purgeButton.type = 'button';
    purgeButton.className = 'seed-list__action';
    purgeButton.innerHTML = `${icon('playlist-x')}Purge`;
    purgeButton.disabled = seedPurgeInFlight.has(playlist.id);
    purgeButton.addEventListener('click', () => {
      if (seedPurgeInFlight.has(playlist.id)) return;
      purgeButton.disabled = true;
      removeSeedTracksFromQueue(playlist.id);
    });

    const removeButton = document.createElement('button');
    removeButton.type = 'button';
    removeButton.className = 'queue-action-btn queue-action-btn--delete';
    removeButton.innerHTML = icon('x');
    removeButton.setAttribute('aria-label', 'Remove playlist');
    removeButton.addEventListener('click', () => removeSeedPlaylist(playlist.id));

    const actions = document.createElement('div');
    actions.className = 'seed-list__actions';
    actions.append(purgeButton, removeButton);

    const start = document.createElement('div');
    start.className = 'seed-list__actions';
    start.append(addButton, shuffleButton);

    item.append(start, label, count, actions);
    seedPlaylistList.appendChild(item);
  });
}

async function addSeedPlaylist() {
  if (!seedPlaylistInput) return;
  const input = seedPlaylistInput.value.trim();
  if (!input) return;
  if (seedInputFeedback) seedInputFeedback.textContent = 'Adding playlist…';
  setSeedBusy(true);
  try {
    const response = await fetch('/api/seed/playlists', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
      body: JSON.stringify({ input }),
    });
    const payload = await readCommandEnvelope(response);
    seedPlaylistInput.value = '';
    if (seedInputFeedback) seedInputFeedback.textContent = payload.message || 'Playlist saved';
    await loadSeedPanel();
    refreshQueueFromProxy();
  } catch (err) {
    if (seedInputFeedback) seedInputFeedback.textContent = err.message;
  } finally {
    setSeedBusy(false);
  }
}

async function enqueueSeedPlaylist(playlistId, shuffle) {
  if (!playlistId || seedEnqueueInFlight.has(playlistId)) return;
  seedEnqueueInFlight.add(playlistId);
  if (seedInputFeedback) {
    seedInputFeedback.textContent = shuffle ? 'Shuffling tracks…' : 'Adding tracks to queue…';
  }
  setSeedBusy(true);
  try {
    const flag = shuffle ? '&shuffle=1' : '';
    const response = await fetch(`/cmd/jb/seed/enqueue?playlistId=${encodeURIComponent(playlistId)}${flag}`, {
      method: 'POST',
      headers: { Accept: 'application/json' },
    });
    const payload = await readCommandEnvelope(response);
    if (seedInputFeedback) seedInputFeedback.textContent = payload.message || 'Playlist queued';
    // The queue event paints the rows. Waiting on the seed panel kept the old list up.
    // A closed stream has no event: get the list before the dock, or the dock lands first.
    if (!adminEvents || adminEvents.readyState !== EventSource.OPEN) {
      await refreshQueueFromProxy();
      refreshNowPlayingFromProxy();
    }
  } catch (err) {
    if (seedInputFeedback) seedInputFeedback.textContent = err.message;
  } finally {
    seedEnqueueInFlight.delete(playlistId);
    setSeedBusy(false);
    if (!adminEvents || adminEvents.readyState !== EventSource.OPEN) {
      loadSeedPanel();
    }
  }
}

async function removeSeedTracksFromQueue(playlistId) {
  if (!playlistId || seedPurgeInFlight.has(playlistId)) return;
  seedPurgeInFlight.add(playlistId);
  setSeedBusy(true);
  try {
    const response = await fetch(`/cmd/jb/seed/queue?playlistId=${encodeURIComponent(playlistId)}`, {
      method: 'DELETE',
      headers: { Accept: 'application/json' },
    });
    const payload = await readCommandEnvelope(response);
    if (seedInputFeedback) seedInputFeedback.textContent = payload.message || 'Seed tracks removed from queue';
  } catch (err) {
    if (seedInputFeedback) seedInputFeedback.textContent = err.message;
  } finally {
    seedPurgeInFlight.delete(playlistId);
    await loadSeedPanel();
    refreshQueueFromProxy();
    setSeedBusy(false);
  }
}

async function removeSeedPlaylist(playlistId) {
  try {
    const response = await fetch(`/api/seed/playlists/${encodeURIComponent(playlistId)}`, {
      method: 'DELETE',
      headers: { Accept: 'application/json' },
    });
    const payload = await readCommandEnvelope(response);
    if (seedInputFeedback) seedInputFeedback.textContent = payload.message || 'Playlist removed';
    await loadSeedPanel();
  } catch (err) {
    if (seedInputFeedback) seedInputFeedback.textContent = err.message;
  }
}

async function saveSeedDraft() {
  const clearQueueOnRequest = Boolean(clearQueueOnRequestCheckbox?.checked);
  await fetch('/api/seed/settings', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify({ clearQueueOnRequest }),
  }).then(readCommandEnvelope);
  savedClearQueueOnRequest = clearQueueOnRequest;
  if (seedInputFeedback) seedInputFeedback.textContent = '';
}

function resetSeedDraft() {
  if (savedClearQueueOnRequest == null || !clearQueueOnRequestCheckbox) return;
  clearQueueOnRequestCheckbox.checked = savedClearQueueOnRequest;
}

if (addSeedPlaylistButton) {
  addSeedPlaylistButton.addEventListener('click', addSeedPlaylist);
}
if (seedPlaylistInput) {
  seedPlaylistInput.addEventListener('keydown', (event) => {
    if (event.key === 'Enter') {
      event.preventDefault();
      addSeedPlaylist();
    }
  });
}
if (clearQueueOnRequestCheckbox) {
  clearQueueOnRequestCheckbox.addEventListener('change', syncSaveBar);
}

if (twitchChatLog) {
  twitchChatLog.addEventListener('scroll', () => {
    twitchStickBottom = twitchChatLog.scrollHeight - twitchChatLog.scrollTop - twitchChatLog.clientHeight < 24;
  });
}

async function loadTwitchPanel() {
  await Promise.all([loadTwitchSettings(), loadTwitchLive()]);
}

async function loadTwitchSettings() {
  if (!twitchChannelInput) return;
  try {
    const response = await fetch('/api/config');
    const payload = await response.json();
    if (!response.ok || payload.exitCode !== 0) {
      throw new Error(payload.message || 'Unable to load Twitch settings');
    }
    const channel = payload.data?.twitchChannel || '';
    if (!twitchDirty()) {
      twitchChannelInput.value = channel;
      savedTwitchChannel = channel;
    }
    renderTwitchStatus(twitchLive);
    syncSaveBar();
  } catch (err) {
    setTwitchFeedback(`Failed to load settings: ${err.message}`);
  }
}

async function loadTwitchLive() {
  const wantChat = activeAdminPage() === 'chat';
  try {
    const fetches = [fetch('/api/twitch')];
    if (wantChat) {
      fetches.push(fetch('/api/twitch/chat'));
    }
    const [statusRes, chatRes] = await Promise.all(fetches);
    const status = await statusRes.json();
    if (!statusRes.ok || status.exitCode !== 0) {
      throw new Error(status.message || 'Unable to load Twitch status');
    }
    renderTwitchStatus(status.data || {});
    if (wantChat && chatRes) {
      const chat = await chatRes.json();
      if (chatRes.ok && chat.exitCode === 0) {
        renderTwitchChat(chat.data?.messages || []);
      }
    }
  } catch (err) {
    if (twitchStatusLine) {
      twitchStatusLine.textContent = `Twitch: error (${err.message})`;
      twitchStatusLine.classList.remove('seed-status--active');
    }
  }
}

function renderTwitchStatus(data) {
  twitchLive = { ...twitchLive, ...(data || {}) };
  if (twitchStatusLine) {
    const channel = twitchLive.channel
      || (twitchChannelInput?.value || '').trim().replace(/^#/, '');
    let text = 'IRC: disconnected';
    if (twitchLive.connected) {
      text = 'IRC: connected';
    } else if (twitchLive.wanted) {
      text = 'IRC: connecting…';
    }
    if (channel) {
      text += ` on #${channel}`;
    }
    twitchStatusLine.textContent = text;
    twitchStatusLine.classList.toggle('seed-status--active', !!twitchLive.connected);
  }
  if (twitchIrcError) {
    const err = String(twitchLive.lastError || '').trim();
    twitchIrcError.hidden = !err;
    twitchIrcError.textContent = err;
  }
  renderTwitchAccount();
  syncTwitchButtons();
  setChatCmdsUi();
}

function twitchLoggedIn() {
  return !!(twitchLive.signedIn || twitchLive.refreshSet || twitchLive.oauthSet);
}

function renderTwitchAccount() {
  const signedIn = twitchLoggedIn();
  const account = String(twitchLive.account || twitchLive.nick || '').trim();
  const login = String(twitchLive.login || '').trim().replace(/^@/, '');
  const photo = String(twitchLive.photo || '').trim();
  let state = 'out';
  if (signedIn && account) state = 'in';
  else if (signedIn) state = 'wait';
  if (twitchSessionCard) {
    twitchSessionCard.dataset.state = state;
  }
  if (twitchSessionName) {
    twitchSessionName.textContent = account || (signedIn ? 'Logged in' : 'Not signed in');
  }
  if (twitchSessionHandle) {
    twitchSessionHandle.textContent = login ? `@${login}` : '';
    twitchSessionHandle.hidden = !login;
  }
  if (twitchSessionState) {
    if (state === 'in') {
      twitchSessionState.textContent = 'This account is the bot.';
    } else if (state === 'wait') {
      twitchSessionState.textContent = 'Logged in. Connect to sit in chat.';
    } else {
      twitchSessionState.textContent = 'No Twitch bot login. Chat commands need a bot.';
    }
  }
  if (twitchSessionPhoto) {
    if (youtubePhotoOk(photo)) {
      twitchSessionPhoto.innerHTML = `<img src="${escapeHtml(photo)}" alt="">`;
    } else {
      const letter = (account || login || '?').slice(0, 1).toUpperCase();
      twitchSessionPhoto.textContent = state === 'out' ? '' : letter;
      if (state === 'out') twitchSessionPhoto.innerHTML = '';
    }
  }
}

function syncTwitchButtons() {
  const channel = (twitchChannelInput?.value || '').trim();
  if (twitchConnectButton) {
    twitchConnectButton.disabled = !(twitchLoggedIn() && channel);
  }
  if (twitchLogoutButton) {
    twitchLogoutButton.disabled = !twitchLoggedIn();
  }
}

function twitchChatLine(m) {
  const color = typeof m.color === 'string' && /^#[0-9A-Fa-f]{6}$/.test(m.color)
    ? ` style="color: ${m.color}"`
    : '';
  const cmdClass = isChatCommandText(m.text) ? ' twitch-log__line--cmd' : '';
  return `<div class="twitch-log__line${cmdClass}"><span class="twitch-log__nick"${color}>${escapeHtml(m.nick)}</span>${escapeHtml(m.text)}</div>`;
}

function renderTwitchChat(messages) {
  if (!twitchChatLog) return;
  const key = messages.map((m) => m.id).join(',');
  if (key === twitchLastChatKey) return;
  const prevIds = twitchLastChatKey ? twitchLastChatKey.split(',') : [];
  twitchLastChatKey = key;
  if (!messages.length) {
    twitchChatLog.innerHTML = '<div class="muted">No chat yet.</div>';
    return;
  }
  const nextIds = messages.map((m) => String(m.id));
  const canAppend = prevIds.length > 0
    && nextIds.length >= prevIds.length
    && prevIds.every((id, i) => id === nextIds[i])
    && !twitchChatLog.querySelector('.muted');
  if (canAppend) {
    messages.slice(prevIds.length).forEach((m) => {
      twitchChatLog.insertAdjacentHTML('beforeend', twitchChatLine(m));
    });
  } else {
    twitchChatLog.innerHTML = messages.map(twitchChatLine).join('');
  }
  if (twitchStickBottom) {
    twitchChatLog.scrollTop = twitchChatLog.scrollHeight;
  }
}

function setTwitchFeedback(text) {
  if (twitchFormFeedback) {
    twitchFormFeedback.textContent = text;
  }
}

async function saveTwitchSettings() {
  const body = {
    twitchChannel: (twitchChannelInput?.value || '').trim(),
  };
  const response = await fetch('/api/config', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  const payload = await response.json();
  if (!response.ok || payload.exitCode !== 0) {
    throw new Error(payload.message || 'Unable to save Twitch settings');
  }
  twitchChannelInput.value = payload.data?.twitchChannel || body.twitchChannel;
  savedTwitchChannel = twitchChannelInput.value;
  syncSaveBar();
}

function twitchDirty() {
  return savedTwitchChannel != null
    && (twitchChannelInput?.value || '').trim() !== savedTwitchChannel;
}

async function saveTwitchDraft() {
  await saveTwitchSettings();
  setTwitchFeedback('');
}

function resetTwitchDraft() {
  if (savedTwitchChannel == null || !twitchChannelInput) return;
  twitchChannelInput.value = savedTwitchChannel;
  syncTwitchButtons();
  renderTwitchStatus(twitchLive);
}

async function postTwitch(path) {
  const response = await fetch(path, { method: 'POST' });
  const payload = await response.json();
  if (!response.ok || payload.exitCode !== 0) {
    throw new Error(payload.message || `Request failed: ${path}`);
  }
  renderTwitchStatus(payload.data || {});
}

if (twitchLoginButton) {
  twitchLoginButton.addEventListener('click', async () => {
    try {
      await saveTwitchSettings();
      const response = await fetch('/api/twitch/oauth/start', { method: 'POST' });
      const payload = await response.json();
      if (!response.ok || payload.exitCode !== 0) {
        throw new Error(payload.message || 'Unable to start Twitch login');
      }
      const url = payload.data?.url;
      if (!url) {
        throw new Error('Twitch login URL missing');
      }
      setTwitchFeedback('Approve as the bot. This tab comes back here.');
      window.location.assign(url);
    } catch (err) {
      setTwitchFeedback(err.message);
    }
  });
}

if (twitchConnectButton) {
  twitchConnectButton.addEventListener('click', async () => {
    try {
      await saveTwitchSettings();
      await postTwitch('/api/twitch/connect');
      setTwitchFeedback('Connecting…');
    } catch (err) {
      setTwitchFeedback(err.message);
    }
  });
}

if (twitchChannelInput) {
  twitchChannelInput.addEventListener('input', () => {
    syncTwitchButtons();
    renderTwitchStatus(twitchLive);
    syncSaveBar();
  });
}

if (twitchDisconnectButton) {
  twitchDisconnectButton.addEventListener('click', async () => {
    try {
      await postTwitch('/api/twitch/disconnect');
      setTwitchFeedback('Disconnected.');
    } catch (err) {
      setTwitchFeedback(err.message);
    }
  });
}

function confirmInApp(message, okLabel, opts) {
  if (!confirmDialog || !confirmDialogText || !confirmDialogOk) return Promise.resolve(false);
  if (confirmDialog.open) return Promise.resolve(false);
  const title = String(opts?.title || '').trim();
  if (confirmDialogTitle) {
    confirmDialogTitle.textContent = title;
    confirmDialogTitle.hidden = !title;
  }
  confirmDialogText.textContent = message;
  if (confirmDialogCancel) confirmDialogCancel.textContent = opts?.cancelLabel || 'Cancel';
  confirmDialogOk.textContent = okLabel || 'OK';
  confirmDialog.returnValue = 'cancel';
  return new Promise((resolve) => {
    confirmDialog.addEventListener('close', () => resolve(confirmDialog.returnValue === 'ok'), { once: true });
    confirmDialog.showModal();
  });
}

if (twitchLogoutButton) {
  twitchLogoutButton.addEventListener('click', async () => {
    if (!await confirmInApp('Remove the Twitch login? JB2 will disconnect, revoke the token, and forget this account. The join channel stays.', 'Remove login')) {
      return;
    }
    try {
      await postTwitch('/api/twitch/logout');
      await loadTwitchSettings();
      setTwitchFeedback('Twitch login removed.');
    } catch (err) {
      setTwitchFeedback(err.message);
    }
  });
}

function setYoutubeFeedback(text) {
  if (youtubeFormFeedback) {
    youtubeFormFeedback.textContent = text;
  }
}

const YT_LOGIN_PROMPT_KEY = 'jb2-youtube-login-prompt';
let youtubeLoginPromptError = '';
let youtubeStatusOnPause = false;

function youtubeErrorNeedsLogin(err) {
  const s = String(err || '').toLowerCase();
  return s.includes('login_required') || s.includes('signed-in youtube') || s.includes('age-gated') || s.includes('age restricted');
}

function maybePromptYoutubeLogin(data) {
  const signedIn = Boolean(data?.signedIn);
  if (signedIn) {
    try {
      localStorage.removeItem(YT_LOGIN_PROMPT_KEY);
    } catch (e) {}
    youtubeLoginPromptError = '';
    return;
  }
  if (!confirmDialog || confirmDialog.open) return;
  const err = String(data?.lastError || '').trim();
  let show = false;
  try {
    show = !localStorage.getItem(YT_LOGIN_PROMPT_KEY);
  } catch (e) {
    show = true;
  }
  if (!show && err && youtubeErrorNeedsLogin(err) && err !== youtubeLoginPromptError) {
    show = true;
  }
  if (!show) return;
  if (err && youtubeErrorNeedsLogin(err)) youtubeLoginPromptError = err;
  promptYoutubeLogin();
}

async function promptYoutubeLogin() {
  const ok = await confirmInApp(
    'JB2 plays YouTube Music. Sign in so age-gated tracks and songs that require a Google session can play.',
    'Login',
    { title: 'Sign in to YouTube', cancelLabel: 'Not now' }
  );
  try {
    localStorage.setItem(YT_LOGIN_PROMPT_KEY, '1');
  } catch (e) {}
  if (ok) startYoutubeLogin();
}

async function startYoutubeLogin() {
  try {
    const response = await fetch('/api/internal/login', { method: 'POST' });
    const payload = await response.json();
    if (!response.ok || payload.exitCode !== 0) {
      throw new Error(payload.message || 'Unable to start YouTube login');
    }
    setYoutubeFeedback(payload.message || 'Login window opened. Pick the YouTube channel, then close it.');
    watchYoutubeSession();
  } catch (err) {
    setYoutubeFeedback(err.message);
  }
}

function youtubePhotoOk(url) {
  return typeof url === 'string' && /^https:\/\//i.test(url);
}

function syncYoutubeDependents(signedIn) {
  if (internalMusicOnlyInput) internalMusicOnlyInput.disabled = false;
  if (youtubeLoginButton) youtubeLoginButton.disabled = false;
  if (youtubeLogoutButton) youtubeLogoutButton.disabled = !signedIn;
}

function applyYoutubeSpeaker(data) {
  if (youtubeStatusLine) {
    const stream = String(data?.audioStream || '').trim();
    youtubeStatusLine.textContent = stream ? `Speaker: JB2 · ${stream}` : 'Speaker: JB2';
    youtubeStatusLine.classList.add('seed-status--active');
  }
  if (youtubePlayError && Object.prototype.hasOwnProperty.call(data || {}, 'lastError')) {
    const err = String(data.lastError || '').trim();
    youtubePlayError.hidden = !err;
    youtubePlayError.textContent = err ? `Play: ${err}` : '';
  }
}

const AUDIO_QUALITY_DETAIL = {
  low: 'itag 139 · AAC HE · 48 kbps. Anyone, including signed out.',
  normal: 'itag 140 · AAC · 128 kbps. Anyone. YouTube’s default when nothing is saved.',
  high: 'itag 141 · AAC · 256 kbps. Premium.',
};

function applyAudioQualityDetail(quality) {
  const el = document.getElementById('audioQualityDetail');
  if (!el) return;
  el.textContent = AUDIO_QUALITY_DETAIL[quality] || AUDIO_QUALITY_DETAIL.normal;
}

function renderYoutubeStatus(data) {
  applyYoutubeSpeaker(data);
  const runtime = String(data?.webviewRuntime || '').trim();
  if (runtime) setYoutubeFeedback(runtime);
  const signedIn = Boolean(data?.signedIn);
  const account = String(data?.account || '').trim();
  const handle = String(data?.handle || '').trim();
  const email = String(data?.email || '').trim();
  const photo = String(data?.photo || '').trim();
  let state = 'out';
  if (signedIn && account) state = 'in';
  else if (signedIn) state = 'wait';
  if (youtubeSessionCard) {
    youtubeSessionCard.dataset.state = state;
  }
  if (youtubeSessionName) {
    youtubeSessionName.textContent = account || (signedIn ? 'Channel not identified yet' : 'Not signed in');
  }
  if (youtubeSessionTier) {
    const known = signedIn && typeof data?.premium === 'boolean';
    youtubeSessionTier.hidden = !known;
    youtubeSessionTier.dataset.tier = known && data.premium ? 'premium' : 'free';
    youtubeSessionTier.textContent = known ? (data.premium ? 'Premium' : 'Free') : '';
  }
  const audioQuality = String(data?.audioQuality || 'normal');
  const playbackDirty = youtubeDirty();
  document.querySelectorAll('[data-audio-quality]').forEach((btn) => {
    const id = btn.dataset.audioQuality;
    if (!playbackDirty) {
      const on = id === audioQuality;
      btn.setAttribute('aria-pressed', on ? 'true' : 'false');
      btn.setAttribute('aria-checked', on ? 'true' : 'false');
    }
    btn.disabled = id === 'high' && data?.premium !== true;
  });
  if (!playbackDirty) applyAudioQualityDetail(audioQuality);
  if (youtubeSessionHandle) {
    youtubeSessionHandle.textContent = handle;
    youtubeSessionHandle.hidden = !handle;
  }
  if (youtubeSessionEmail) {
    youtubeSessionEmail.textContent = email;
    youtubeSessionEmail.hidden = !email;
  }
  if (youtubeSessionState) {
    if (state === 'in') {
      youtubeSessionState.textContent = 'This channel is the session the speaker uses.';
    } else if (state === 'wait') {
      youtubeSessionState.textContent = 'Cookies saved. Pick a YouTube channel in the JB2 login window, then close it.';
    } else {
      youtubeSessionState.textContent = 'No Google session. Age-gated tracks will fail.';
    }
  }
  if (youtubeSessionPhoto) {
    if (youtubePhotoOk(photo)) {
      youtubeSessionPhoto.innerHTML = `<img src="${escapeHtml(photo)}" alt="">`;
    } else {
      const letter = (account || '?').slice(0, 1).toUpperCase();
      youtubeSessionPhoto.textContent = state === 'out' ? '' : letter;
      if (state === 'out') youtubeSessionPhoto.innerHTML = '';
    }
  }
  if (!playbackDirty) {
    if (internalMusicOnlyInput && typeof data?.internalMusicOnly === 'boolean') {
      internalMusicOnlyInput.checked = data.internalMusicOnly;
    }
    if (allowOfficialVideoInput && typeof data?.allowOfficialVideo === 'boolean') {
      allowOfficialVideoInput.checked = data.allowOfficialVideo;
    }
    if (allowUserVideoInput && typeof data?.allowUserVideo === 'boolean') {
      allowUserVideoInput.checked = data.allowUserVideo;
    }
    savedYoutubePlayback = youtubePlaybackDraft();
  }
  syncYoutubeDependents(signedIn);
  if (account) {
    clearInterval(youtubeSessionPoll);
  }
  maybePromptYoutubeLogin(data);
}

async function loadYoutubePanel() {
  const gen = youtubeSwitchGen;
  try {
    const response = await fetch('/api/internal/status');
    const payload = await response.json();
    if (!response.ok || payload.exitCode !== 0) {
      throw new Error(payload.message || 'Unable to load YouTube status');
    }
    if (gen !== youtubeSwitchGen) return;
    renderYoutubeStatus(payload.data || {});
  } catch (err) {
    if (gen !== youtubeSwitchGen) return;
    setYoutubeFeedback(`Failed to load: ${err.message}`);
  }
}

function youtubePlaybackDraft() {
  const qualityBtn = document.querySelector('[data-audio-quality][aria-pressed="true"]');
  return {
    internalMusicOnly: Boolean(internalMusicOnlyInput?.checked),
    allowOfficialVideo: Boolean(allowOfficialVideoInput?.checked),
    allowUserVideo: Boolean(allowUserVideoInput?.checked),
    audioQuality: qualityBtn?.dataset.audioQuality || 'normal',
  };
}

function youtubeDirty() {
  if (!savedYoutubePlayback) return false;
  const draft = youtubePlaybackDraft();
  return draft.internalMusicOnly !== savedYoutubePlayback.internalMusicOnly
    || draft.allowOfficialVideo !== savedYoutubePlayback.allowOfficialVideo
    || draft.allowUserVideo !== savedYoutubePlayback.allowUserVideo
    || draft.audioQuality !== savedYoutubePlayback.audioQuality;
}

function applyYoutubePlayback(snap) {
  if (internalMusicOnlyInput) internalMusicOnlyInput.checked = Boolean(snap.internalMusicOnly);
  if (allowOfficialVideoInput) allowOfficialVideoInput.checked = Boolean(snap.allowOfficialVideo);
  if (allowUserVideoInput) allowUserVideoInput.checked = Boolean(snap.allowUserVideo);
  document.querySelectorAll('[data-audio-quality]').forEach((btn) => {
    const on = btn.dataset.audioQuality === snap.audioQuality;
    btn.setAttribute('aria-pressed', on ? 'true' : 'false');
    btn.setAttribute('aria-checked', on ? 'true' : 'false');
  });
  applyAudioQualityDetail(snap.audioQuality);
}

async function saveYoutubeDraft() {
  const gen = ++youtubeSwitchGen;
  const draft = youtubePlaybackDraft();
  // Status paints the effective quality. Stored High or unset must stay put
  // unless this Save actually changed the radio. A free account would
  // otherwise rewrite High to Normal, and unset would become an explicit pick.
  const body = {
    internalMusicOnly: draft.internalMusicOnly,
    allowOfficialVideo: draft.allowOfficialVideo,
    allowUserVideo: draft.allowUserVideo,
  };
  if (!savedYoutubePlayback || draft.audioQuality !== savedYoutubePlayback.audioQuality) {
    body.audioQuality = draft.audioQuality;
  }
  const response = await fetch('/api/config', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  const payload = await response.json();
  if (!response.ok || payload.exitCode !== 0) {
    throw new Error(payload.message || 'Unable to save YouTube settings');
  }
  if (gen !== youtubeSwitchGen) return;
  // Config JSON stores '' for unset. The radios use the effective choice.
  savedYoutubePlayback = {
    internalMusicOnly: typeof payload.data?.internalMusicOnly === 'boolean'
      ? payload.data.internalMusicOnly
      : draft.internalMusicOnly,
    allowOfficialVideo: typeof payload.data?.allowOfficialVideo === 'boolean'
      ? payload.data.allowOfficialVideo
      : draft.allowOfficialVideo,
    allowUserVideo: typeof payload.data?.allowUserVideo === 'boolean'
      ? payload.data.allowUserVideo
      : draft.allowUserVideo,
    audioQuality: draft.audioQuality,
  };
  applyYoutubePlayback(savedYoutubePlayback);
  setYoutubeFeedback('');
  await loadYoutubePanel();
}

function resetYoutubeDraft() {
  if (!savedYoutubePlayback) return;
  applyYoutubePlayback(savedYoutubePlayback);
}

if (internalMusicOnlyInput) {
  internalMusicOnlyInput.addEventListener('change', syncSaveBar);
}
if (allowOfficialVideoInput) {
  allowOfficialVideoInput.addEventListener('change', syncSaveBar);
}
if (allowUserVideoInput) {
  allowUserVideoInput.addEventListener('change', syncSaveBar);
}

document.querySelectorAll('[data-audio-quality]').forEach((btn) => {
  btn.addEventListener('click', () => {
    if (btn.disabled || btn.getAttribute('aria-pressed') === 'true') return;
    document.querySelectorAll('[data-audio-quality]').forEach((row) => {
      const on = row === btn;
      row.setAttribute('aria-pressed', on ? 'true' : 'false');
      row.setAttribute('aria-checked', on ? 'true' : 'false');
    });
    applyAudioQualityDetail(btn.dataset.audioQuality);
    syncSaveBar();
  });
});

if (youtubeLoginButton) {
  youtubeLoginButton.addEventListener('click', () => {
    startYoutubeLogin();
  });
}

let youtubeSessionPoll = 0;

function watchYoutubeSession() {
  let n = 0;
  clearInterval(youtubeSessionPoll);
  youtubeSessionPoll = setInterval(async () => {
    n += 1;
    await loadYoutubePanel();
    if (n >= 60) {
      clearInterval(youtubeSessionPoll);
    }
  }, 2000);
}

if (youtubeLogoutButton) {
  youtubeLogoutButton.addEventListener('click', async () => {
    if (!await confirmInApp('Remove the YouTube login? Age-gated tracks will fail until you sign in again.', 'Remove login')) {
      return;
    }
    try {
      clearInterval(youtubeSessionPoll);
      const response = await fetch('/api/internal/logout', { method: 'POST' });
      const payload = await response.json();
      if (!response.ok || payload.exitCode !== 0) {
        throw new Error(payload.message || 'Unable to remove YouTube login');
      }
      renderYoutubeStatus(payload.data || {});
      await loadYoutubePanel();
      setYoutubeFeedback('YouTube login removed. Next Login starts signed out.');
    } catch (err) {
      setYoutubeFeedback(err.message);
    }
  });
}

function setChatCmdsUi(enabled) {
  if (arguments.length) chatCmdsWanted = Boolean(enabled);
  const on = chatCmdsWanted;
  const live = !!twitchLive.connected;
  if (chatCmdsPill) {
    const label = chatCmdsPill.querySelector('.cmd-pill__label');
    chatCmdsPill.classList.remove('is-on', 'is-off', 'is-need');
    if (!live) {
      if (label) label.textContent = 'Needs Twitch';
      chatCmdsPill.classList.add('is-need');
      chatCmdsPill.title = "Twitch isn't connected, so chat commands can't run.";
      chatCmdsPill.setAttribute('aria-label', chatCmdsPill.title);
      chatCmdsPill.removeAttribute('aria-pressed');
    } else {
      if (label) label.textContent = on ? 'Chat cmds ON' : 'Chat cmds OFF';
      chatCmdsPill.classList.add(on ? 'is-on' : 'is-off');
      chatCmdsPill.title = '';
      chatCmdsPill.setAttribute('aria-label', 'Twitch chat commands');
      chatCmdsPill.setAttribute('aria-pressed', on ? 'true' : 'false');
    }
  }
  // The dock pill is live. The Commands checkbox is a draft until Save.
  if (chatCmdsEnabled && !chatCmdsCheckboxDirty()) {
    chatCmdsEnabled.checked = on;
  }
  if (arguments.length) savedChatCmdsEnabled = on;
  if (activeAdminPage() === 'commands') syncSaveBar();
}

function chatCmdsCheckboxDirty() {
  return savedChatCmdsEnabled != null
    && Boolean(chatCmdsEnabled?.checked) !== savedChatCmdsEnabled;
}

async function refreshChatCmdsPill() {
  try {
    const response = await fetch('/cmd/jb/commands');
    const payload = await response.json();
    if (!response.ok || payload.exitCode !== 0) return;
    setChatCmdsUi(!!payload.data?.enabled);
  } catch (_) {
    /* pill is best-effort */
  }
}

async function setChatCmdsEnabled(enabled) {
  const path = enabled ? '/cmd/jb/commands/on' : '/cmd/jb/commands/off';
  const response = await fetch(path);
  const payload = await response.json();
  if (!response.ok || payload.exitCode !== 0) {
    throw new Error(payload.message || 'Unable to set chat commands');
  }
  setChatCmdsUi(!!payload.data?.enabled);
}

function setCmdFeedback(text) {
  if (cmdFeedback) {
    cmdFeedback.textContent = text;
  }
}

function isChatCommandText(text) {
  return /^(?:!sr|!songrequest|!q|!queue|!si|!songinfo|!song|!when|!wrongsong|!ws|!skip|!sk|!w|!jb|!jukeboks)(?:\s|$)/i.test(String(text || '').trim());
}

function safeHttpsUrl(value) {
  return typeof value === 'string' && /^https:\/\/[a-z0-9.-]+/i.test(value) ? value : '';
}

function traceWords(words) {
  const list = words.filter(Boolean);
  if (list.length < 2) return list.map((word) => `“${word}”`).join('');
  return `${list.slice(0, -1).map((word) => `“${word}”`).join(', ')} and “${list[list.length - 1]}”`;
}

function traceKind(row) {
  if (row.videoType === 'OMV') return 'music video';
  if (row.videoType === 'UGC') return 'upload';
  if (row.videoType === 'PODCAST_EPISODE') return 'podcast';
  if (row.videoType === 'ATV') return 'ATV';
  return row.videoType ? row.videoType : 'no video type';
}

// `official` is the catalog mark on a mixed-page row. A video on that page is not.
function traceSource(row) {
  let label;
  if (row.official) {
    if (row.officialWhy === 'byline song') label = 'Catalog song, byline says song';
    else if (row.officialWhy === 'byline single') label = 'Catalog song, byline says single';
    else if (row.officialWhy === 'byline ep') label = 'Catalog song, byline says ep';
    else if (row.officialWhy === 'topic') label = 'Catalog song, artist topic channel';
    else label = `Catalog song (${traceKind(row)})`;
  } else {
    label = `Not a catalog song (${traceKind(row)})`;
  }
  return row.byline ? `${label}. Byline: ${row.byline}.` : `${label}.`;
}

function traceScoreSentence(row) {
  const titleHits = Array.isArray(row.titleHits) ? row.titleHits.filter(Boolean) : [];
  const artistHits = Array.isArray(row.artistHits) ? row.artistHits.filter(Boolean) : [];
  const extra = Array.isArray(row.extra) ? row.extra.filter(Boolean) : [];
  const bits = [];
  if (titleHits.length) {
    bits.push(`${traceWords(titleHits)} ${titleHits.length === 1 ? 'is' : 'are'} in the title`);
  }
  if (artistHits.length) {
    bits.push(`${traceWords(artistHits)} ${artistHits.length === 1 ? 'is' : 'are'} only in the artist name`);
  }
  if (row.exactBonus) bits.push('Title and artist are exactly the search');
  if (row.playBonus) bits.push(`Play count added ${row.playBonus}`);
  if (extra.length) bits.push(`Extra words, 20 points each: ${extra.join(', ')}`);
  let sentence = bits.join('. ');
  if (sentence) sentence += '.';
  if (row.score != null) sentence += `${sentence ? ' ' : ''}Score ${row.score}.`;
  return sentence;
}

function traceLengthNote(rows, pass) {
  const competing = rows.filter((row) => {
    if (row.score == null) return false;
    return pass === 'video' ? !row.official : row.official;
  });
  if (competing.length && competing.every((row) => !(Number(row.duration) > 0))) {
    return ' Length was missing on the songs that competed, so it was not used.';
  }
  if (rows.some((row) => row.skip === 'no duration')) {
    return ' A row was dropped because it had no length and another song did.';
  }
  return '';
}

function traceVerdict(trace) {
  const rows = Array.isArray(trace.rows) ? trace.rows : [];
  const step = trace.step || '';
  const winner = rows.find((row) => row.picked);
  const length = traceLengthNote(rows, trace.pass || '');
  const cap = trace.capped ? ' Stopped after the first 40 rows.' : '';
  if (!winner) {
    if (step === 'mixed') return `No catalog song on the mixed page.${length}${cap}`;
    return `No close enough match.${cap}`;
  }
  const title = winner.title || 'this row';
  const by = winner.artist ? ` by ${winner.artist}` : '';
  if (step === 'mixed' && winner.official) {
    const next = rows
      .filter((row) => row.official && row.score != null && !row.picked && row.skip !== 'not the song' && row.skip !== 'no duration')
      .sort((a, b) => b.score - a.score)[0];
    const nextBit = next
      ? ` Next catalog song was ${next.artist || next.title} at ${next.score}.`
      : '';
    return `Mixed page. Picked “${title}”${by}. Score ${winner.score}.${nextBit}${length}${cap}`;
  }
  if (step === 'mixed') return `No catalog song matched. Picked a video.${length}${cap}`;
  return `Picked “${title}”${by}. Score ${winner.score}.${length}${cap}`;
}

function traceRowWhy(row, trace) {
  const missing = Array.isArray(row.missing) ? row.missing.filter(Boolean) : [];
  const source = traceSource(row);
  if (!row.picked && row.score == null && missing.length) {
    const miss = missing.length === 1
      ? `Missing the word “${missing[0]}”.`
      : `Missing the words ${traceWords(missing)}.`;
    return `${source} ${miss}`;
  }
  if (!row.picked && row.skip === 'not official') {
    return `${source} Ignored.`;
  }
  if (row.skip === 'no duration') {
    return `${source} Dropped because it had no length and another song did.`;
  }
  if (row.skip === 'not the song') {
    return `${source} Not the song. A karaoke, cover, or other stand-in was ignored.`;
  }
  let why = traceScoreSentence(row);
  if (row.picked) why = `${why} Picked.`;
  else if (row.skip === 'tie, later row') why = `${why} Same score. An earlier row won.`;
  else if (row.score != null && trace.pickedScore != null && row.score < trace.pickedScore) {
    why = `${why} ${trace.pickedScore - row.score} behind.`;
  }
  return `${source} ${why}`.trim();
}

function traceRowBlock(row, trace) {
  const who = [row.title, row.artist].filter(Boolean).join(' — ') || '(no title)';
  const id = row.videoId
    ? ` <span class="cmd-history__why-id">${escapeHtml(row.videoId)}</span>`
    : '';
  return `<li><p class="cmd-history__why-title">${escapeHtml(who)}${id}</p><p class="cmd-history__why-line">${escapeHtml(traceRowWhy(row, trace))}</p></li>`;
}

function searchTraceBody(trace) {
  const rows = Array.isArray(trace.rows) ? trace.rows : [];
  const winner = rows.find((row) => row.picked);
  const view = Object.assign({}, trace, {
    pickedScore: winner && winner.score != null ? winner.score : null,
  });
  const items = rows.length
    ? rows.map((row) => traceRowBlock(row, view)).join('')
    : '<li>No rows.</li>';
  return `<p class="cmd-history__why-head">${escapeHtml(traceVerdict(trace))}</p><ol class="cmd-history__why-list">${items}</ol>`;
}

function renderCmdHistory(entries) {
  if (!cmdHistoryLog) return;
  const openIds = new Set();
  cmdHistoryLog.querySelectorAll('details.cmd-history__why[open]').forEach((node) => {
    if (node.dataset.id) openIds.add(node.dataset.id);
  });
  if (!entries.length) {
    cmdHistoryLog.innerHTML = '<div class="muted">No commands yet.</div>';
    return;
  }
  cmdHistoryLog.innerHTML = entries.map((e) => {
    const nick = escapeHtml(e.nick || '');
    const cmd = escapeHtml(e.cmd || '');
    const args = e.args ? ` ${escapeHtml(e.args)}` : '';
    let reply = '';
    if (e.reply) {
      const text = escapeHtml(e.reply);
      if (e.trace && Array.isArray(e.trace.rows)) {
        const open = openIds.has(String(e.id)) ? ' open' : '';
        reply = `<div class="cmd-history__reply cmd-history__reply--why"><span class="cmd-history__reply-text">${text}</span><details class="cmd-history__why" data-id="${escapeHtml(String(e.id))}"${open}><summary aria-label="Why this song">${icon('chevron-right')}</summary><div class="cmd-history__why-body">${searchTraceBody(e.trace)}</div></details></div>`;
      } else {
        reply = `<div class="cmd-history__reply">${text}</div>`;
      }
    }
    const p = e.preview || null;
    const outcome = e.ok === true ? 'ok' : e.ok === false ? 'deny' : '';
    const cardClass = outcome
      ? `cmd-history__card cmd-history__card--${outcome}`
      : 'cmd-history__card';
    const rowClass = outcome
      ? `cmd-history__row cmd-history__row--${outcome}`
      : 'cmd-history__row';
    let card = '';
    if (p && (p.title || p.artist || p.thumb || p.url)) {
      const title = escapeHtml(p.title || '');
      const artist = escapeHtml(p.artist || '');
      const meta = [title, artist].filter(Boolean).join(' — ');
      const thumb = safeHttpsUrl(p.thumb);
      const img = thumb
        ? `<img class="cmd-history__thumb" src="${escapeHtml(thumb)}" alt="">`
        : '';
      const inner = `${img}<span class="cmd-history__meta">${meta}</span>`;
      const url = safeHttpsUrl(p.url);
      card = url
        ? `<a class="${cardClass}" href="${escapeHtml(url)}" target="_blank" rel="noopener noreferrer">${inner}</a>`
        : `<div class="${cardClass}">${inner}</div>`;
    }
    return `<div class="${rowClass}">
      <div class="cmd-history__head"><span class="cmd-history__nick">${nick}</span>!${cmd}${args}</div>
      ${card}
      ${reply}
    </div>`;
  }).join('');
}

function chatReplyFallback(key) {
  for (const group of CHAT_REPLY_GROUPS) {
    const row = group.rows.find((item) => item.key === key);
    if (row) return row.fallback;
  }
  return '';
}

function renderChatReplyGroups() {
  if (!chatReplyGroups) return;
  chatReplyGroups.innerHTML = CHAT_REPLY_GROUPS.map((group) => {
    const uses = group.uses.split(' ').map((tok) => `<code>${escapeHtml(tok)}</code>`).join(' ');
    const note = group.note ? `<p class="muted">${escapeHtml(group.note)}</p>` : '';
    const rows = group.rows.map((row) => `<div class="chat-reply-row">
      <label for="chatReply-${row.key}">${escapeHtml(row.label)}</label>
      <input id="chatReply-${row.key}" type="text" data-chat-reply="${row.key}" maxlength="500" value="${escapeHtml(row.fallback)}" />
      <button type="button" data-chat-reset="${row.key}" aria-label="Reset ${escapeHtml(row.label)}">Reset</button>
    </div>`).join('');
    return `<div class="chat-reply-group">
      <h4>${escapeHtml(group.title)}</h4>
      <p class="muted">Uses: ${uses}</p>
      ${note}
      ${rows}
    </div>`;
  }).join('');
}

let loadedChatMessages = null;
let loadedCmdCooldowns = null;

function chatReplyValue(map, key) {
  const stored = typeof map?.[key] === 'string' ? map[key] : '';
  return stored.trim() ? stored : chatReplyFallback(key);
}

function chatReplyFieldsDirty() {
  if (!chatReplyGroups || !loadedChatMessages) return false;
  return [...chatReplyGroups.querySelectorAll('input[data-chat-reply]')].some((input) => {
    return input.value !== chatReplyValue(loadedChatMessages, input.dataset.chatReply);
  });
}

function fillChatReplyFields(map) {
  if (!chatReplyGroups) return;
  const src = map || {};
  chatReplyGroups.querySelectorAll('input[data-chat-reply]').forEach((input) => {
    input.value = chatReplyValue(src, input.dataset.chatReply);
  });
  loadedChatMessages = src;
}

function setChatReplyFeedback(text) {
  if (chatReplyFeedback) chatReplyFeedback.textContent = text;
}

function cmdCooldownValue(map, id, field) {
  const n = Number(map?.[id]?.[field]);
  return Number.isFinite(n) ? n : 0;
}

function cmdCooldownFieldsDirty() {
  if (!cmdCooldownRows || !loadedCmdCooldowns) return false;
  return [...cmdCooldownRows.querySelectorAll('input[data-cmd]')].some((input) => {
    // Compare the typed text. parseInt hid 7.5 and a blank box when the saved
    // value was already the parsed number, so the bar never offered Save.
    return String(input.value).trim() !== String(cmdCooldownValue(loadedCmdCooldowns, input.dataset.cmd, input.dataset.field));
  });
}

function fillCmdCooldownRows(map) {
  if (!cmdCooldownRows) return;
  const src = map || {};
  cmdCooldownRows.innerHTML = CHAT_COMMAND_ROWS.map((row) => {
    const gcd = cmdCooldownValue(src, row.id, 'gcd');
    const ucd = cmdCooldownValue(src, row.id, 'ucd');
    return `<tr>
      <td>${row.aliases}</td>
      <td><input type="number" min="0" step="1" data-cmd="${row.id}" data-field="gcd" value="${gcd}" aria-label="${row.id} GCD seconds" /></td>
      <td><input type="number" min="0" step="1" data-cmd="${row.id}" data-field="ucd" value="${ucd}" aria-label="${row.id} UCD seconds" /></td>
    </tr>`;
  }).join('');
  loadedCmdCooldowns = src;
}

async function loadCommandsPanel() {
  try {
    const [cfgRes, enRes, histRes] = await Promise.all([
      fetch('/api/config'),
      fetch('/cmd/jb/commands'),
      fetch('/api/twitch/history'),
    ]);
    const cfg = await cfgRes.json();
    const en = await enRes.json();
    if (!cfgRes.ok || cfg.exitCode !== 0) {
      throw new Error(cfg.message || 'Unable to load commands');
    }
    if (!cmdCooldownFieldsDirty()) fillCmdCooldownRows(cfg.data?.twitchCommands);
    if (!chatReplyFieldsDirty()) fillChatReplyFields(cfg.data?.chatMessages);
    if (enRes.ok && en.exitCode === 0) {
      setChatCmdsUi(!!en.data?.enabled);
    } else {
      setChatCmdsUi(!!cfg.data?.twitchCommandsEnabled);
    }
    syncSaveBar();
    if (histRes.ok) {
      const hist = await histRes.json();
      if (hist.exitCode === 0) {
        renderCmdHistory(hist.data?.entries || []);
      }
    }
  } catch (err) {
    setCmdFeedback(err.message);
  }
}

if (chatCmdsPill) {
  chatCmdsPill.addEventListener('click', async () => {
    if (!twitchLive.connected) {
      goAdminPage('twitch');
      return;
    }
    const next = !chatCmdsPill.classList.contains('is-on');
    try {
      await setChatCmdsEnabled(next);
    } catch (_) {
      /* keep previous pill state */
    }
  });
}

let volumeBusy = false;
let volumeQueued = null;
let volumePersist = false;
let volumeConfirmed = 100;
let muteBusy = false;
let volumeWaiters = [];

function clampVolume(n) {
  const v = Math.round(Number(n));
  if (!Number.isFinite(v)) return 100;
  return Math.min(100, Math.max(0, v));
}

function setVolumeUi(pct) {
  const v = clampVolume(pct);
  if (volumeSlider) {
    volumeSlider.value = String(v);
    volumeSlider.style.setProperty('--seek', `${v}%`);
  }
  if (volumePill) {
    const label = volumePill.querySelector('.cmd-pill__label');
    if (label) label.textContent = String(v);
    volumePill.title = `Volume ${v}`;
    volumePill.setAttribute('aria-label', `Volume ${v}`);
  }
  if (volumeMute) {
    const muted = v === 0;
    const glyph = muted ? 'volume-off' : 'volume';
    const word = muted ? 'Unmute' : 'Mute';
    volumeMute.setAttribute('aria-label', word);
    const svg = volumeMute.querySelector('svg.icon');
    if (svg && svg.dataset.icon !== glyph) {
      svg.dataset.icon = glyph;
      svg.innerHTML = iconBody(glyph);
    }
  }
}

function placeVolumePopup() {
  if (!volumePopup || !volumePill || volumePopup.hidden) return;
  // .now-playing clips overflow, so the popup is fixed to the pill.
  const rect = volumePill.getBoundingClientRect();
  volumePopup.style.top = `${rect.bottom + 6}px`;
  volumePopup.style.right = `${window.innerWidth - rect.right}px`;
}

function setVolumePopupOpen(open) {
  if (!volumePopup || !volumePill) return;
  volumePopup.hidden = !open;
  volumePill.setAttribute('aria-expanded', open ? 'true' : 'false');
  if (open) placeVolumePopup();
}

function queueVolume(pct, persist) {
  volumeQueued = clampVolume(pct);
  volumePersist = persist === true;
  setVolumeUi(volumeQueued);
  flushVolume();
}

function wakeVolumeWaiters() {
  if (volumeBusy) return;
  const pending = volumeWaiters;
  volumeWaiters = [];
  for (const resolve of pending) resolve();
}

function whenVolumeIdle() {
  if (!volumeBusy) return Promise.resolve();
  return new Promise((resolve) => volumeWaiters.push(resolve));
}

async function flushVolume() {
  if (muteBusy || volumeBusy || volumeQueued == null) return;
  const v = volumeQueued;
  const persist = volumePersist;
  volumeQueued = null;
  volumePersist = false;
  volumeBusy = true;
  try {
    await saveVolume(v, persist);
    if (persist) volumeConfirmed = v;
  } catch (_) {
    // A failed drag post must leave the knob. Snapping it back would make
    // the later change save that snap. A failed settle returns to the saved level.
    if (persist && volumeQueued == null) setVolumeUi(volumeConfirmed);
  }
  volumeBusy = false;
  if (volumeQueued != null && !muteBusy) flushVolume();
  else wakeVolumeWaiters();
}

async function saveVolume(pct, persist) {
  const v = clampVolume(pct);
  const save = persist ? '' : '&save=0';
  await readCommandEnvelope(await fetch(`/cmd/ytmd/volume?volume=${v}${save}`, {
    method: 'POST',
    headers: { Accept: 'application/json' },
  }));
}

async function toggleVolumeMute() {
  // A drag post still in flight would land after mute and undo it.
  if (muteBusy) return;
  muteBusy = true;
  try {
    await whenVolumeIdle();
    if (volumeQueued != null) {
      const v = volumeQueued;
      const persist = volumePersist;
      volumeQueued = null;
      volumePersist = false;
      try {
        await saveVolume(v, persist);
        if (persist) volumeConfirmed = v;
      } catch (_) {
        if (persist && volumeQueued == null) setVolumeUi(volumeConfirmed);
      }
    }
    const payload = await readCommandEnvelope(await fetch('/cmd/ytmd/toggle-mute', {
      method: 'POST',
      headers: { Accept: 'application/json' },
    }));
    const v = clampVolume(payload?.data?.volume);
    volumeConfirmed = v;
    if (volumeQueued == null) setVolumeUi(v);
  } catch (_) {
    // Mute did not move the knob. Snapping back would undo a drag that already posted.
  } finally {
    muteBusy = false;
    if (volumeQueued != null) flushVolume();
  }
}

async function initVolumePill() {
  if (!volumePill) return;
  setVolumeUi(volumeSlider ? volumeSlider.value : volumeConfirmed);
  try {
    const response = await fetch('/api/config');
    const payload = await response.json();
    if (response.ok && payload.exitCode === 0 && !volumeBusy && volumeQueued == null) {
      volumeConfirmed = clampVolume(payload.data?.internalVolume ?? 100);
      setVolumeUi(volumeConfirmed);
    }
  } catch (_) {
    setVolumeUi(100);
  }
  volumePill.addEventListener('click', (event) => {
    event.stopPropagation();
    setVolumePopupOpen(volumePopup?.hidden !== false);
  });
  if (volumeSlider) {
    volumeSlider.addEventListener('input', () => {
      queueVolume(volumeSlider.value, false);
    });
    volumeSlider.addEventListener('change', () => {
      queueVolume(volumeSlider.value, true);
    });
  }
  if (volumeMute) {
    volumeMute.addEventListener('click', (event) => {
      event.stopPropagation();
      toggleVolumeMute();
    });
  }
  window.addEventListener('resize', placeVolumePopup);
  document.addEventListener('scroll', placeVolumePopup, true);
  document.addEventListener('click', (event) => {
    if (!volumePopup || volumePopup.hidden) return;
    if (event.target.closest('.volume-pill-wrap')) return;
    setVolumePopupOpen(false);
  });
}

function commandsDirty() {
  // Boot paints zeros and shipped reply defaults. Those are not the saved
  // draft yet, so the bar stays down until the panel load lands.
  if (!loadedCmdCooldowns || !loadedChatMessages) return false;
  return cmdCooldownFieldsDirty() || chatReplyFieldsDirty() || chatCmdsCheckboxDirty();
}

function commandsDraft() {
  const twitchCommands = {};
  cmdCooldownRows?.querySelectorAll('input[data-cmd]').forEach((input) => {
    const id = input.dataset.cmd;
    if (!twitchCommands[id]) {
      twitchCommands[id] = { gcd: 0, ucd: 0 };
    }
    const n = Number.parseInt(input.value, 10);
    twitchCommands[id][input.dataset.field] = Number.isFinite(n) ? Math.max(0, n) : 0;
  });
  const chatMessages = {};
  chatReplyGroups?.querySelectorAll('input[data-chat-reply]').forEach((input) => {
    chatMessages[input.dataset.chatReply] = input.value;
  });
  return {
    twitchCommands,
    chatMessages,
    twitchCommandsEnabled: Boolean(chatCmdsEnabled?.checked),
  };
}

async function saveCommandsDraft() {
  if (!loadedCmdCooldowns || !loadedChatMessages) {
    throw new Error('Commands are still loading');
  }
  const draft = commandsDraft();
  const response = await fetch('/api/config', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(draft),
  });
  const payload = await response.json();
  if (!response.ok || payload.exitCode !== 0) {
    throw new Error(payload.message || 'Unable to save commands');
  }
  fillCmdCooldownRows(payload.data?.twitchCommands);
  fillChatReplyFields(payload.data?.chatMessages);
  const enabled = typeof payload.data?.twitchCommandsEnabled === 'boolean'
    ? payload.data.twitchCommandsEnabled
    : draft.twitchCommandsEnabled;
  savedChatCmdsEnabled = enabled;
  setChatCmdsUi(enabled);
  setCmdFeedback('');
  setChatReplyFeedback('');
}

function resetCommandsDraft() {
  if (loadedCmdCooldowns) fillCmdCooldownRows(loadedCmdCooldowns);
  if (loadedChatMessages) fillChatReplyFields(loadedChatMessages);
  if (chatCmdsEnabled && savedChatCmdsEnabled != null) {
    chatCmdsEnabled.checked = savedChatCmdsEnabled;
  }
}

if (chatCmdsEnabled) {
  chatCmdsEnabled.addEventListener('change', syncSaveBar);
}

if (chatReplyGroups) {
  chatReplyGroups.addEventListener('click', (event) => {
    const button = event.target.closest('button[data-chat-reset]');
    if (!button) return;
    const key = button.dataset.chatReset;
    const input = chatReplyGroups.querySelector(`input[data-chat-reply="${key}"]`);
    if (input) input.value = chatReplyFallback(key);
    syncSaveBar();
  });
  chatReplyGroups.addEventListener('input', syncSaveBar);
}

if (cmdCooldownRows) {
  cmdCooldownRows.addEventListener('input', syncSaveBar);
}

if (twitchChatForm) {
  twitchChatForm.addEventListener('submit', async (event) => {
    event.preventDefault();
    const message = (twitchChatInput?.value || '').trim();
    if (!message) return;
    try {
      const response = await fetch('/api/twitch/chat', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ message }),
      });
      const payload = await response.json();
      if (!response.ok || payload.exitCode !== 0) {
        throw new Error(payload.message || 'Send failed');
      }
      twitchChatInput.value = '';
      if (chatFormFeedback) chatFormFeedback.textContent = '';
      setTwitchFeedback('');
      await loadTwitchLive();
    } catch (err) {
      if (chatFormFeedback) chatFormFeedback.textContent = err.message;
      setTwitchFeedback(err.message);
    }
  });
}

async function loadSettings() {
  try {
    const response = await fetch('/api/config');
    const payload = await response.json();
    if (!response.ok || payload.exitCode !== 0) {
      throw new Error(payload.message || 'Unable to load settings');
    }
    pendingLeavePage = null;
    savedSettings = snapshotFromConfig(payload.data || {});
    await fillSpeakerDevices(savedSettings.speakerDevice);
    applySettingsSnapshot(savedSettings);
    setSettingsFeedback('');
  } catch (err) {
    setSettingsFeedback(`Failed to load settings: ${err.message}`);
  }
}

function setSettingsFeedback(text) {
  if (settingsFeedback) settingsFeedback.textContent = text;
}

function chipEntries(listEl) {
  if (!listEl) return [];
  return Array.from(listEl.querySelectorAll('li[data-entry]')).map((item) => item.dataset.entry || '');
}

function renderChips(listEl, items, emptyText, onRemove) {
  if (!listEl) return;
  listEl.innerHTML = '';
  if (!items.length) {
    const item = document.createElement('li');
    item.textContent = emptyText;
    listEl.appendChild(item);
    return;
  }
  items.forEach((entry) => {
    const item = document.createElement('li');
    item.dataset.entry = entry;
    // Entries come from Import too; escape so a crafted entry cannot inject markup.
    item.innerHTML = `<span>${escapeHtml(entry)}</span><button type="button" aria-label="Remove ${escapeHtml(entry)}">${icon('x')}</button>`;
    listEl.appendChild(item);
  });
  listEl.querySelectorAll('button').forEach((button) => {
    button.addEventListener('click', () => onRemove(button.closest('li')?.dataset.entry || ''));
  });
}

function getCurrentBlacklist() {
  return chipEntries(blacklistList);
}

function renderBlacklist(items) {
  renderChips(blacklistList, items, 'No blacklist entries yet', removeBlacklistEntry);
}

function getBannedVideos() {
  return chipEntries(bannedVideoList);
}

function renderBannedVideos(items) {
  renderChips(bannedVideoList, items, 'No banned video ids', removeBannedVideo);
}

const OPEN_ON_START = {
  openHome: true,
  openAdmin: false,
  openStage: false,
  openOverlay: false,
  trayToast: true,
};

function fillOpenOnStart(data) {
  for (const [key, fallback] of Object.entries(OPEN_ON_START)) {
    const input = document.getElementById(key);
    if (!input) continue;
    input.checked = typeof data[key] === 'boolean' ? data[key] : fallback;
  }
}

let savedSettings = null;
let pendingLeavePage = null;

function snapshotFromConfig(data) {
  const snap = {
    maxDuration: Number.isFinite(data.maxDuration) ? data.maxDuration : 600,
    maxQueue: Number.isFinite(data.maxQueue) ? data.maxQueue : 0,
    maxPerUser: Number.isFinite(data.maxPerUser) ? data.maxPerUser : 0,
    blacklist: Array.isArray(data.blacklist) ? data.blacklist.filter(Boolean) : [],
    bannedVideoIds: Array.isArray(data.bannedVideoIds) ? data.bannedVideoIds.filter(Boolean) : [],
    playWhenSilent: typeof data.playWhenSilent === 'boolean' ? data.playWhenSilent : true,
    announceNowPlaying: data.announceNowPlaying === true,
    speakerDevice: typeof data.speakerDevice === 'string' ? data.speakerDevice.trim() : '',
  };
  for (const [key, fallback] of Object.entries(OPEN_ON_START)) {
    snap[key] = typeof data[key] === 'boolean' ? data[key] : fallback;
  }
  return snap;
}

function settingsDraft() {
  const draft = {
    maxDuration: Number(maxDurationInput.value) || 600,
    maxQueue: Math.max(0, Number(maxQueueInput?.value) || 0),
    maxPerUser: Math.max(0, Number(maxPerUserInput?.value) || 0),
    blacklist: getCurrentBlacklist().filter(Boolean),
    bannedVideoIds: getBannedVideos().filter(Boolean),
    playWhenSilent: Boolean(document.getElementById('playWhenSilent')?.checked),
    announceNowPlaying: Boolean(document.getElementById('announceNowPlaying')?.checked),
    speakerDevice: String(document.getElementById('speakerDevice')?.value || '').trim(),
  };
  for (const key of Object.keys(OPEN_ON_START)) {
    draft[key] = Boolean(document.getElementById(key)?.checked);
  }
  return draft;
}

function sameSettings(a, b) {
  if (!a || !b || a.maxDuration !== b.maxDuration) return false;
  if (a.maxQueue !== b.maxQueue || a.maxPerUser !== b.maxPerUser) return false;
  if (a.playWhenSilent !== b.playWhenSilent) return false;
  if (a.announceNowPlaying !== b.announceNowPlaying) return false;
  if ((a.speakerDevice || '') !== (b.speakerDevice || '')) return false;
  if (a.blacklist.join('\n') !== b.blacklist.join('\n')) return false;
  if ((a.bannedVideoIds || []).join('\n') !== (b.bannedVideoIds || []).join('\n')) return false;
  return Object.keys(OPEN_ON_START).every((key) => a[key] === b[key]);
}

function settingsNumberDirty(input, saved) {
  if (!input) return false;
  // Compare the typed text. Number('') || fallback hid a blank box when the
  // saved value was already that fallback, so the bar never offered Save.
  return String(input.value).trim() !== String(saved);
}

function settingsDirty() {
  if (!savedSettings) return false;
  if (settingsNumberDirty(maxDurationInput, savedSettings.maxDuration)) return true;
  if (settingsNumberDirty(maxQueueInput, savedSettings.maxQueue)) return true;
  if (settingsNumberDirty(maxPerUserInput, savedSettings.maxPerUser)) return true;
  return !sameSettings(settingsDraft(), savedSettings);
}

// Only the open page can be dirty: leave is blocked until Save or Reset.
function pageDirty() {
  const page = activeAdminPage();
  if (page === 'settings') return settingsDirty();
  if (page === 'commands') return commandsDirty();
  if (page === 'twitch') return twitchDirty();
  if (page === 'youtube') return youtubeDirty();
  if (page === 'seed') return seedDirty();
  return false;
}

function syncSaveBar() {
  const dirty = pageDirty();
  // Undoing the edit, or a live value matching the draft, means the leave
  // the user already asked for can go ahead.
  if (!dirty && pendingLeavePage) followPendingPage();
  const blocking = dirty && Boolean(pendingLeavePage);
  if (!dirty) pendingLeavePage = null;
  if (settingsSaveScrim) settingsSaveScrim.hidden = !blocking;
  if (!settingsSaveBar) return;
  const wasBlocking = settingsSaveBar.classList.contains('is-blocking');
  settingsSaveBar.hidden = !dirty;
  settingsSaveBar.classList.toggle('is-blocking', blocking);
  if (blocking) {
    settingsSaveBar.setAttribute('role', 'dialog');
    settingsSaveBar.setAttribute('aria-modal', 'true');
    settingsSaveBar.setAttribute('aria-labelledby', 'settingsSaveText');
    if (!wasBlocking) settingsSaveButton?.focus();
    return;
  }
  settingsSaveBar.setAttribute('role', 'status');
  settingsSaveBar.removeAttribute('aria-modal');
  settingsSaveBar.removeAttribute('aria-labelledby');
}

// Dim-layer click and Escape keep the draft. Save and Reset are the only ways out of it.
function dismissLeave() {
  pendingLeavePage = null;
  syncSaveBar();
}

settingsSaveScrim?.addEventListener('click', dismissLeave);

document.addEventListener('keydown', (event) => {
  if (!settingsSaveBar?.classList.contains('is-blocking')) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    dismissLeave();
    return;
  }
  if (event.key !== 'Tab') return;
  const nodes = [settingsResetButton, settingsSaveButton].filter(Boolean);
  if (!nodes.length) return;
  event.preventDefault();
  const index = nodes.indexOf(document.activeElement);
  const next = event.shiftKey
    ? nodes[(index <= 0 ? nodes.length : index) - 1]
    : nodes[(index + 1) % nodes.length];
  next.focus();
});

function applySettingsSnapshot(snap) {
  maxDurationInput.value = String(snap.maxDuration);
  if (maxQueueInput) maxQueueInput.value = String(snap.maxQueue || 0);
  if (maxPerUserInput) maxPerUserInput.value = String(snap.maxPerUser || 0);
  renderBlacklist(snap.blacklist);
  renderBannedVideos(snap.bannedVideoIds || []);
  fillOpenOnStart(snap);
  const playWhenSilent = document.getElementById('playWhenSilent');
  if (playWhenSilent) playWhenSilent.checked = Boolean(snap.playWhenSilent);
  const announceNowPlaying = document.getElementById('announceNowPlaying');
  if (announceNowPlaying) announceNowPlaying.checked = Boolean(snap.announceNowPlaying);
  const speakerDevice = document.getElementById('speakerDevice');
  if (speakerDevice) {
    const want = String(snap.speakerDevice || '');
    if (want && ![...speakerDevice.options].some((option) => option.value === want)) {
      const option = document.createElement('option');
      option.value = want;
      option.textContent = want;
      speakerDevice.appendChild(option);
    }
    speakerDevice.value = want;
  }
  syncSaveBar();
}

function followPendingPage() {
  const page = pendingLeavePage;
  pendingLeavePage = null;
  if (!page || page === activeAdminPage()) return;
  if (window.location.hash !== `#${page}`) {
    window.location.hash = page;
    return;
  }
  showAdminPage(page);
}

// Save and Reset capture the pending tab first: a clean draft makes
// syncSaveBar drop it, and the tab click would otherwise be lost.
function afterDraftSaved() {
  const next = pendingLeavePage;
  pendingLeavePage = next;
  followPendingPage();
  syncSaveBar();
}

// syncSaveBar drops a pending tab once the draft matches. Save and Reset
// capture it first so the tab you clicked still opens.
function finishSettingsEdit() {
  const next = pendingLeavePage;
  applySettingsSnapshot(savedSettings);
  pendingLeavePage = next;
  followPendingPage();
}

function holdLeaveNavigation(page) {
  if (!page || page === activeAdminPage()) return false;
  if (!pageDirty()) return false;
  pendingLeavePage = page;
  const here = activeAdminPage();
  if (window.location.hash !== `#${here}`) {
    history.replaceState(null, '', `${location.pathname}${location.search}#${here}`);
  }
  syncSaveBar();
  return true;
}

for (const key of Object.keys(OPEN_ON_START)) {
  document.getElementById(key)?.addEventListener('change', syncSaveBar);
}

maxDurationInput?.addEventListener('input', syncSaveBar);
maxQueueInput?.addEventListener('input', syncSaveBar);
maxPerUserInput?.addEventListener('input', syncSaveBar);
document.getElementById('playWhenSilent')?.addEventListener('change', syncSaveBar);
document.getElementById('announceNowPlaying')?.addEventListener('change', syncSaveBar);
document.getElementById('speakerDevice')?.addEventListener('change', syncSaveBar);

async function fillSpeakerDevices(selected) {
  const select = document.getElementById('speakerDevice');
  if (!select) return;
  // null means a Settings revisit: keep whatever is in the box after the fetch.
  const followLive = selected == null;
  let want = followLive
    ? String(select.value || '').trim()
    : String(selected || '').trim();
  let devices = [];
  try {
    const response = await fetch('/api/audio/devices');
    const payload = await response.json();
    if (response.ok && payload.exitCode === 0 && Array.isArray(payload.data?.devices)) {
      devices = payload.data.devices;
    }
  } catch (_err) {
    devices = [];
  }
  if (followLive) want = String(select.value || '').trim();
  select.innerHTML = '';
  const fallback = document.createElement('option');
  fallback.value = '';
  fallback.textContent = 'Windows default';
  select.appendChild(fallback);
  const seen = new Set(['']);
  devices.forEach((device) => {
    const name = String(device?.name || '').trim();
    if (!name || seen.has(name)) return;
    seen.add(name);
    const option = document.createElement('option');
    option.value = name;
    option.textContent = device.default ? `${name} (Windows default)` : name;
    select.appendChild(option);
  });
  if (want && !seen.has(want)) {
    const option = document.createElement('option');
    option.value = want;
    option.textContent = want;
    select.appendChild(option);
  }
  select.value = want;
}

async function saveSettingsDraft() {
  const draft = settingsDraft();
  const response = await fetch('/api/config', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(draft),
  });
  const payload = await response.json();
  if (!response.ok || payload.exitCode !== 0) {
    throw new Error(payload.message || 'Unable to save settings');
  }
  setSettingsFeedback('');
  savedSettings = snapshotFromConfig(payload.data || {});
  finishSettingsEdit();
}

function addBlacklistEntry() {
  const value = blacklistInput.value.trim();
  if (!value) return;
  const next = [...new Set([...getCurrentBlacklist(), value])];
  blacklistInput.value = '';
  renderBlacklist(next);
  syncSaveBar();
}

function removeBlacklistEntry(value) {
  renderBlacklist(getCurrentBlacklist().filter((entry) => entry !== value));
  syncSaveBar();
}

function addBannedVideo() {
  const value = bannedVideoInput?.value.trim() || '';
  if (!value) return;
  const next = [...new Set([...getBannedVideos(), value])];
  bannedVideoInput.value = '';
  renderBannedVideos(next);
  syncSaveBar();
}

function removeBannedVideo(value) {
  renderBannedVideos(getBannedVideos().filter((entry) => entry !== value));
  syncSaveBar();
}

function setImportFeedback(text) {
  if (importFeedback) {
    importFeedback.textContent = text;
  }
}

async function importConfigFile() {
  const file = importFileInput?.files?.[0];
  if (!file) {
    setImportFeedback('Pick a jukeboks.json or jb2.json file first.');
    return;
  }
  setImportFeedback('Importing…');
  try {
    const text = await file.text();
    const parsed = JSON.parse(text);
    const response = await fetch('/api/config/import', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
      body: JSON.stringify(parsed),
    });
    const payload = await readCommandEnvelope(response);
    const source = payload.data?.source || 'config';
    setImportFeedback(payload.message || `Imported ${source}`);
    loadSettings();
  } catch (err) {
    setImportFeedback(err.message || 'Import failed');
  }
}

if (importConfigButton) {
  importConfigButton.addEventListener('click', importConfigFile);
}

async function loadAboutPanel() {
  if (!aboutVersion) return;
  try {
    const response = await fetch('/health');
    const payload = await response.json();
    const ver = payload.data?.version;
    aboutVersion.textContent = ver ? `version ${ver}` : 'version unknown';
  } catch (err) {
    aboutVersion.textContent = `version unavailable (${err.message})`;
  }
}

addBlacklistButton.addEventListener('click', addBlacklistEntry);
blacklistInput.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    event.preventDefault();
    addBlacklistEntry();
  }
});
document.getElementById('addBannedVideoButton')?.addEventListener('click', addBannedVideo);
bannedVideoInput?.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    event.preventDefault();
    addBannedVideo();
  }
});

async function saveActiveDraft() {
  const page = activeAdminPage();
  if (page === 'settings') {
    await saveSettingsDraft();
    return;
  }
  if (page === 'commands') {
    await saveCommandsDraft();
    return;
  }
  if (page === 'twitch') {
    await saveTwitchDraft();
    return;
  }
  if (page === 'youtube') {
    await saveYoutubeDraft();
    return;
  }
  if (page === 'seed') {
    await saveSeedDraft();
  }
}

function resetActiveDraft() {
  const page = activeAdminPage();
  if (page === 'settings') {
    if (!savedSettings) return;
    finishSettingsEdit();
    return;
  }
  if (page === 'commands') {
    resetCommandsDraft();
    return;
  }
  if (page === 'twitch') {
    resetTwitchDraft();
    return;
  }
  if (page === 'youtube') {
    resetYoutubeDraft();
    return;
  }
  if (page === 'seed') {
    resetSeedDraft();
  }
}

function setActiveSaveFeedback(err) {
  const page = activeAdminPage();
  if (page === 'settings') {
    setSettingsFeedback(`Failed to save settings: ${err.message}`);
    return;
  }
  if (page === 'commands') {
    setCmdFeedback(err.message);
    setChatReplyFeedback(err.message);
    return;
  }
  if (page === 'twitch') {
    setTwitchFeedback(err.message);
    return;
  }
  if (page === 'youtube') {
    setYoutubeFeedback(err.message);
    return;
  }
  if (page === 'seed' && seedInputFeedback) {
    seedInputFeedback.textContent = err.message;
  }
}

let saveDraftBusy = false;

settingsSaveButton?.addEventListener('click', async () => {
  if (saveDraftBusy) return;
  saveDraftBusy = true;
  const next = pendingLeavePage;
  try {
    await saveActiveDraft();
    pendingLeavePage = next;
    afterDraftSaved();
  } catch (err) {
    setActiveSaveFeedback(err);
  } finally {
    saveDraftBusy = false;
  }
});

settingsResetButton?.addEventListener('click', () => {
  // A Save still in flight would write after Reset and put the draft back.
  if (saveDraftBusy) return;
  const next = pendingLeavePage;
  resetActiveDraft();
  pendingLeavePage = next;
  afterDraftSaved();
});

runButton.addEventListener('click', runCommand);
copyButton.addEventListener('click', async () => {
  try {
    await copyText(urlInput.value, urlInput);
    copyButton.innerHTML = icon('check');
    copyButton.setAttribute('aria-label', 'Copied');
    window.setTimeout(() => {
      copyButton.innerHTML = icon('copy');
      copyButton.setAttribute('aria-label', 'Copy');
    }, 1200);
  } catch (err) {
    copyButton.innerHTML = icon('alert-circle');
    copyButton.setAttribute('aria-label', 'Copy failed');
  }
});
let playbackState = {
  isPaused: true,
  loading: false,
  position: 0,
  duration: 0,
  title: '',
  artist: '',
  videoId: '',
  hasSong: false,
  queue: [],
  queueStatus: 'empty', // ok | empty | error | unavailable
};
let queueRefreshToken = 0;
// Last queue snapshot painted. A late GET with a smaller rev is ignored.
let queueRev = 0;
// Song event for a row the list does not have yet. Applied with that snapshot.
let songAheadOfQueue = null;
// Video ids in paint order. Same keys means the track index moved, not the rows.
let queueRowKeys = '';
let nowPlayingRefreshToken = 0;
let previousQueueExpanded = readShowPrevious();
let previousQueueRendered = false;
let queueActionFeedback = null;
let queueActionFeedbackTimer = null;
let queueDragActive = false;
let queueDragFromIndex = null;
let queueDragFromVideoId = '';
let queueMoveInFlight = false;
let queuePaintPending = false;
let queueRefreshDebounceTimer = null;
let holdPaused = null;
let holdUntil = 0;
let holdExpireTimer = null;
let progressPointerDown = false;
// Position before a drag. A cancel puts the bar back here instead of playing the scrub.
let scrubOrigin = null;
let ignoreSeekChange = false;
// Video that owned the seek track when the drag started. A later row must not inherit that scrub.
let scrubVideoId = '';
// True after loading hid the seek track mid-drag. Cleared when the seek fill returns.
let seekDroppedForLoad = false;
let seekHoldTarget = null;
let seekHoldUntil = 0;
// Last server position rejected while a seek is held. Applied if the hold expires.
let seekHoldServer = null;
// Wall time of the last position write. The bar adds elapsed from here between song events.
let playheadBaseMs = 0;
// False after a held frame, so the next running frame does not bank the pause.
let playheadRunning = false;
let lastSeekSeconds = null;
let lastSeekAt = 0;

// A click holds this state so a late song event cannot flip it back.
const PLAYBACK_HOLD_MS = 2500;
const SEEK_CATCHUP_S = 0.4;

function mayApplyPosition(next) {
  if (progressPointerDown) return false;
  if (seekHoldTarget == null) return true;
  if (Date.now() >= seekHoldUntil) {
    seekHoldTarget = null;
    seekHoldServer = null;
    return true;
  }
  if (Math.abs(next - seekHoldTarget) <= SEEK_CATCHUP_S) {
    seekHoldTarget = null;
    seekHoldServer = null;
    return true;
  }
  seekHoldServer = next;
  return false;
}

function expireSeekHold() {
  if (progressPointerDown) return;
  if (seekHoldTarget == null || Date.now() < seekHoldUntil) return;
  seekHoldTarget = null;
  if (seekHoldServer == null) return;
  setPlayhead(seekHoldServer);
  seekHoldServer = null;
  updateProgressBar();
}

// Pause, loading, a drag, and a seek the server has not caught hold the clock.
function playheadHeld() {
  return progressPointerDown
    || seekHoldTarget != null
    || playbackState.isPaused
    || playbackState.loading
    || !playbackState.hasSong;
}

function setPlayhead(position) {
  playbackState.position = Math.max(0, Number(position) || 0);
  playheadBaseMs = performance.now();
}

function startPlayhead() {
  const tick = () => {
    expireSeekHold();
    if (playheadHeld()) {
      playheadRunning = false;
    } else if (!playheadRunning) {
      playheadBaseMs = performance.now();
      playheadRunning = true;
    } else {
      let next = playbackState.position + (performance.now() - playheadBaseMs) / 1000;
      if (playbackState.duration > 0) next = Math.min(playbackState.duration, next);
      setPlayhead(next);
      updateProgressBar();
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

function holdPlayback(paused) {
  holdPaused = Boolean(paused);
  holdUntil = Date.now() + PLAYBACK_HOLD_MS;
  window.clearTimeout(holdExpireTimer);
  holdExpireTimer = window.setTimeout(() => {
    holdPaused = null;
    holdUntil = 0;
  }, PLAYBACK_HOLD_MS);
}

function playbackHoldLive() {
  if (holdPaused === null) return false;
  if (Date.now() >= holdUntil) {
    holdPaused = null;
    return false;
  }
  return true;
}

function clearPlaybackHold() {
  holdPaused = null;
  holdUntil = 0;
  window.clearTimeout(holdExpireTimer);
}

function wsMaySetPaused(paused) {
  if (!playbackHoldLive()) return true;
  if (holdPaused === Boolean(paused)) {
    clearPlaybackHold();
    return true;
  }
  return false;
}

// One follow-up read: track change, or a drag still in progress.
function scheduleQueueRefreshFromWS(delayMs = 800) {
  window.clearTimeout(queueRefreshDebounceTimer);
  queueRefreshDebounceTimer = window.setTimeout(() => {
    refreshQueueFromProxy(false);
  }, delayMs);
}

// A blip retries once. Another failure stops, so a down player cannot poll.
function retryQueueOnce() {
  window.clearTimeout(queueRefreshDebounceTimer);
  queueRefreshDebounceTimer = window.setTimeout(() => {
    refreshQueueFromProxy(true);
  }, 1200);
}

const iconBodies = new Map();

function iconBody(name) {
  let body = iconBodies.get(name);
  if (body == null) {
    const sym = document.getElementById(name);
    body = sym ? sym.innerHTML : '';
    iconBodies.set(name, body);
  }
  return body;
}

function icon(name) {
  return `<svg class="icon" data-icon="${name}" viewBox="0 0 24 24" aria-hidden="true">${iconBody(name)}</svg>`;
}

function fillIcons(root = document) {
  root.querySelectorAll('svg.icon[data-icon]').forEach((svg) => {
    if (svg.querySelector('path')) return;
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.innerHTML = iconBody(svg.dataset.icon);
  });
}

fillIcons();

// Copy in the click itself: clipboard.writeText() is async and loses the
// user gesture, and it throws if the document is not focused (OBS dock).
async function copyText(text, input) {
  if (input) {
    try {
      input.focus();
      input.select();
      if (document.execCommand('copy')) return;
    } catch (_) {
      /* fall through */
    }
  }
  window.focus();
  if (navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(text);
    return;
  }
  throw new Error('copy failed');
}

function setPlayGlyph(paused) {
  if (!playState) return;
  const name = paused ? 'player-pause' : 'player-play';
  playState.setAttribute('aria-label', paused ? 'Paused' : 'Playing');
  if (playState.querySelector('[data-icon]')?.dataset.icon === name) return;
  playState.innerHTML = icon(name);
}

function escapeHtml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function refreshPlaybackFromProxyIfNeeded() {
  // LiveSource OPEN and EventSource OPEN are both 1. Song comes from the stream.
  if (!adminEvents || adminEvents.readyState !== 1) {
    refreshNowPlayingFromProxy();
  }
}

function stopAdminEvents() {
  if (adminEvents) {
    adminEvents.close();
    adminEvents = null;
  }
}

function snapshotAdminLive() {
  refreshPlaybackFromProxyIfNeeded();
  if (activeAdminPage() === 'queue') {
    refreshQueueFromProxy();
  } else if (activeAdminPage() === 'seed') {
    loadSeedPanel();
  } else if (activeAdminPage() === 'commands') {
    loadCommandsPanel();
  }
  loadTwitchLive();
  refreshChatCmdsPill();
}

function onAdminEvent(kind, handler) {
  if (!adminEvents) return;
  adminEvents.addEventListener(kind, (event) => {
    try {
      handler(JSON.parse(event.data || '{}'));
    } catch (err) {
      console.error(`Failed to parse ${kind} event`, err);
    }
  });
}

function startAdminEvents() {
  stopAdminEvents();
  adminEvents = window.JB2Live ? window.JB2Live.open('/api/events') : new EventSource('/api/events');
  adminEvents.onopen = () => {
    snapshotAdminLive();
  };
  onAdminEvent('twitch', (data) => {
    renderTwitchStatus(data);
  });
  onAdminEvent('chat', (data) => {
    if (activeAdminPage() !== 'chat') return;
    renderTwitchChat(data.messages || []);
  });
  onAdminEvent('seed', () => {
    if (activeAdminPage() === 'seed') loadSeedPanel();
  });
  onAdminEvent('commands', (data) => {
    if (typeof data.enabled === 'boolean') {
      setChatCmdsUi(data.enabled);
    } else {
      refreshChatCmdsPill();
    }
    // A config save also emits commands. Reloading the panel would wipe
    // unsaved cooldown and Chat replies edits.
  });
  onAdminEvent('cmdHistory', (data) => {
    if (activeAdminPage() !== 'commands') return;
    renderCmdHistory(data.entries || []);
  });
  onAdminEvent('queue', (data) => {
    if (data?.refresh) {
      scheduleQueueRefreshFromWS(0);
      return;
    }
    applyAdminQueue(data);
  });
  onAdminEvent('song', (data) => {
    // A late GET /now or song/get must not paint over this event.
    nowPlayingRefreshToken += 1;
    // `paused` on this event is the play state. A quiet playhead is not a pause.
    applySongPayload(data);
    const paused = Boolean(data.paused);
    if (paused && !youtubeStatusOnPause) loadYoutubePanel();
    youtubeStatusOnPause = paused;
  });
}

function resumeAdminLive() {
  snapshotAdminLive();
  connectNowPlaying();
  if (!adminEvents) startAdminEvents();
  updateCurrentMetaMarquee();
}

function setAdminPaused(isPaused) {
  const next = Boolean(isPaused);
  if (playbackState.isPaused === next) {
    if (playbackState.hasSong) {
      setPlayGlyph(next);
    }
    updatePlaybackButtons();
    return;
  }
  playbackState.isPaused = next;
  if (playbackState.hasSong) {
    setPlayGlyph(next);
  }
  updatePlaybackButtons();
}

function applyPositionFromWS(position) {
  const next = Math.max(0, Number(position) || 0);
  if (!mayApplyPosition(next)) return;
  setPlayhead(next);
  currentTime.textContent = formatTime(playbackState.position);
  updateProgressBar();
}

function resolveIsPaused(...candidates) {
  for (const obj of candidates) {
    if (obj && typeof obj.isPlaying === 'boolean') return !obj.isPlaying;
  }
  for (const obj of candidates) {
    if (obj && typeof obj.isPaused === 'boolean') return obj.isPaused;
  }
  return null;
}

function applyPlayerStateFromWS(data) {
  const isPaused = resolveIsPaused(data);
  if (isPaused === null) return;
  if (wsMaySetPaused(isPaused)) {
    setAdminPaused(isPaused);
  }
  if (data.position != null) {
    const next = Math.max(0, Number(data.position) || 0);
    if (!mayApplyPosition(next)) return;
    setPlayhead(next);
    currentTime.textContent = formatTime(playbackState.position);
    updateProgressBar();
  }
}

async function readCommandEnvelope(response) {
  let payload = null;
  try {
    payload = await response.json();
  } catch (_) {
    payload = null;
  }

  if (!response.ok) {
    if (response.status === 404 && response.url.includes('/api/seed')) {
      throw new Error('Seed API not found — restart jukeboks (just run) to load the latest server');
    }
    const message = payload?.message || `status ${response.status}`;
    throw new Error(message);
  }

  if (payload && typeof payload.exitCode === 'number' && payload.exitCode !== 0) {
    throw new Error(payload.message || 'Command failed');
  }

  return payload;
}

function readShowPrevious() {
  try {
    return localStorage.getItem(PREVIOUS_OPEN_KEY) === '1';
  } catch (_) {
    return false;
  }
}

function writeShowPrevious(on) {
  try {
    if (on) localStorage.setItem(PREVIOUS_OPEN_KEY, '1');
    else localStorage.removeItem(PREVIOUS_OPEN_KEY);
  } catch (_) {
    /* private mode */
  }
  if (showPreviousInput) showPreviousInput.checked = Boolean(on);
}

function revealCurrentSong() {
  if (!previousQueueExpanded) return;
  const page = document.getElementById('page-queue');
  if (!page?.classList.contains('active')) return;
  const row = queueList?.querySelector('#queue-now');
  if (!row) return;
  const r = row.getBoundingClientRect();
  const p = page.getBoundingClientRect();
  if (r.top >= p.top && r.bottom <= p.bottom) return;
  row.scrollIntoView({ block: 'center', inline: 'nearest' });
}

function setPreviousQueueExpanded(expanded, button = null, sublist = null) {
  previousQueueExpanded = Boolean(expanded);
  if (button) {
    const label = previousQueueExpanded ? 'Hide previous' : 'Previous';
    button.innerHTML = `${icon(previousQueueExpanded ? 'chevron-up' : 'chevron-right')}<span>${label}</span>`;
    button.setAttribute('aria-expanded', previousQueueExpanded ? 'true' : 'false');
  }
  if (sublist) {
    sublist.classList.toggle('is-collapsed', !previousQueueExpanded);
    sublist.hidden = !previousQueueExpanded;
    sublist.setAttribute('data-expanded', previousQueueExpanded ? 'true' : 'false');
  }
}

function syncPreviousToggle(hasPrevious) {
  if (!previousToggle) return;
  previousToggle.hidden = !hasPrevious;
  if (!hasPrevious) return;
  setPreviousQueueExpanded(previousQueueExpanded, previousToggle, null);
}

function handleQueueToggle(event) {
  const button = event.target.closest('[data-toggle="previous"]');
  if (!button) return;
  event.preventDefault();
  // Flip the flag, not the DOM. A stale hidden attribute used to eat clicks.
  setPreviousQueueExpanded(!previousQueueExpanded, previousToggle, null);
  writeShowPrevious(previousQueueExpanded);
  renderQueue();
  if (previousQueueExpanded) requestAnimationFrame(revealCurrentSong);
}

function shouldHandleQueueAction(event) {
  return Boolean(event.target.closest('[data-queue-action]'));
}

function setQueueActionFeedback(message, kind = 'success') {
  queueActionFeedback = { message: String(message || ''), kind };
  renderQueue();

  if (queueActionFeedbackTimer) {
    window.clearTimeout(queueActionFeedbackTimer);
  }
  const ttl = kind === 'error' ? 4000 : 1400;
  queueActionFeedbackTimer = window.setTimeout(() => {
    queueActionFeedback = null;
    renderQueue();
  }, ttl);
}

function resetQueueActionButtonState(button, action) {
  if (!button) return;
  button.classList.remove('is-pending', 'is-success', 'is-error');
  button.disabled = false;
  button.innerHTML = icon(action === 'delete' ? 'x' : 'player-play');
}

async function handleQueueItemAction(event) {
  const button = event.target.closest('[data-queue-action]');
  if (!button) return;

  const action = button.dataset.queueAction;
  const queueIndex = Number(button.dataset.queueIndex);
  const videoId = button.dataset.videoId || '';
  if (!Number.isFinite(queueIndex)) return;

  event.preventDefault();

  button.classList.add('is-pending');
  button.disabled = true;

  const path = action === 'delete'
    ? `/cmd/ytmd/queue/${queueIndex}/delete`
    : '/cmd/ytmd/queue/patch';
  const method = action === 'delete' ? 'DELETE' : 'PATCH';
  const init = {
    method,
    headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
  };

  init.body = JSON.stringify(action === 'delete'
    ? { videoId }
    : { index: queueIndex, videoId });

  try {
    await readCommandEnvelope(await fetch(path, init));

    button.classList.remove('is-pending');
    button.classList.add('is-success');
    button.innerHTML = icon('check');
    // Play-start copy lives in the dock while loading. A queue toast would jump the rows.
    if (action === 'delete') setQueueActionFeedback('Deleted queue item', 'success');
  } catch (err) {
    button.classList.remove('is-pending');
    button.classList.add('is-error');
    button.innerHTML = icon('alert-circle');
    setQueueActionFeedback(err?.message || (action === 'delete' ? 'Unable to delete queue item' : 'Unable to start queue item'), 'error');
    console.error('Queue action failed', err);
  } finally {
    window.setTimeout(() => {
      resetQueueActionButtonState(button, action);
    }, 900);
  }
}

async function handleClearQueue() {
  if (!clearQueueButton) return;
  if (!await confirmInApp('Stop playback and clear the queue?', 'Clear')) {
    return;
  }

  clearQueueButton.disabled = true;
  try {
    const payload = await readCommandEnvelope(await fetch('/cmd/ytmd/queue/delete', {
      method: 'DELETE',
      headers: { Accept: 'application/json' },
    }));
    // The reply is the empty snapshot. Paint it before the toast, which renders again.
    // A miss waits for the follow-up read so the toast does not land on the old rows.
    if (!applyAdminQueue(payload?.data)) {
      await refreshQueueFromProxy();
    }
    setQueueActionFeedback('Queue cleared', 'success');
    if (!adminEvents || adminEvents.readyState !== EventSource.OPEN) {
      refreshNowPlayingFromProxy();
    }
  } catch (err) {
    setQueueActionFeedback(err?.message || 'Unable to clear queue', 'error');
    console.error('Clear queue failed', err);
  } finally {
    clearQueueButton.disabled = false;
  }
}

async function moveQueueItem(fromIndex, toIndex, fromVideoId, toVideoId) {
  if (!Number.isFinite(fromIndex) || !Number.isFinite(toIndex) || fromIndex === toIndex) {
    return;
  }
  if (queueMoveInFlight) {
    return;
  }

  queueMoveInFlight = true;
  if (queueList) {
    queueList.classList.add('is-reordering');
  }

  try {
    await readCommandEnvelope(await fetch(`/cmd/ytmd/queue/${fromIndex}/patch`, {
      method: 'PATCH',
      headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
      body: JSON.stringify({ toIndex, videoId: fromVideoId || '', toVideoId: toVideoId || '' }),
    }));
    setQueueActionFeedback('Moved queue item', 'success');
  } catch (err) {
    setQueueActionFeedback(err?.message || 'Unable to move queue item', 'error');
    console.error('Queue move failed', err);
    refreshQueueFromProxy();
  } finally {
    queueMoveInFlight = false;
    if (queueList) {
      queueList.classList.remove('is-reordering');
    }
    flushQueuePaint();
  }
}

function clearQueueDropTargets() {
  if (!queueList) return;
  queueList.querySelectorAll('.queue-item.is-drop-target').forEach((el) => {
    el.classList.remove('is-drop-target');
  });
}

function clearQueueDragState() {
  queueDragActive = false;
  queueDragFromIndex = null;
  queueDragFromVideoId = '';
  document.body.classList.remove('is-queue-dragging');
  if (!queueList) return;
  queueList.querySelectorAll('.queue-item.is-dragging').forEach((el) => {
    el.classList.remove('is-dragging');
  });
  clearQueueDropTargets();
}

function setQueueDropTarget(item) {
  clearQueueDropTargets();
  if (!item) return;
  const toIndex = Number(item.dataset.queueIndex);
  if (Number.isFinite(toIndex) && toIndex !== queueDragFromIndex) {
    item.classList.add('is-drop-target');
  }
}

function bindQueueDragDrop() {
  if (!queueList || queueList.dataset.dndBound === '1') return;
  queueList.dataset.dndBound = '1';

  queueList.addEventListener('dragstart', (event) => {
    const handle = event.target.closest('.queue-drag-handle');
    const item = event.target.closest('.queue-item[data-queue-draggable="true"]');
    if (!handle || !item || !queueList.contains(item)) {
      event.preventDefault();
      return;
    }
    const fromIndex = Number(item.dataset.queueIndex);
    if (!Number.isFinite(fromIndex)) {
      event.preventDefault();
      return;
    }
    queueDragActive = true;
    queueDragFromIndex = fromIndex;
    queueDragFromVideoId = item.dataset.videoId || '';
    item.classList.add('is-dragging');
    document.body.classList.add('is-queue-dragging');
    event.dataTransfer.effectAllowed = 'move';
    event.dataTransfer.setData('text/plain', String(fromIndex));
  });

  queueList.addEventListener('dragover', (event) => {
    const target = event.target.closest('.queue-item[data-queue-draggable="true"]');
    if (!target || !queueList.contains(target)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'move';
    setQueueDropTarget(target);
  });

  queueList.addEventListener('drop', async (event) => {
    const target = event.target.closest('.queue-item[data-queue-draggable="true"]');
    if (!target || !queueList.contains(target)) return;
    event.preventDefault();
    const fromIndex = queueDragFromIndex;
    const fromVideoId = queueDragFromVideoId;
    const toIndex = Number(target.dataset.queueIndex);
    const toVideoId = target.dataset.videoId || '';
    clearQueueDragState();
    if (Number.isFinite(fromIndex) && Number.isFinite(toIndex) && fromIndex !== toIndex) {
      await moveQueueItem(fromIndex, toIndex, fromVideoId, toVideoId);
    } else {
      scheduleQueueRefreshFromWS(0);
    }
  });

  queueList.addEventListener('dragend', () => {
    const wasDragging = queueDragActive;
    clearQueueDragState();
    flushQueuePaint();
    if (wasDragging && !queueMoveInFlight) {
      scheduleQueueRefreshFromWS(0);
    }
  });
}

if (queueList) {
  queueList.addEventListener('click', (event) => {
    if (shouldHandleQueueAction(event)) {
      handleQueueItemAction(event);
    }
  });
  bindQueueDragDrop();
}

if (previousToggle) {
  previousToggle.addEventListener('click', handleQueueToggle);
  // Opening Previous inside dragstart shifts the row under the pointer and drops the drag.
  // Hover the toggle instead: the list opens, and a drop on the toggle parks at the top.
  previousToggle.addEventListener('dragover', (event) => {
    if (!Number.isFinite(queueDragFromIndex)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'move';
    if (!previousQueueExpanded) {
      const sublist = queueList?.querySelector('[data-previous-list]');
      if (sublist) {
        setPreviousQueueExpanded(true, previousToggle, sublist);
      }
    }
  });
  previousToggle.addEventListener('drop', async (event) => {
    if (!Number.isFinite(queueDragFromIndex)) return;
    event.preventDefault();
    const fromIndex = queueDragFromIndex;
    const fromVideoId = queueDragFromVideoId;
    clearQueueDragState();
    if (fromIndex !== 0) {
      await moveQueueItem(fromIndex, 0, fromVideoId, '');
    }
  });
}

if (clearQueueButton) {
  clearQueueButton.addEventListener('click', () => {
    handleClearQueue();
  });
}

function formatTime(seconds) {
  const totalSeconds = Number.isFinite(seconds) ? Math.max(0, Math.floor(seconds)) : 0;
  const mins = String(Math.floor(totalSeconds / 60)).padStart(2, '0');
  const secs = String(totalSeconds % 60).padStart(2, '0');
  return `${mins}:${secs}`;
}

function getCurrentMetaTrack() {
  if (!currentMeta) return null;

  let track = currentMeta.querySelector('.now-playing__headline-track');
  if (track) {
    return track;
  }

  track = document.createElement('span');
  track.className = 'now-playing__headline-track';
  track.textContent = currentMeta.textContent || '';
  currentMeta.textContent = '';
  currentMeta.appendChild(track);
  return track;
}

function setCurrentMetaText(value) {
  const track = getCurrentMetaTrack();
  if (!track) return;
  track.textContent = value;
}

function getCurrentMetaText() {
  const track = getCurrentMetaTrack();
  return track ? track.textContent || '' : '';
}

function updateCurrentMetaMarquee() {
  if (!currentMeta || !currentHeadline) return;
  const currentMetaTrack = getCurrentMetaTrack();
  if (!currentMetaTrack) return;

  currentMeta.classList.remove('is-marquee');
  currentMeta.style.removeProperty('--marquee-distance');

  window.requestAnimationFrame(() => {
    const marqueeEndPadding = 24;
    const availableWidth = currentHeadline.clientWidth;
    const textWidth = currentMetaTrack.scrollWidth;
    const overflowWidth = textWidth - availableWidth;

    if (overflowWidth > 4) {
      currentMeta.style.setProperty('--marquee-distance', `${overflowWidth + marqueeEndPadding}px`);
      currentMeta.classList.add('is-marquee');
    }
  });
}

function updatePlaybackButtons() {
  const isPlayingNow = playbackState.hasSong && !playbackState.isPaused;
  if (playerButtons.play && playerButtons.pause) {
    // Highlight the action available: Pause while playing, Play while paused.
    playerButtons.play.classList.toggle('is-active', playbackState.hasSong && playbackState.isPaused);
    playerButtons.pause.classList.toggle('is-active', isPlayingNow);
  }
  if (compactPlay) {
    const name = isPlayingNow ? 'player-pause' : 'player-play';
    compactPlay.setAttribute('aria-label', isPlayingNow ? 'Pause' : 'Play');
    if (compactPlay.querySelector('[data-icon]')?.dataset.icon !== name) {
      compactPlay.innerHTML = icon(name);
    }
  }
  document.body.classList.toggle('is-playing', isPlayingNow);
}

function updateProgressBar() {
  // loading is already on playbackState from song / now. No second flag.
  const loading = Boolean(playbackState.loading);
  if (progressPointerDown && loading) {
    // Drop the drag. A later change must not seek the row that is still opening.
    progressPointerDown = false;
    scrubOrigin = null;
    ignoreSeekChange = true;
    seekDroppedForLoad = true;
  }
  if (progressBar) {
    progressBar.hidden = loading;
    progressBar.disabled = loading;
  }
  if (playBusy) playBusy.hidden = !loading;
  // Same loading flag as the busy bar. Stays until that row is audible.
  if (playStatus) playStatus.hidden = !loading;
  if (loading) {
    currentTime.textContent = formatTime(playbackState.position);
    totalTime.textContent = formatTime(playbackState.duration);
    return;
  }
  // Keyboard seek must work again. A leftover change from the dropped drag is
  // ignored by scrubVideoId if the row already changed. Do not clear a cancelScrub ignore.
  if (seekDroppedForLoad) {
    seekDroppedForLoad = false;
    ignoreSeekChange = false;
  }
  const maxDuration = Math.max(1, playbackState.duration || 100);
  // Writing .value mid-drag cancels the thumb on WebKit. Paint fill from the live range.
  const live = progressPointerDown
    ? (Number(progressBar.value) || 0)
    : (playbackState.position || 0);
  const position = Math.min(maxDuration, live);
  if (!progressPointerDown) {
    progressBar.max = String(maxDuration);
    progressBar.value = String(position);
  }
  progressBar.style.setProperty('--seek', `${(position / maxDuration) * 100}%`);
  // A missing duration used to pin the label at the fake 100s scale.
  currentTime.textContent = formatTime(playbackState.duration > 0 || progressPointerDown ? position : live);
  totalTime.textContent = formatTime(playbackState.duration);
}

function setQueueCount(count) {
  if (!queueCount) return;
  queueCount.textContent = `(${count})`;
}


function queueArtistName(item) {
  const a = String(item?.artist || item?.artistName || '').trim();
  if (!a || /^(song|video|music|single|ep|album|artist|playlist)$/i.test(a)) {
    return '';
  }
  return a;
}

function queueSongLabel(item) {
  const name = [queueArtistName(item), item?.title].filter(Boolean).join(' - ');
  return name || 'Untitled';
}

// Chat: user and their name. Seed: plant. Panel: dashboard. Streamer.bot: nothing.
function queueMark(item) {
  const by = String(item?.requester || '').trim();
  if (by) return { glyph: 'user', name: by };
  if (item?.role === 'seed') return { glyph: 'plant', name: '' };
  if (item?.panel) return { glyph: 'layout-dashboard', name: '' };
  return { glyph: '', name: '' };
}

function queueMarkMarkup(item) {
  const mark = queueMark(item);
  const glyph = mark.glyph
    ? `<span class="queue-mark" data-icon="${mark.glyph}" aria-hidden="true">${icon(mark.glyph)}</span>`
    : '';
  const who = mark.name ? `<span class="queue-who">${escapeHtml(mark.name)}</span>` : '';
  return glyph + who;
}

function syncQueueMark(row, item) {
  const mark = queueMark(item);
  const line = row.querySelector('.queue-row');
  if (!line) return;
  let glyph = line.querySelector('.queue-mark');
  if (mark.glyph) {
    if (!glyph) {
      glyph = document.createElement('span');
      glyph.className = 'queue-mark';
      glyph.setAttribute('aria-hidden', 'true');
      const play = line.querySelector('.queue-action-btn--play');
      if (play) play.after(glyph);
      else line.prepend(glyph);
    }
    if (glyph.dataset.icon !== mark.glyph) {
      glyph.dataset.icon = mark.glyph;
      glyph.innerHTML = icon(mark.glyph);
    }
  } else if (glyph) {
    glyph.remove();
  }
  let who = line.querySelector('.queue-who');
  if (mark.name) {
    if (!who) {
      who = document.createElement('span');
      who.className = 'queue-who';
      const meta = line.querySelector('.queue-meta');
      if (meta) meta.before(who);
    }
    if (who.textContent !== mark.name) who.textContent = mark.name;
  } else if (who) {
    who.remove();
  }
}

function renderQueue() {
  if (!queueList) return;
  // A toast or a track change during a drag waits. dragend / the move flush paints it.
  if (queueDragActive || queueMoveInFlight) {
    queuePaintPending = true;
    return;
  }

  const feedbackMarkup = queueActionFeedback
    ? `<div class="queue-feedback queue-feedback--${escapeHtml(queueActionFeedback.kind)}">${escapeHtml(queueActionFeedback.message)}</div>`
    : '';

  if (playbackState.queueStatus === 'unavailable') {
    syncPreviousToggle(false);
    setQueueCount(0);
    queueRowKeys = '';
    queueList.innerHTML = `${feedbackMarkup}<div class="queue-empty-state">Queue unavailable. Check that JB2 is playing.</div>`;
    return;
  }

  if (playbackState.queueStatus === 'error') {
    syncPreviousToggle(false);
    setQueueCount(0);
    queueRowKeys = '';
    queueList.innerHTML = `${feedbackMarkup}<div class="queue-empty-state">Unable to load queue. Retrying…</div>`;
    return;
  }

  if (!playbackState.queue?.length || playbackState.queueStatus === 'empty') {
    syncPreviousToggle(false);
    setQueueCount(0);
    queueRowKeys = '';
    queueList.innerHTML = `${feedbackMarkup}<div class="queue-empty-state">Queue is empty.</div>`;
    return;
  }

  const visibleQueueItems = playbackState.queue.filter((item) => item && (item.title || item.artist || item.videoId));
  // ponytail: nth copy of a video id. Unique ids keep their node across a reorder.
  const seenId = new Map();
  const keyOf = new Map();
  for (const item of visibleQueueItems) {
    const id = item.videoId || '';
    const n = seenId.get(id) || 0;
    seenId.set(id, n + 1);
    keyOf.set(item, `${n}:${id}`);
  }
  const previousItems = visibleQueueItems.filter((item) => item.kind === 'previous');
  const currentItem = visibleQueueItems.find((item) => item.kind === 'current');
  const nextItems = visibleQueueItems.filter((item) => item.kind === 'next');
  const previousExpanded = previousItems.length > 0 && previousQueueExpanded;

  const buildItem = (item, kind) => {
    const displayText = escapeHtml(queueSongLabel(item));
    const classes = [`queue-item`, kind === 'current' ? 'is-current' : '', kind === 'previous' ? 'is-previous' : ''].filter(Boolean).join(' ');
    const currentId = kind === 'current' ? ' id="queue-now"' : '';
    const queueIndex = Number.isFinite(item?.queueIndex) ? item.queueIndex : '';
    const videoId = escapeHtml(item?.videoId || '');
    const actionsDisabled = !Number.isFinite(item?.queueIndex);
    const canDrag = Number.isFinite(item?.queueIndex);
    const dragAttrs = canDrag
      ? ` data-queue-draggable="true" data-queue-index="${queueIndex}" data-video-id="${videoId}"`
      : '';
    const dragHandle = canDrag
      ? `<span class="queue-drag-handle" draggable="true" title="Drag to reorder" aria-label="Drag to reorder">${icon('grip-vertical')}</span>`
      : '';
    let duration = Number(item?.duration);
    if (!(duration > 0) && kind === 'current') {
      duration = Number(playbackState.duration);
    }
    const durationMarkup = duration > 0
      ? `<span class="queue-duration">${formatTime(duration)}</span>`
      : '';
    return `
      <div class="${classes}"${currentId}${dragAttrs}>
        <div class="queue-row">
          ${dragHandle}
          <button class="queue-action-btn queue-action-btn--play" type="button" data-queue-action="play" data-queue-index="${queueIndex}" data-video-id="${videoId}" aria-label="Play from queue"${actionsDisabled ? ' disabled' : ''}>${icon('player-play')}</button>
          ${queueMarkMarkup(item)}
          <div class="queue-meta">${displayText}</div>
          ${durationMarkup}
          <div class="queue-actions">
            <button class="queue-action-btn queue-action-btn--delete" type="button" data-queue-action="delete" data-queue-index="${queueIndex}" data-video-id="${videoId}" aria-label="Delete from queue"${actionsDisabled ? ' disabled' : ''}>${icon('x')}</button>
          </div>
        </div>
      </div>
    `;
  };

  // Rows on screen: current plus upcoming. Previous stays behind its toggle.
  setQueueCount((currentItem ? 1 : 0) + nextItems.length);
  syncPreviousToggle(previousItems.length > 0);
  previousQueueRendered = previousItems.length > 0;

  const keys = visibleQueueItems.map((item) => keyOf.get(item)).join('\n');
  // Same rows: the playing index moved. Do not scroll the current song back into view.
  const indexOnly = keys !== '' && keys === queueRowKeys;
  const page = document.getElementById('page-queue');
  // At the top, a toast or a folded row should move the list. Only a scrolled page keeps its place.
  const scrollBefore = indexOnly && page ? page.scrollTop : 0;
  let anchorKey = '';
  let anchorOffset = 0;
  if (scrollBefore > 0) {
    const hidden = new Set(previousExpanded ? [] : previousItems.map((item) => keyOf.get(item)));
    const pageTop = page.getBoundingClientRect().top;
    for (const el of queueList.querySelectorAll('.queue-item[data-row-key]')) {
      if (hidden.has(el.dataset.rowKey)) continue;
      const top = el.getBoundingClientRect().top;
      if (top + el.getBoundingClientRect().height > pageTop + 1) {
        anchorKey = el.dataset.rowKey;
        anchorOffset = top - pageTop;
        break;
      }
    }
  }

  const have = new Map();
  queueList.querySelectorAll('.queue-item[data-row-key]').forEach((el) => {
    have.set(el.dataset.rowKey, el);
  });
  const used = new Set();
  const rowEl = (item, kind) => {
    const key = keyOf.get(item);
    used.add(key);
    let el = have.get(key);
    if (!el) {
      const host = document.createElement('template');
      host.innerHTML = buildItem(item, kind).trim();
      el = host.content.firstElementChild;
      have.set(key, el);
    } else {
      el.classList.toggle('is-current', kind === 'current');
      el.classList.toggle('is-previous', kind === 'previous');
      if (kind === 'current') el.id = 'queue-now';
      else if (el.id === 'queue-now') el.removeAttribute('id');
      const text = queueSongLabel(item);
      const meta = el.querySelector('.queue-meta');
      if (meta && meta.textContent !== text) meta.textContent = text;
      syncQueueMark(el, item);
      let duration = Number(item?.duration);
      if (!(duration > 0) && kind === 'current') duration = Number(playbackState.duration);
      let dur = el.querySelector('.queue-duration');
      if (duration > 0) {
        const label = formatTime(duration);
        if (!dur) {
          dur = document.createElement('span');
          dur.className = 'queue-duration';
          const actions = el.querySelector('.queue-actions');
          if (actions) actions.before(dur);
          else el.querySelector('.queue-row')?.append(dur);
        }
        if (dur.textContent !== label) dur.textContent = label;
      } else if (dur) {
        dur.remove();
      }
    }
    el.dataset.rowKey = key;
    const idx = Number.isFinite(item?.queueIndex) ? String(item.queueIndex) : '';
    if (idx === '') {
      delete el.dataset.queueIndex;
      delete el.dataset.queueDraggable;
      delete el.dataset.videoId;
    } else {
      el.dataset.queueDraggable = 'true';
      el.dataset.queueIndex = idx;
      el.dataset.videoId = item.videoId || '';
    }
    el.querySelectorAll('[data-queue-action]').forEach((node) => {
      // A click paints its own pending/success state. A queue event in that window must not re-enable it.
      const busy = node.classList.contains('is-pending')
        || node.classList.contains('is-success')
        || node.classList.contains('is-error');
      if (idx === '') {
        node.removeAttribute('data-queue-index');
        node.disabled = true;
      } else {
        node.dataset.queueIndex = idx;
        node.dataset.videoId = item.videoId || '';
        node.disabled = busy;
      }
    });
    return el;
  };

  let feedback = queueList.querySelector(':scope > .queue-feedback');
  if (!queueActionFeedback) {
    feedback?.remove();
    feedback = null;
  } else {
    if (!feedback) {
      feedback = document.createElement('div');
    }
    feedback.className = `queue-feedback queue-feedback--${queueActionFeedback.kind}`;
    feedback.textContent = queueActionFeedback.message;
  }

  let sub = queueList.querySelector(':scope > [data-previous-list]');
  if (!previousItems.length) {
    sub = null;
  } else if (!sub) {
    sub = document.createElement('div');
    sub.className = 'queue-sublist';
    sub.setAttribute('data-previous-list', '');
  }
  if (sub) {
    sub.classList.toggle('is-collapsed', !previousExpanded);
    sub.hidden = !previousExpanded;
    for (const item of previousItems) sub.appendChild(rowEl(item, 'previous'));
  }

  const order = [];
  if (feedback) order.push(feedback);
  if (sub) order.push(sub);
  if (currentItem) {
    order.push(rowEl(currentItem, 'current'));
  } else {
    let missing = queueList.querySelector(':scope > .queue-no-current');
    if (!missing) {
      missing = document.createElement('div');
      missing.className = 'queue-item queue-no-current';
      const meta = document.createElement('div');
      meta.className = 'queue-meta';
      meta.textContent = 'No current song highlighted.';
      missing.append(meta);
    }
    order.push(missing);
  }
  for (const item of nextItems) order.push(rowEl(item, 'next'));

  // Last slot is past the final row. Dropping on the last song lands before it.
  let lastQueueIndex = -1;
  for (const entry of visibleQueueItems) {
    if (Number.isFinite(entry?.queueIndex)) {
      lastQueueIndex = Math.max(lastQueueIndex, entry.queueIndex);
    }
  }
  let end = queueList.querySelector(nextItems.length > 0 ? ':scope > .queue-append' : ':scope > .queue-no-next');
  if (!end) {
    end = document.createElement('div');
    end.className = nextItems.length > 0 ? 'queue-item queue-append' : 'queue-item queue-no-next';
    if (nextItems.length > 0) {
      end.setAttribute('aria-label', 'Drop at end of queue');
    } else {
      const meta = document.createElement('div');
      meta.className = 'queue-meta';
      meta.textContent = 'No upcoming songs.';
      end.append(meta);
    }
  }
  if (lastQueueIndex >= 0) {
    end.dataset.queueDraggable = 'true';
    end.dataset.queueIndex = String(lastQueueIndex + 1);
  } else {
    delete end.dataset.queueDraggable;
    delete end.dataset.queueIndex;
  }
  order.push(end);

  for (const [key, el] of have) {
    if (!used.has(key)) el.remove();
  }
  queueList.replaceChildren(...order);
  queueRowKeys = keys;
  if (anchorKey && page && scrollBefore > 0) {
    const pageTop = page.getBoundingClientRect().top;
    for (const el of queueList.querySelectorAll('.queue-item[data-row-key]')) {
      if (el.dataset.rowKey !== anchorKey) continue;
      const drift = el.getBoundingClientRect().top - pageTop - anchorOffset;
      if (Math.abs(drift) > 1) page.scrollTop += drift;
      break;
    }
  }
  if (previousExpanded && !indexOnly) requestAnimationFrame(revealCurrentSong);
}

function queueListsVideo(id) {
  const want = String(id || '').trim();
  if (!want) return true;
  // The state updates before a deferred paint. The dock follows the rows on screen.
  if (queueList) {
    for (const el of queueList.querySelectorAll('[data-video-id]')) {
      if (el.dataset.videoId === want) return true;
    }
    return false;
  }
  return (playbackState.queue || []).some((item) => String(item?.videoId || '') === want);
}

function releaseSongAheadOfQueue() {
  const pending = songAheadOfQueue;
  if (!pending || !queueListsVideo(pending.videoId)) return;
  songAheadOfQueue = null;
  applySongPayload(pending);
}

function flushQueuePaint() {
  if (!queuePaintPending || queueDragActive || queueMoveInFlight) return;
  queuePaintPending = false;
  renderQueue();
  releaseSongAheadOfQueue();
}

function applyAdminQueue(data) {
  const rev = Number(data?.rev) || 0;
  // No rev, or an older one, must not paint over a snapshot we already have.
  if (!rev || rev < queueRev) return false;
  if (!data || !Array.isArray(data.items) || typeof data.status !== 'string') return false;
  if (data.status === 'unavailable' || data.status === 'error') return false;
  queueRev = rev;
  const items = data.items;
  playbackState.queue = items;
  playbackState.queueStatus = data.status === 'ok' && items.length === 0 ? 'empty' : data.status;
  if (queueDragActive || queueMoveInFlight) {
    queuePaintPending = true;
    return true;
  }
  renderQueue();
  releaseSongAheadOfQueue();
  return true;
}

function showQueueReadFailure(status) {
  if (queueRev > 0) return;
  playbackState.queue = [];
  playbackState.queueStatus = status === 'error' ? 'error' : 'unavailable';
  renderQueue();
}

async function refreshQueueFromProxy(fromRetry = false) {
  if (queueDragActive || queueMoveInFlight) {
    scheduleQueueRefreshFromWS(400);
    return;
  }

  const requestId = ++queueRefreshToken;
  try {
    const response = await fetch('/api/queue', { headers: { Accept: 'application/json' } });
    const payload = await response.json();
    if (requestId !== queueRefreshToken || queueDragActive || queueMoveInFlight) {
      if (queueDragActive || queueMoveInFlight) {
        scheduleQueueRefreshFromWS(400);
      }
      return;
    }

    const data = payload?.data || {};
    const status = data.status || 'unavailable';

    if (status === 'unavailable' || status === 'error') {
      showQueueReadFailure(status);
      if (!fromRetry) retryQueueOnce();
      return;
    }

    applyAdminQueue(data);
  } catch {
    if (requestId !== queueRefreshToken || queueDragActive || queueMoveInFlight) {
      if (queueDragActive || queueMoveInFlight) {
        scheduleQueueRefreshFromWS(400);
      }
      return;
    }
    showQueueReadFailure('unavailable');
    if (!fromRetry) retryQueueOnce();
  }
}

function clearNowPlaying() {
  songAheadOfQueue = null;
  clearPlaybackHold();
  seekHoldTarget = null;
  seekHoldServer = null;
  playbackState.hasSong = false;
  playbackState.isPaused = true;
  playbackState.loading = false;
  playbackState.position = 0;
  playbackState.duration = 0;
  playbackState.title = '';
  playbackState.artist = '';
  playbackState.videoId = '';
  setCurrentMetaText('Waiting for a song…');
  currentMeta?.classList.remove('is-marquee');
  setPlayGlyph(true);
  currentTime.textContent = '00:00';
  totalTime.textContent = '00:00';
  updatePlaybackButtons();
  updateProgressBar();
}

function applyNowPlaying(payload) {
  const source = payload?.song ?? payload?.data?.song ?? payload?.data ?? payload;
  const song = source?.song ?? source;
  // No row means the player is idle. Pause still has a song; clear does not.
  if (song && song.hasSignal === false) {
    clearNowPlaying();
    return;
  }
  const position = Number(
    payload?.position
      ?? source?.position
      ?? song?.elapsedSeconds
      ?? song?.position
      ?? song?.currentTime
      ?? song?.progress
      ?? 0,
  );
  const duration = Number(source?.songDuration ?? song?.songDuration ?? song?.duration ?? song?.length ?? 0);
  const nextTitle = song?.title || song?.name || song?.track || source?.title || source?.name || '';
  const nextArtist = song?.artist || song?.artistName || song?.channel || song?.author || source?.artist || source?.artistName || '';
  const nextVideoId = song?.videoId || song?.id || source?.videoId || source?.id || source?.video?.id || '';
  const trackChanged = Boolean(nextVideoId) && nextVideoId !== playbackState.videoId;
  if (typeof payload?.loading === 'boolean') playbackState.loading = payload.loading;
  else if (typeof source?.loading === 'boolean') playbackState.loading = source.loading;

  if (nextTitle || nextArtist || duration || position || trackChanged) {
    playbackState.hasSong = true;
    if (mayApplyPosition(position) && (position > 0 || trackChanged)) {
      setPlayhead(position);
    }
    if (trackChanged) {
      playbackState.duration = duration;
    } else {
      playbackState.duration = duration || playbackState.duration;
    }
    playbackState.title = nextTitle || playbackState.title;
    playbackState.artist = nextArtist || playbackState.artist;
    playbackState.videoId = nextVideoId || playbackState.videoId;
  }

  if (typeof song?.paused === 'boolean' && wsMaySetPaused(song.paused)) {
    setAdminPaused(song.paused);
  }

  const metaText = `${playbackState.artist || 'Unknown artist'} • ${playbackState.title || 'Unknown title'}`;
  if (getCurrentMetaText() !== metaText) {
    setCurrentMetaText(metaText);
    updateCurrentMetaMarquee();
  }
  setPlayGlyph(playbackState.isPaused);
  currentTime.textContent = formatTime(playbackState.position);
  totalTime.textContent = formatTime(playbackState.duration);
  updatePlaybackButtons();
  updateProgressBar();
}

async function refreshNowPlayingFromProxy() {
  const requestId = ++nowPlayingRefreshToken;
  try {
    const response = await fetch('/cmd/ytmd/song/get', { headers: { Accept: 'application/json' } });
    if (!response.ok) {
      throw new Error(`status ${response.status}`);
    }

    const payload = await response.json();
    if (requestId !== nowPlayingRefreshToken) {
      return;
    }

    applyNowPlaying(payload);
  } catch (err) {
    if (requestId !== nowPlayingRefreshToken) {
      return;
    }

    setCurrentMetaText('Player unavailable');
    updateCurrentMetaMarquee();
    playbackState.loading = false;
    playbackState.isPaused = true;
    setPlayGlyph(true);
    currentTime.textContent = '00:00';
    totalTime.textContent = '00:00';
    updatePlaybackButtons();
    updateProgressBar();
  }
}

function applySongPayload(data) {
  const id = String(data?.videoId || '').trim();
  // Empty-queue seed starts the first row before the queue snapshot is out.
  if (queueRev > 0 && id && !queueListsVideo(id)) {
    songAheadOfQueue = data;
    // Title waits for the queue row. The busy bar and pause glyph do not.
    if (typeof data.loading === 'boolean') {
      playbackState.loading = data.loading;
      updateProgressBar();
    }
    if (typeof data.paused === 'boolean' && wsMaySetPaused(data.paused)) {
      setAdminPaused(data.paused);
    }
    return;
  }
  songAheadOfQueue = null;
  applyNowPlaying(data);
  applyPositionFromWS(data && data.position);
  applyPlayerStateFromWS({
    isPaused: Boolean(data && data.paused),
    isPlaying: !(data && data.paused),
    position: data && data.position,
  });
  applyYoutubeSpeaker(data);
}

function connectNowPlaying() {
  // Capture, do not bump. A failed GET must not discard an in-flight song/get.
  const requestId = nowPlayingRefreshToken;
  fetch('/api/internal/now')
    .then((res) => res.json())
    .then((nowEnv) => {
      if (requestId !== nowPlayingRefreshToken) return;
      if (nowEnv && nowEnv.data) applySongPayload(nowEnv.data);
      else setCurrentMetaText('JB2 player');
      currentMeta.classList.remove('is-marquee');
    })
    .catch(() => {
      if (requestId !== nowPlayingRefreshToken) return;
      setCurrentMetaText('Player unavailable');
      currentMeta.classList.remove('is-marquee');
      playbackState.loading = false;
      playbackState.isPaused = true;
      setPlayGlyph(true);
      currentTime.textContent = '00:00';
      totalTime.textContent = '00:00';
      updatePlaybackButtons();
      updateProgressBar();
    });
}

async function sendPlayerCommand(path) {
  try {
    await fetch(path, { method: 'POST', headers: { Accept: 'application/json' } });
    if (!adminEvents || adminEvents.readyState !== EventSource.OPEN) {
      refreshNowPlayingFromProxy();
      refreshQueueFromProxy();
    }
  } catch (err) {
    output.textContent = `Control request failed: ${err.message}`;
  }
}

async function submitSongRequest(inputOverride, playNow) {
  if (!songRequestInput) return;
  const input = String(inputOverride || songRequestInput.value).trim();
  if (!input) return;
  const params = new URLSearchParams({ input });
  if (playNow) params.set('now', '1');
  params.set('panel', '1');
  try {
    const response = await fetch(`/cmd/jb/songrequest?${params}`, {
      headers: { Accept: 'application/json' },
    });
    const payload = await readCommandEnvelope(response);
    songRequestInput.value = '';
    hideSongSearchPopup();
    // Play now opens the row. Dock loading copy covers that wait. Add still toasts.
    if (!playNow) setQueueActionFeedback(payload.message || 'Added to queue', 'success');
    // Queue and song events paint this. A GET is only the closed-stream fallback.
    if (!adminEvents || adminEvents.readyState !== EventSource.OPEN) {
      refreshQueueFromProxy();
      refreshNowPlayingFromProxy();
    }
  } catch (err) {
    setQueueActionFeedback(err.message || 'Song request failed', 'error');
  }
}

let songSearchTimer = null;
let songSearchToken = 0;
let songSearchItems = [];
let songSearchHighlight = -1;
let songSearchBack = '';
let songSearchStack = [];

function songQueryLooksLikeUrl(value) {
  const v = String(value || '').trim();
  return /:\/\//.test(v) || /youtu\.be/i.test(v) || /spotify:/i.test(v);
}

function hideSongSearchPopup() {
  songSearchToken += 1;
  songSearchItems = [];
  songSearchHighlight = -1;
  songSearchBack = '';
  songSearchStack = [];
  if (!songSearchPopup) return;
  songSearchPopup.innerHTML = '';
  songSearchPopup.hidden = true;
  songSearchPopup.style.maxHeight = '';
  syncSongSearchA11y();
}

function syncSongSearchA11y() {
  if (!songRequestInput) return;
  const open = Boolean(songSearchPopup && !songSearchPopup.hidden);
  songRequestInput.setAttribute('aria-expanded', open ? 'true' : 'false');
  if (open && songSearchHighlight >= 0) {
    songRequestInput.setAttribute('aria-activedescendant', `songSearchOption-${songSearchHighlight}`);
  } else {
    songRequestInput.removeAttribute('aria-activedescendant');
  }
}

function sizeSongSearchPopup() {
  if (!songSearchPopup || songSearchPopup.hidden || !songRequestInput) return;
  const anchor = songRequestInput.getBoundingClientRect();
  const tabs = document.querySelector('.tabs');
  const bottom = tabs ? tabs.getBoundingClientRect().top : window.innerHeight;
  const height = Math.max(120, Math.floor(bottom - anchor.bottom - 8));
  songSearchPopup.style.maxHeight = `${height}px`;
}

function searchKindLabel(kind) {
  if (!kind || kind === 'song') return '';
  return kind.charAt(0).toUpperCase() + kind.slice(1);
}

function setSongSearchHighlight(index) {
  if (!songSearchPopup) return;
  const buttons = songSearchPopup.querySelectorAll('[data-search-index]');
  songSearchHighlight = index;
  buttons.forEach((btn, i) => {
    btn.classList.toggle('is-active', i === index);
  });
  syncSongSearchA11y();
}

function renderSongSearchPopup(items) {
  if (!songSearchPopup) return;
  songSearchItems = items;
  songSearchHighlight = -1;
  if (!items.length && !songSearchBack) {
    hideSongSearchPopup();
    return;
  }
  const back = songSearchBack
    ? `<li class="search-popup__row" role="presentation"><button type="button" class="search-popup__item" data-search-back><span class="search-popup__title">← ${escapeHtml(songSearchBack)}</span></button></li>`
    : '';
  const rows = items.map((item, i) => {
    const title = escapeHtml(item.title || item.videoId || 'Untitled');
    const meta = [searchKindLabel(item.kind), item.artist].filter(Boolean).join(' · ');
    const artist = meta ? `<span class="search-popup__artist">${escapeHtml(meta)}</span>` : '';
    const actions = isSongHit(item)
      ? `<span class="search-popup__actions"><button class="queue-action-btn" type="button" data-search-add="${i}" aria-label="Add">${icon('plus')}</button><button class="queue-action-btn queue-action-btn--play" type="button" data-search-now="${i}" aria-label="Play now">${icon('player-play')}</button></span>`
      : '';
    return `<li class="search-popup__row" role="presentation"><button type="button" class="search-popup__item" role="option" id="songSearchOption-${i}" data-search-index="${i}"><span class="search-popup__title">${title}</span>${artist}</button>${actions}</li>`;
  }).join('');
  songSearchPopup.innerHTML = back + rows;
  songSearchPopup.hidden = false;
  sizeSongSearchPopup();
  syncSongSearchA11y();
}

async function fetchJbSearch({ input, browse, limit } = {}) {
  const params = new URLSearchParams();
  if (browse) params.set('browse', browse);
  else params.set('input', input || '');
  if (limit) params.set('limit', String(limit));
  const response = await fetch(`/cmd/jb/search?${params}`, {
    headers: { Accept: 'application/json' },
  });
  return readCommandEnvelope(response);
}

async function fetchSongSearch(query) {
  const token = ++songSearchToken;
  songSearchBack = '';
  songSearchStack = [];
  try {
    const payload = await fetchJbSearch({ input: query });
    if (token !== songSearchToken) return;
    const items = payload?.data?.items;
    renderSongSearchPopup(Array.isArray(items) ? items : []);
  } catch (_) {
    if (token !== songSearchToken) return;
    hideSongSearchPopup();
  }
}

function scheduleSongSearch() {
  window.clearTimeout(songSearchTimer);
  const query = songRequestInput?.value.trim() || '';
  if (query.length < 2 || songQueryLooksLikeUrl(query)) {
    hideSongSearchPopup();
    return;
  }
  songSearchTimer = window.setTimeout(() => {
    fetchSongSearch(query);
  }, 250);
}

function highlightedSearchItem() {
  if (songSearchHighlight >= 0) return songSearchItems[songSearchHighlight] || null;
  return null;
}

function isSongHit(item) {
  return !!item && (!item.kind || item.kind === 'song') && !!item.videoId;
}

async function drillSearch(item) {
  const browse = item?.browseId;
  if (!browse) return;
  const token = ++songSearchToken;
  songSearchStack.push({ items: songSearchItems.slice(), back: songSearchBack });
  songSearchBack = item.title || 'Back';
  renderSongSearchPopup([]);
  try {
    const payload = await fetchJbSearch({ browse });
    if (token !== songSearchToken) return;
    const items = payload?.data?.items;
    renderSongSearchPopup(Array.isArray(items) ? items : []);
  } catch (err) {
    if (token !== songSearchToken) return;
    const prev = songSearchStack.pop();
    songSearchBack = prev?.back || '';
    if (prev) renderSongSearchPopup(prev.items);
    setQueueActionFeedback(err.message || 'No songs', 'error');
  }
}

function popSongSearch() {
  songSearchToken += 1;
  const prev = songSearchStack.pop();
  if (!prev) {
    hideSongSearchPopup();
    return;
  }
  songSearchBack = prev.back;
  renderSongSearchPopup(prev.items);
}

function activateSearchSelection(playNow) {
  const item = highlightedSearchItem();
  if (item && item.kind && item.kind !== 'song') {
    drillSearch(item);
    return;
  }
  const picked = isSongHit(item) ? item.videoId : '';
  submitSongRequest(picked || undefined, playNow);
}

async function seekToPosition(seconds) {
  if (playbackState.loading) return;
  const targetSeconds = Math.max(0, Math.floor(Number(seconds) || 0));
  // pointerup + change both fire on a click; one POST is enough.
  if (lastSeekSeconds === targetSeconds && Date.now() - lastSeekAt < 400) return;
  lastSeekSeconds = targetSeconds;
  lastSeekAt = Date.now();
  setPlayhead(targetSeconds);
  seekHoldServer = null;
  seekHoldTarget = targetSeconds;
  seekHoldUntil = Date.now() + PLAYBACK_HOLD_MS;
  updateProgressBar();
  const path = `/cmd/ytmd/seek-to/post?seconds=${targetSeconds}`;
  await sendPlayerCommand(path);
}

function setDockFolded(folded) {
  if (!dockEl) return;
  dockEl.classList.toggle('dock--folded', folded);
  if (dockFold) {
    dockFold.setAttribute('aria-expanded', folded ? 'false' : 'true');
    dockFold.setAttribute('aria-label', folded ? 'Unfold player' : 'Fold player');
  }
  try {
    localStorage.setItem(DOCK_FOLD_KEY, folded ? '1' : '0');
  } catch (_) {
    /* OBS / private mode */
  }
}

function initDockFold() {
  let folded = false;
  try {
    folded = localStorage.getItem(DOCK_FOLD_KEY) === '1';
  } catch (_) {
    folded = false;
  }
  setDockFolded(folded);
}

if (dockFold) {
  dockFold.addEventListener('click', () => {
    setDockFolded(!dockEl?.classList.contains('dock--folded'));
  });
}

if (compactPrev) {
  compactPrev.addEventListener('click', () => playerButtons.prev?.click());
}
if (compactNext) {
  compactNext.addEventListener('click', () => playerButtons.next?.click());
}
if (compactPlay) {
  compactPlay.addEventListener('click', () => {
    const isPlayingNow = playbackState.hasSong && !playbackState.isPaused;
    if (isPlayingNow) {
      playerButtons.pause?.click();
    } else {
      playerButtons.play?.click();
    }
  });
}

function applyTheme(id) {
  const theme = THEME_IDS.has(id) ? id : '';
  if (theme) document.documentElement.dataset.theme = theme;
  else delete document.documentElement.dataset.theme;
  try {
    if (theme) localStorage.setItem(THEME_KEY, theme);
    else localStorage.removeItem(THEME_KEY);
  } catch (_) {
    /* private mode */
  }
  themeChips.forEach((btn) => {
    btn.setAttribute('aria-pressed', btn.dataset.themeId === theme ? 'true' : 'false');
  });
  if (window.JB2AdminMetal) window.JB2AdminMetal.sync();
}

function initTheme() {
  let stored = '';
  try {
    stored = localStorage.getItem(THEME_KEY) || '';
  } catch (_) {
    stored = '';
  }
  applyTheme(stored);
}

themeChips.forEach((btn) => {
  btn.addEventListener('click', () => applyTheme(btn.dataset.themeId || ''));
});

if (showPreviousInput) {
  showPreviousInput.checked = readShowPrevious();
  showPreviousInput.addEventListener('change', () => {
    const on = showPreviousInput.checked;
    writeShowPrevious(on);
    previousQueueExpanded = on;
    renderQueue();
    if (on) requestAnimationFrame(revealCurrentSong);
  });
}

initDockFold();
initTheme();
initVolumePill();

Object.entries(playerButtons).forEach(([key, button]) => {
  if (!button) return;
  let path = '';
  switch (key) {
    case 'prev':
      path = '/cmd/ytmd/previous/post';
      break;
    case 'back':
      path = '/cmd/ytmd/go-back/post';
      break;
    case 'play':
      path = '/cmd/ytmd/play/post';
      break;
    case 'pause':
      path = '/cmd/ytmd/pause/post';
      break;
    case 'forward':
      path = '/cmd/ytmd/go-forward/post';
      break;
    case 'next':
      path = '/cmd/ytmd/next/post';
      break;
  }

  button.addEventListener('click', async () => {
    if (key === 'play') {
      holdPlayback(false);
      setAdminPaused(false);
    } else if (key === 'pause') {
      holdPlayback(true);
      setAdminPaused(true);
    }

    if (key === 'back') {
      await seekToPosition(playbackState.position - 10);
      return;
    }
    if (key === 'forward') {
      await seekToPosition(playbackState.position + 10);
      return;
    }
    if (path) {
      await sendPlayerCommand(path);
    }
  });
});

if (songRequestForm) {
  songRequestForm.addEventListener('submit', (event) => {
    event.preventDefault();
    activateSearchSelection(false);
  });
}
if (songSearchPopup) {
  songSearchPopup.addEventListener('mousedown', (event) => {
    event.preventDefault();
  });
  songSearchPopup.addEventListener('click', (event) => {
    if (event.target.closest('[data-search-back]')) {
      popSongSearch();
      return;
    }
    const add = event.target.closest('[data-search-add]');
    const now = event.target.closest('[data-search-now]');
    if (add || now) {
      const index = Number(add ? add.dataset.searchAdd : now.dataset.searchNow);
      const item = songSearchItems[index];
      if (isSongHit(item)) submitSongRequest(item.videoId, !!now);
      return;
    }
    const button = event.target.closest('[data-search-index]');
    if (!button) return;
    const item = songSearchItems[Number(button.dataset.searchIndex)];
    if (!item) return;
    if (item.kind && item.kind !== 'song') {
      drillSearch(item);
      return;
    }
    if (!isSongHit(item)) return;
    submitSongRequest(item.videoId, false);
  });
}
if (songRequestInput) {
  songRequestInput.addEventListener('input', scheduleSongSearch);
  songRequestInput.addEventListener('keydown', (event) => {
    if (event.key === 'ArrowDown' && songSearchItems.length) {
      event.preventDefault();
      const next = songSearchHighlight < songSearchItems.length - 1 ? songSearchHighlight + 1 : 0;
      setSongSearchHighlight(next);
      return;
    }
    if (event.key === 'ArrowUp' && songSearchItems.length) {
      event.preventDefault();
      const next = songSearchHighlight > 0 ? songSearchHighlight - 1 : songSearchItems.length - 1;
      setSongSearchHighlight(next);
      return;
    }
    if (event.key === 'Escape') {
      if (songSearchStack.length) {
        event.preventDefault();
        popSongSearch();
        return;
      }
      hideSongSearchPopup();
      return;
    }
    if (event.key === 'Enter') {
      event.preventDefault();
      activateSearchSelection(false);
    }
  });
  songRequestInput.addEventListener('blur', () => {
    window.setTimeout(hideSongSearchPopup, 120);
  });
}

const PAGE_SEARCH_LIMIT = 32;
let pageSearchTimer = null;
let pageSearchToken = 0;
let pageSearchItems = [];
let pageSearchHighlight = -1;
let pageSearchKind = 'all';
let pageSearchArtist = false;
let pageSearchStack = [];
let pageSearchBackTitle = '';

function setPageSearchStatus(message, kind) {
  if (!pageSearchStatus) return;
  pageSearchStatus.textContent = message || '';
  pageSearchStatus.className = `muted page-head__status search-page__status${kind === 'error' ? ' search-page__status--error' : ''}`;
}

function visiblePageSearchItems() {
  if (pageSearchKind === 'all') return pageSearchItems;
  return pageSearchItems.filter((item) => (item.kind || 'song') === pageSearchKind);
}

function searchThumbUrl(item) {
  const id = item?.videoId;
  if (!id || id.length !== 11) return '';
  return `https://i.ytimg.com/vi/${id}/hqdefault.jpg`;
}

function renderPageSearch() {
  if (!pageSearchList) return;
  const items = visiblePageSearchItems();
  if (pageSearchHighlight >= items.length) pageSearchHighlight = items.length ? 0 : -1;
  if (pageSearchCrumb) {
    pageSearchCrumb.hidden = !pageSearchBackTitle;
    if (pageSearchCrumbLabel) pageSearchCrumbLabel.textContent = pageSearchBackTitle;
  }
  if (!items.length) {
    pageSearchList.innerHTML = '';
    return;
  }
  pageSearchList.innerHTML = items.map((item, i) => {
    const song = isSongHit(item);
    const title = escapeHtml(item.title || item.videoId || 'Untitled');
    const kind = searchKindLabel(item.kind);
    const sub = [kind, item.artist].filter(Boolean).join(' · ');
    const duration = Number(item.duration) > 0
      ? `<span class="search-hit__duration">${escapeHtml(formatTime(item.duration))}</span>`
      : '';
    const thumb = searchThumbUrl(item);
    const art = thumb
      ? `<img src="${escapeHtml(thumb)}" alt="">`
      : icon('search');
    const actions = song
      ? `<div class="search-hit__actions">
          <button class="queue-action-btn" type="button" data-search-add="${i}" aria-label="Add">${icon('plus')}</button>
          <button class="queue-action-btn queue-action-btn--play" type="button" data-search-now="${i}" aria-label="Play now">${icon('player-play')}</button>
        </div>`
      : '';
    return `<div class="search-hit${i === pageSearchHighlight ? ' is-active' : ''}" role="option" data-search-index="${i}">
      <div class="search-hit__row">
        <span class="search-hit__art">${art}</span>
        <span class="search-hit__meta"><span class="search-hit__title">${title}</span>${sub ? `<span class="search-hit__sub">${escapeHtml(sub)}</span>` : ''}</span>
        ${duration}
        ${actions}
      </div>
    </div>`;
  }).join('');
  pageSearchList.querySelectorAll('.search-hit__art img').forEach((img) => {
    img.addEventListener('error', () => img.remove());
  });
}

async function runPageSearch(query) {
  const q = String(query || '').trim();
  if (q.length < 2) {
    pageSearchToken += 1;
    pageSearchItems = [];
    pageSearchHighlight = -1;
    pageSearchStack = [];
    pageSearchBackTitle = '';
    pageSearchArtist = false;
    pageSearchKind = 'all';
    syncPageSearchKindButtons();
    renderPageSearch();
    setPageSearchStatus('Type at least two characters.');
    return;
  }
  const token = ++pageSearchToken;
  pageSearchStack = [];
  pageSearchBackTitle = '';
  pageSearchHighlight = -1;
  pageSearchArtist = false;
  pageSearchKind = 'all';
  syncPageSearchKindButtons();
  setPageSearchStatus('Searching…');
  try {
    const payload = await fetchJbSearch({ input: q, limit: PAGE_SEARCH_LIMIT });
    if (token !== pageSearchToken) return;
    pageSearchItems = Array.isArray(payload?.data?.items) ? payload.data.items : [];
    renderPageSearch();
    const shown = visiblePageSearchItems().length;
    setPageSearchStatus(shown ? `${shown} result${shown === 1 ? '' : 's'}` : 'No results.');
  } catch (err) {
    if (token !== pageSearchToken) return;
    pageSearchItems = [];
    renderPageSearch();
    setPageSearchStatus(err.message || 'Search failed', 'error');
  }
}

function schedulePageSearch() {
  window.clearTimeout(pageSearchTimer);
  pageSearchTimer = window.setTimeout(() => {
    runPageSearch(pageSearchInput?.value);
  }, 250);
}

async function drillPageSearch(item) {
  const browse = item?.browseId;
  if (!browse) return;
  const token = ++pageSearchToken;
  pageSearchStack.push({
    items: pageSearchItems.slice(),
    back: pageSearchBackTitle,
    kind: pageSearchKind,
    artist: pageSearchArtist,
  });
  pageSearchBackTitle = item.title || 'Back';
  pageSearchArtist = item.kind === 'artist';
  pageSearchKind = pageSearchArtist ? 'song' : 'all';
  syncPageSearchKindButtons();
  pageSearchItems = [];
  pageSearchHighlight = -1;
  renderPageSearch();
  setPageSearchStatus('Loading…');
  try {
    const payload = await fetchJbSearch({ browse });
    if (token !== pageSearchToken) return;
    pageSearchItems = Array.isArray(payload?.data?.items) ? payload.data.items : [];
    renderPageSearch();
    const shown = pageSearchItems.length;
    setPageSearchStatus(shown ? `${shown} result${shown === 1 ? '' : 's'}` : 'No results.');
  } catch (err) {
    if (token !== pageSearchToken) return;
    const prev = pageSearchStack.pop();
    pageSearchBackTitle = prev?.back || '';
    pageSearchKind = prev?.kind || 'all';
    pageSearchArtist = !!prev?.artist;
    pageSearchItems = prev?.items || [];
    syncPageSearchKindButtons();
    renderPageSearch();
    setPageSearchStatus(err.message || 'No songs', 'error');
  }
}

function popPageSearch() {
  pageSearchToken += 1;
  const prev = pageSearchStack.pop();
  if (!prev) return;
  pageSearchBackTitle = prev.back;
  pageSearchKind = prev.kind || 'all';
  pageSearchArtist = !!prev.artist;
  pageSearchItems = prev.items;
  pageSearchHighlight = -1;
  syncPageSearchKindButtons();
  renderPageSearch();
  const shown = visiblePageSearchItems().length;
  setPageSearchStatus(shown ? `${shown} result${shown === 1 ? '' : 's'}` : 'No results.');
}

function syncPageSearchKindButtons() {
  if (pageSearchKinds) pageSearchKinds.hidden = pageSearchArtist;
  if (pageSearchArtistNav) pageSearchArtistNav.hidden = !pageSearchArtist;
  const root = pageSearchArtist ? pageSearchArtistNav : pageSearchKinds;
  root?.querySelectorAll('[data-kind]').forEach((btn) => {
    btn.classList.toggle('is-on', btn.dataset.kind === pageSearchKind);
  });
}

async function queuePageSearchHit(item, playNow) {
  if (!isSongHit(item)) return;
  // Play now no longer writes a queue toast. Do not copy a leftover Add line.
  const before = queueActionFeedback;
  await submitSongRequest(item.videoId, playNow);
  if (queueActionFeedback && queueActionFeedback !== before) {
    setPageSearchStatus(queueActionFeedback.message, queueActionFeedback.kind);
  }
}

function activatePageSearchSelection(playNow) {
  const items = visiblePageSearchItems();
  const item = items[pageSearchHighlight];
  if (!item) return;
  if (item.kind && item.kind !== 'song') {
    drillPageSearch(item);
    return;
  }
  queuePageSearchHit(item, playNow);
}

if (pageSearchForm) {
  pageSearchForm.addEventListener('submit', (event) => {
    event.preventDefault();
    window.clearTimeout(pageSearchTimer);
    if (pageSearchHighlight >= 0) {
      activatePageSearchSelection(false);
      return;
    }
    runPageSearch(pageSearchInput?.value);
  });
}
if (pageSearchInput) {
  pageSearchInput.addEventListener('input', schedulePageSearch);
  pageSearchInput.addEventListener('keydown', (event) => {
    const items = visiblePageSearchItems();
    if (event.key === 'ArrowDown' && items.length) {
      event.preventDefault();
      const next = pageSearchHighlight < items.length - 1 ? pageSearchHighlight + 1 : 0;
      pageSearchHighlight = next;
      renderPageSearch();
      return;
    }
    if (event.key === 'ArrowUp' && items.length) {
      event.preventDefault();
      pageSearchHighlight = pageSearchHighlight > 0 ? pageSearchHighlight - 1 : items.length - 1;
      renderPageSearch();
      return;
    }
    if (event.key === 'Escape') {
      if (pageSearchStack.length) {
        event.preventDefault();
        popPageSearch();
      }
    }
  });
}
function onPageSearchKindClick(event) {
  const btn = event.target.closest('[data-kind]');
  if (!btn) return;
  pageSearchKind = btn.dataset.kind;
  pageSearchHighlight = -1;
  syncPageSearchKindButtons();
  renderPageSearch();
  const shown = visiblePageSearchItems().length;
  setPageSearchStatus(pageSearchItems.length
    ? (shown ? `${shown} result${shown === 1 ? '' : 's'}` : 'No results in this kind.')
    : (pageSearchStatus?.textContent || ''));
}
pageSearchKinds?.addEventListener('click', onPageSearchKindClick);
pageSearchArtistNav?.addEventListener('click', onPageSearchKindClick);
if (pageSearchBack) {
  pageSearchBack.addEventListener('click', popPageSearch);
}
if (pageSearchList) {
  pageSearchList.addEventListener('click', (event) => {
    const add = event.target.closest('[data-search-add]');
    const now = event.target.closest('[data-search-now]');
    const row = event.target.closest('[data-search-index]');
    const items = visiblePageSearchItems();
    if (add) {
      const item = items[Number(add.dataset.searchAdd)];
      if (item) queuePageSearchHit(item, false);
      return;
    }
    if (now) {
      const item = items[Number(now.dataset.searchNow)];
      if (item) queuePageSearchHit(item, true);
      return;
    }
    if (!row) return;
    const item = items[Number(row.dataset.searchIndex)];
    if (!item) return;
    pageSearchHighlight = Number(row.dataset.searchIndex);
    renderPageSearch();
    if (item.kind && item.kind !== 'song') {
      drillPageSearch(item);
      return;
    }
    queuePageSearchHit(item, false);
  });
}

progressBar.addEventListener('pointerdown', (event) => {
  if (playbackState.loading) return;
  progressPointerDown = true;
  ignoreSeekChange = false;
  scrubVideoId = playbackState.videoId || '';
  scrubOrigin = playbackState.position;
  try {
    progressBar.setPointerCapture(event.pointerId);
  } catch (_) {
    /* capture is optional */
  }
});

progressBar.addEventListener('input', () => {
  setPlayhead(progressBar.value);
  const maxDuration = Math.max(1, playbackState.duration || 100);
  progressBar.style.setProperty('--seek', `${(playbackState.position / maxDuration) * 100}%`);
  currentTime.textContent = formatTime(playbackState.position);
});

function currentSeekVideoId() {
  // A song event can land before the queue paint. Seek identity follows that event.
  return String(songAheadOfQueue?.videoId || playbackState.videoId || '');
}

function scrubStillOnSameVideo() {
  return !scrubVideoId || scrubVideoId === currentSeekVideoId();
}

function cancelScrub() {
  if (!progressPointerDown) return;
  progressPointerDown = false;
  ignoreSeekChange = true;
  scrubVideoId = '';
  if (scrubOrigin != null) {
    setPlayhead(scrubOrigin);
    updateProgressBar();
  }
  scrubOrigin = null;
  requestAnimationFrame(() => {
    ignoreSeekChange = false;
  });
}

async function finishProgressScrub() {
  if (!progressPointerDown) return;
  progressPointerDown = false;
  scrubOrigin = null;
  if (!scrubStillOnSameVideo()) {
    scrubVideoId = '';
    return;
  }
  scrubVideoId = '';
  await seekToPosition(progressBar.value);
}

progressBar.addEventListener('pointerup', finishProgressScrub);
progressBar.addEventListener('pointercancel', cancelScrub);
// lostpointercapture often follows pointerup. Cancel only on pointercancel,
// or a completed drag restores the origin and never POSTs.
// Capture can fail. A release outside the bar still has to finish or restore.
document.addEventListener('pointerup', (event) => {
  if (!progressPointerDown || event.target === progressBar) return;
  finishProgressScrub();
});
document.addEventListener('pointercancel', (event) => {
  if (!progressPointerDown || event.target === progressBar) return;
  cancelScrub();
});

progressBar.addEventListener('change', async () => {
  if (progressPointerDown) return;
  if (!scrubStillOnSameVideo()) {
    scrubVideoId = '';
    ignoreSeekChange = false;
    return;
  }
  if (ignoreSeekChange) return;
  scrubVideoId = '';
  await seekToPosition(progressBar.value);
});

renderCommands();
renderChatReplyGroups();
loadSettings();
refreshChatCmdsPill();
fillCmdCooldownRows({});
// The empty map is only a first paint. Mark it unloaded so a Save cannot
// write those zeros over the stored cooldowns.
loadedCmdCooldowns = null;
refreshNowPlayingFromProxy();
refreshQueueFromProxy();
loadYoutubePanel();
connectNowPlaying();
startAdminEvents();
startPlayhead();
window.addEventListener('resize', () => {
  updateCurrentMetaMarquee();
  sizeSongSearchPopup();
});

window.addEventListener('focus', () => {
  if (!document.hidden) resumeAdminLive();
});
document.addEventListener('visibilitychange', () => {
  if (document.hidden) return;
  snapshotAdminLive();
  if (!adminEvents) startAdminEvents();
});
