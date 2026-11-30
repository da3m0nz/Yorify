// Interface text in English and Persian. Add every new string to both `en` and `fa`.

export type Lang = "en" | "fa";

const en = {
  // navigation
  "nav.home": "Home",
  "nav.albums": "Albums",
  "nav.artists": "Artists",
  "nav.songs": "Songs",
  "nav.favorites": "Favorites",
  "nav.playlists": "Playlists",
  "nav.settings": "Settings",
  "nav.back": "Back",
  "nav.forward": "Forward",
  "nav.search": "Search",
  "nav.newPlaylist": "New playlist",
  "nav.playlistHint": "Right-click any song to add it to a playlist.",

  // scanning
  "scan.discover": "Finding music…",
  "scan.read": "Reading tags…",
  "scan.albums": "Building albums…",
  "scan.covers": "Loading artwork…",
  "scan.done": "Done",
  "scan.failed": "Scan failed: {error}",

  // counts
  "count.song.one": "1 song",
  "count.song.other": "{n} songs",
  "count.album.one": "1 album",
  "count.album.other": "{n} albums",
  "count.artist.one": "1 artist",
  "count.artist.other": "{n} artists",
  "dur.min": "{m} min",
  "dur.hr": "{h} hr {m} min",

  // home
  "home.morning": "Good morning",
  "home.afternoon": "Good afternoon",
  "home.evening": "Good evening",
  "home.night": "Good night",
  "home.shuffleAll": "Shuffle library",
  "home.recentlyPlayed": "Recently played",
  "home.recentlyAdded": "Recently added",
  "home.rediscover": "Rediscover",
  "home.seeAll": "See all",
  "home.welcome": "Welcome to Yorify",
  "home.welcomeText": "Choose the folder where your music lives. Yorify reads it once, then opens instantly every time.",
  "home.addFolder": "Add music folder",

  // sorting
  "sort.label": "Sort by",
  "sort.title": "Title",
  "sort.artist": "Artist",
  "sort.album": "Album",
  "sort.year": "Year",
  "sort.recent": "Recently added",
  "sort.plays": "Most played",
  "sort.duration": "Longest",

  // album / artist / playlist pages
  "kind.album": "Album",
  "kind.artist": "Artist",
  "kind.playlist": "Playlist",
  "action.play": "Play",
  "action.pause": "Pause",
  "action.shuffle": "Shuffle",
  "action.playNext": "Play next",
  "action.addToQueue": "Add to queue",
  "action.addToPlaylist": "Add to playlist",
  "action.newPlaylist": "New playlist…",
  "action.addFavorite": "Add to Favorites",
  "action.removeFavorite": "Remove from Favorites",
  "action.goToAlbum": "Go to album",
  "action.goToArtist": "Go to artist",
  "action.rename": "Rename…",
  "action.delete": "Delete",
  "action.remove": "Remove",
  "action.cancel": "Cancel",
  "action.save": "Save",
  "action.create": "Create",
  "action.close": "Close",
  "action.clear": "Clear",
  "album.disc": "Disc {n}",
  "album.notFound": "Album not found",
  "album.notFoundText": "It may have been removed from your library.",
  "artist.topSongs": "Top songs",
  "playlist.empty": "This playlist is empty. Right-click any song and choose Add to playlist.",
  "playlist.removeFrom": "Remove from this playlist",
  "playlist.rename": "Rename playlist",
  "playlist.delete": "Delete playlist",
  "playlist.deleteTitle": "Delete “{name}”?",
  "playlist.deleteText": "The songs stay in your library.",
  "playlist.defaultName": "New playlist",

  // toasts
  "toast.playingNext": "Playing next",
  "toast.addedToQueue": "Added to queue",
  "toast.created": "Created “{name}”",
  "toast.addedTo": "Added to “{name}”",
  "toast.removed": "Removed",
  "toast.playlistDeleted": "Playlist deleted",

  // search
  "search.results": "{n} results in {ms} ms",
  "search.none": "No results",
  "search.noneText": "Try a different spelling, or fewer words.",

  // favorites
  "fav.empty": "No favorites yet",
  "fav.emptyText": "Select the heart next to any song to keep it here.",

  // player
  "player.previous": "Previous",
  "player.next": "Next",
  "player.shuffle": "Shuffle",
  "player.repeat.off": "Repeat: off",
  "player.repeat.all": "Repeat: all",
  "player.repeat.one": "Repeat: one song",
  "player.queue": "Queue",
  "player.lyrics": "Lyrics",
  "player.equalizer": "Equalizer",
  "player.mute": "Mute",
  "player.unmute": "Unmute",
  "player.volume": "Volume",
  "player.position": "Position",
  "player.output": "Output: {rate} kHz",
  "player.error": "Couldn’t play a file: {error}",
  "player.nothing": "Nothing is playing.",

  // queue
  "queue.nowPlaying": "Now playing",
  "queue.upNext": "Up next",
  "queue.more": "+ {n} more",
  "queue.nothingNext": "Nothing up next.",
  "queue.empty": "The queue is empty. Play an album or a song to start.",

  // lyrics
  "lyrics.none": "No lyrics for this song",
  "lyrics.noneText": "Put a .lrc file with the same name next to the song, or add lyrics to its tags.",
  "lyrics.fromFile": "Synced from a .lrc file",
  "lyrics.fromTags": "From the song’s tags",
  "lyrics.loading": "Loading…",

  // equalizer
  "eq.on": "On",
  "eq.preset": "Preset",
  "eq.preamp": "Preamp",
  "eq.reset": "Reset",
  "eq.custom": "Custom",
  "eq.headroom": "Yorify lowers the volume by your largest boost, so the sound never clips. When off or flat, playback is bit-perfect.",
  "eq.preset.flat": "Flat",
  "eq.preset.bass": "Bass boost",
  "eq.preset.treble": "Treble boost",
  "eq.preset.vocal": "Vocal",
  "eq.preset.rock": "Rock",
  "eq.preset.pop": "Pop",
  "eq.preset.jazz": "Jazz",
  "eq.preset.classical": "Classical",
  "eq.preset.electronic": "Electronic",
  "eq.preset.acoustic": "Acoustic",
  "eq.preset.night": "Late night",

  // settings
  "settings.title": "Settings",
  "settings.folders": "Music folders",
  "settings.foldersHint": "Yorify checks these folders each time it opens. Only new or changed files are read, so it takes seconds.",
  "settings.noFolders": "No folders yet.",
  "settings.addFolder": "Add folder",
  "settings.rescan": "Rescan library",
  "settings.scanning": "Scanning…",
  "settings.lastScan": "Last scan: {found} files checked, {read} read, {removed} removed, in {secs} s.",
  "settings.unreadable": "{n} files couldn’t be read.",
  "settings.removeFolderTitle": "Remove this folder from your library?",
  "settings.removeFolderText": "{path}\n\nYour files are not deleted.",
  "settings.library": "Your library",
  "settings.ofMusic": "of music",
  "settings.onDisk": "on disk",
  "settings.appearance": "Appearance",
  "settings.theme": "Theme",
  "settings.theme.system": "System",
  "settings.theme.light": "Light",
  "settings.theme.dark": "Dark",
  "settings.language": "Language",
  "settings.playback": "Playback",
  "settings.playbackText": "Gapless playback is always on. The audio output follows each file’s own sample rate when your device supports it.",
  "settings.currentRate": "Current output: {rate} kHz.",
  "settings.mediaKeys": "Media keys and your system’s Now Playing controls work while Yorify is open.",
  "settings.shortcuts": "Keyboard shortcuts",
  "key.playPause": "Play or pause",
  "key.nextPrev": "Next or previous song",
  "key.seek": "Seek 10 seconds",
  "key.volume": "Volume",
  "key.search": "Search",
  "settings.about": "About",
  "settings.aboutText": "Yorify {version} is free and open source, made by YoRHa Software.",

  // names stored by the scanner
  "name.unknownArtist": "Unknown Artist",
  "name.unknownAlbum": "Unknown Album",
  "name.various": "Various Artists",
};

export type Key = keyof typeof en;

const fa: Record<Key, string> = {
  "nav.home": "خانه",
  "nav.albums": "آلبوم‌ها",
  "nav.artists": "هنرمندان",
  "nav.songs": "آهنگ‌ها",
  "nav.favorites": "علاقه‌مندی‌ها",
  "nav.playlists": "پلی‌لیست‌ها",
  "nav.settings": "تنظیمات",
  "nav.back": "عقب",
  "nav.forward": "جلو",
  "nav.search": "جستجو",
  "nav.newPlaylist": "پلی‌لیست تازه",
  "nav.playlistHint": "روی هر آهنگ راست‌کلیک کنید تا آن را به یک پلی‌لیست اضافه کنید.",

  "scan.discover": "در حال پیدا کردن موسیقی…",
  "scan.read": "در حال خواندن اطلاعات آهنگ‌ها…",
  "scan.albums": "در حال ساختن آلبوم‌ها…",
  "scan.covers": "در حال آماده کردن کاورها…",
  "scan.done": "تمام شد",
  "scan.failed": "اسکن انجام نشد: {error}",

  "count.song.one": "۱ آهنگ",
  "count.song.other": "{n} آهنگ",
  "count.album.one": "۱ آلبوم",
  "count.album.other": "{n} آلبوم",
  "count.artist.one": "۱ هنرمند",
  "count.artist.other": "{n} هنرمند",
  "dur.min": "{m} دقیقه",
  "dur.hr": "{h} ساعت و {m} دقیقه",

  "home.morning": "صبح بخیر",
  "home.afternoon": "عصر بخیر",
  "home.evening": "شب بخیر",
  "home.night": "شب خوش",
  "home.shuffleAll": "پخش تصادفی همه",
  "home.recentlyPlayed": "اخیراً شنیده‌اید",
  "home.recentlyAdded": "تازه اضافه‌شده",
  "home.rediscover": "دوباره بشنوید",
  "home.seeAll": "همه",
  "home.welcome": "به Yorify خوش آمدید",
  "home.welcomeText": "پوشه‌ای را که موسیقی‌هایتان در آن است انتخاب کنید. Yorify یک بار آن را می‌خواند و از آن به بعد فوری باز می‌شود.",
  "home.addFolder": "افزودن پوشهٔ موسیقی",

  "sort.label": "مرتب‌سازی",
  "sort.title": "نام",
  "sort.artist": "هنرمند",
  "sort.album": "آلبوم",
  "sort.year": "سال",
  "sort.recent": "تازه اضافه‌شده",
  "sort.plays": "پرپخش‌ترین",
  "sort.duration": "طولانی‌ترین",

  "kind.album": "آلبوم",
  "kind.artist": "هنرمند",
  "kind.playlist": "پلی‌لیست",
  "action.play": "پخش",
  "action.pause": "توقف",
  "action.shuffle": "پخش تصادفی",
  "action.playNext": "پخش بعدی",
  "action.addToQueue": "افزودن به صف",
  "action.addToPlaylist": "افزودن به پلی‌لیست",
  "action.newPlaylist": "پلی‌لیست تازه…",
  "action.addFavorite": "افزودن به علاقه‌مندی‌ها",
  "action.removeFavorite": "حذف از علاقه‌مندی‌ها",
  "action.goToAlbum": "رفتن به آلبوم",
  "action.goToArtist": "رفتن به هنرمند",
  "action.rename": "تغییر نام…",
  "action.delete": "حذف",
  "action.remove": "برداشتن",
  "action.cancel": "انصراف",
  "action.save": "ذخیره",
  "action.create": "ساختن",
  "action.close": "بستن",
  "action.clear": "پاک کردن",
  "album.disc": "دیسک {n}",
  "album.notFound": "آلبوم پیدا نشد",
  "album.notFoundText": "شاید از کتابخانهٔ شما حذف شده باشد.",
  "artist.topSongs": "آهنگ‌های محبوب",
  "playlist.empty": "این پلی‌لیست خالی است. روی هر آهنگ راست‌کلیک کنید و «افزودن به پلی‌لیست» را بزنید.",
  "playlist.removeFrom": "برداشتن از این پلی‌لیست",
  "playlist.rename": "تغییر نام پلی‌لیست",
  "playlist.delete": "حذف پلی‌لیست",
  "playlist.deleteTitle": "«{name}» حذف شود؟",
  "playlist.deleteText": "آهنگ‌ها در کتابخانهٔ شما می‌مانند.",
  "playlist.defaultName": "پلی‌لیست تازه",

  "toast.playingNext": "بعد از این آهنگ پخش می‌شود",
  "toast.addedToQueue": "به صف اضافه شد",
  "toast.created": "«{name}» ساخته شد",
  "toast.addedTo": "به «{name}» اضافه شد",
  "toast.removed": "برداشته شد",
  "toast.playlistDeleted": "پلی‌لیست حذف شد",

  "search.results": "{n} نتیجه در {ms} میلی‌ثانیه",
  "search.none": "نتیجه‌ای پیدا نشد",
  "search.noneText": "املای دیگری را امتحان کنید، یا کلمه‌های کمتری بنویسید.",

  "fav.empty": "هنوز علاقه‌مندی ندارید",
  "fav.emptyText": "قلب کنار هر آهنگ را بزنید تا اینجا بماند.",

  "player.previous": "قبلی",
  "player.next": "بعدی",
  "player.shuffle": "پخش تصادفی",
  "player.repeat.off": "تکرار: خاموش",
  "player.repeat.all": "تکرار: همه",
  "player.repeat.one": "تکرار: یک آهنگ",
  "player.queue": "صف پخش",
  "player.lyrics": "متن آهنگ",
  "player.equalizer": "اکولایزر",
  "player.mute": "بی‌صدا",
  "player.unmute": "صدادار",
  "player.volume": "بلندی صدا",
  "player.position": "زمان پخش",
  "player.output": "خروجی: {rate} کیلوهرتز",
  "player.error": "این فایل پخش نشد: {error}",
  "player.nothing": "چیزی در حال پخش نیست.",

  "queue.nowPlaying": "در حال پخش",
  "queue.upNext": "بعدی‌ها",
  "queue.more": "و {n} آهنگ دیگر",
  "queue.nothingNext": "آهنگ دیگری در صف نیست.",
  "queue.empty": "صف خالی است. یک آلبوم یا آهنگ را پخش کنید.",

  "lyrics.none": "متنی برای این آهنگ نیست",
  "lyrics.noneText": "یک فایل LRC هم‌نام کنار آهنگ بگذارید، یا متن را به اطلاعات آهنگ اضافه کنید.",
  "lyrics.fromFile": "هماهنگ، از فایل LRC",
  "lyrics.fromTags": "از اطلاعات خود آهنگ",
  "lyrics.loading": "در حال بارگذاری…",

  "eq.on": "روشن",
  "eq.preset": "پیش‌تنظیم",
  "eq.preamp": "پیش‌تقویت",
  "eq.reset": "بازنشانی",
  "eq.custom": "دلخواه",
  "eq.headroom": "Yorify صدا را به اندازهٔ بیشترین تقویت پایین می‌آورد تا صدا هیچ‌وقت خش‌دار نشود. وقتی اکولایزر خاموش یا صاف است، صدا بدون هیچ تغییری پخش می‌شود.",
  "eq.preset.flat": "صاف",
  "eq.preset.bass": "تقویت بم",
  "eq.preset.treble": "تقویت زیر",
  "eq.preset.vocal": "آواز",
  "eq.preset.rock": "راک",
  "eq.preset.pop": "پاپ",
  "eq.preset.jazz": "جاز",
  "eq.preset.classical": "کلاسیک",
  "eq.preset.electronic": "الکترونیک",
  "eq.preset.acoustic": "آکوستیک",
  "eq.preset.night": "آخر شب",

  "settings.title": "تنظیمات",
  "settings.folders": "پوشه‌های موسیقی",
  "settings.foldersHint": "Yorify هر بار که باز می‌شود این پوشه‌ها را بررسی می‌کند. فقط فایل‌های تازه یا تغییرکرده خوانده می‌شوند، پس چند ثانیه بیشتر طول نمی‌کشد.",
  "settings.noFolders": "هنوز پوشه‌ای اضافه نشده.",
  "settings.addFolder": "افزودن پوشه",
  "settings.rescan": "اسکن دوبارهٔ کتابخانه",
  "settings.scanning": "در حال اسکن…",
  "settings.lastScan": "آخرین اسکن: {found} فایل بررسی شد، {read} خوانده شد، {removed} حذف شد، در {secs} ثانیه.",
  "settings.unreadable": "{n} فایل خوانده نشد.",
  "settings.removeFolderTitle": "این پوشه از کتابخانه برداشته شود؟",
  "settings.removeFolderText": "{path}\n\nفایل‌های شما پاک نمی‌شوند.",
  "settings.library": "کتابخانهٔ شما",
  "settings.ofMusic": "موسیقی",
  "settings.onDisk": "روی دیسک",
  "settings.appearance": "ظاهر",
  "settings.theme": "پوسته",
  "settings.theme.system": "مثل سیستم",
  "settings.theme.light": "روشن",
  "settings.theme.dark": "تیره",
  "settings.language": "زبان",
  "settings.playback": "پخش",
  "settings.playbackText": "پخش بدون فاصله همیشه روشن است. اگر کارت صدای شما پشتیبانی کند، خروجی صدا با نرخ نمونه‌برداری خود هر فایل کار می‌کند.",
  "settings.currentRate": "خروجی فعلی: {rate} کیلوهرتز.",
  "settings.mediaKeys": "تا وقتی Yorify باز است، کلیدهای مدیا و کنترل‌های «در حال پخش» سیستم کار می‌کنند.",
  "settings.shortcuts": "میان‌برهای صفحه‌کلید",
  "key.playPause": "پخش یا توقف",
  "key.nextPrev": "آهنگ بعدی یا قبلی",
  "key.seek": "۱۰ ثانیه جلو یا عقب",
  "key.volume": "بلندی صدا",
  "key.search": "جستجو",
  "settings.about": "درباره",
  "settings.aboutText": "Yorify نسخهٔ {version} رایگان و متن‌باز است، ساختهٔ YoRHa Software.",

  "name.unknownArtist": "هنرمند ناشناس",
  "name.unknownAlbum": "آلبوم ناشناس",
  "name.various": "هنرمندان مختلف",
};

const dicts: Record<Lang, Record<Key, string>> = { en, fa };

function initialLang(): Lang {
  const saved = localStorage.getItem("lang");
  if (saved === "en" || saved === "fa") return saved;
  return navigator.language.toLowerCase().startsWith("fa") ? "fa" : "en";
}

export const i18n = $state<{ lang: Lang }>({ lang: initialLang() });

export const isRtl = () => i18n.lang === "fa";

export function setLang(lang: Lang) {
  i18n.lang = lang;
  localStorage.setItem("lang", lang);
  applyLang();
}

export function applyLang() {
  document.documentElement.lang = i18n.lang;
  document.documentElement.dir = isRtl() ? "rtl" : "ltr";
}

const FA_DIGITS = "۰۱۲۳۴۵۶۷۸۹";

/** Persian digits in Persian; leaves everything else alone. */
export function digits(s: string | number): string {
  const str = String(s);
  return i18n.lang === "fa" ? str.replace(/[0-9]/g, (d) => FA_DIGITS[+d]) : str;
}

export function t(key: Key, vars: Record<string, string | number> = {}): string {
  let s = dicts[i18n.lang][key] ?? en[key] ?? key;
  for (const [k, v] of Object.entries(vars)) s = s.replaceAll(`{${k}}`, typeof v === "number" ? num(v) : v);
  return s;
}

export function num(n: number): string {
  return n.toLocaleString(i18n.lang === "fa" ? "fa-IR" : "en-US");
}

export function count(n: number, word: "song" | "album" | "artist"): string {
  return t(n === 1 ? (`count.${word}.one` as Key) : (`count.${word}.other` as Key), { n });
}

/** Translates the placeholder names the scanner stores. */
export function name(s: string): string {
  if (s === "Unknown Artist") return t("name.unknownArtist");
  if (s === "Unknown Album") return t("name.unknownAlbum");
  if (s === "Various Artists") return t("name.various");
  return s;
}
