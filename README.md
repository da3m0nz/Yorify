<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/brand/banner-dark.svg">
    <img src=".github/brand/banner-light.svg" alt="Yorify: A fast, beautiful player for your own music." width="100%">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/da3m0nz/Yorify/releases/latest"><img src=".github/brand/badge-download.svg" alt="Download the latest release" height="24"></a>
  <img src=".github/brand/badge-platforms.svg" alt="Platforms" height="24">
  <a href="https://github.com/da3m0nz"><img src=".github/brand/badge-yorha.svg" alt="Made by YoRHa Software" height="24"></a>
</p>

<p align="center">
  <a href="#download"><b>Download</b></a> &nbsp;·&nbsp;
  <a href="#features"><b>Features</b></a> &nbsp;·&nbsp;
  <a href="#build-from-source"><b>Build from source</b></a> &nbsp;·&nbsp;
  <a href="#contributors"><b>Contributors</b></a> &nbsp;·&nbsp;
  <a href="#فارسی"><b>فارسی</b></a>
</p>

Yorify plays the music on your own computer, beautifully and fast. Point it at your music folder and you get the feel of a streaming app (albums, artists, instant search, playlists, synced lyrics) for the files you own, in full quality. It runs on Windows, macOS and Linux, in English and Persian.

<p align="center"><img src="docs/screenshot-en.png" alt="Yorify: album grid and player" width="900"></p>

## Download

| Platform | File | Installs to |
|---|---|---|
| Windows 10 and 11 | [`Yorify-Windows-Setup.exe`](https://github.com/da3m0nz/Yorify/releases/latest/download/Yorify-Windows-Setup.exe) | `C:\Program Files\YoRHa Software\Yorify` |
| macOS 11+ (Apple Silicon and Intel) | [`Yorify-macOS.pkg`](https://github.com/da3m0nz/Yorify/releases/latest/download/Yorify-macOS.pkg) | `/Applications/YoRHa Software` |
| Ubuntu / Debian | [`Yorify-Linux-amd64.deb`](https://github.com/da3m0nz/Yorify/releases/latest/download/Yorify-Linux-amd64.deb) | `/opt/yorha-software/yorify` |
| Any Linux | [`Yorify-Linux-x86_64.AppImage`](https://github.com/da3m0nz/Yorify/releases/latest/download/Yorify-Linux-x86_64.AppImage) | Runs without installing |

All versions are on the [Releases](https://github.com/da3m0nz/Yorify/releases) page, each with a `SHA256SUMS.txt` file.

## Installation notice

YoRHa Software apps are free and open source. We don't buy code-signing certificates, so your operating system shows a warning the first time you run an installer. This is expected: every release is built by GitHub Actions straight from this repository.

### Windows
1. Run `Yorify-Windows-Setup.exe`.
2. If **"Windows protected your PC"** appears, click **More info**.
3. Click **Run anyway**.
4. When Windows asks **"Do you want to allow this app to make changes to your device?"**, click **Yes**. The installer needs administrator rights to put the app in `C:\Program Files\YoRHa Software`.

### macOS
1. Open `Yorify-macOS.pkg`.
2. If macOS says the installer **"cannot be opened"**, click **Done**.
3. Open **System Settings → Privacy & Security**.
4. Scroll down and click **Open Anyway** next to the installer's name.
5. Confirm with your password and continue the installation.

### Linux
No warning is shown. Install the `.deb` with `sudo apt install ./Yorify-Linux-amd64.deb`, or make the AppImage executable and run it:
`chmod +x Yorify-Linux-x86_64.AppImage`

### Verify your download (optional)
Each release includes a `SHA256SUMS.txt` file. Compare it with:
- **Windows (PowerShell):** `Get-FileHash .\Yorify-Windows-Setup.exe`
- **macOS / Linux:** `shasum -a 256 -c SHA256SUMS.txt --ignore-missing`

## Features

- **Your library, instantly.** Yorify reads your folders once (about 20,000 songs in under 10 seconds), then opens in a fraction of a second. It watches the folders, so new or changed songs appear on their own.
- **Fast everywhere.** Search answers in a few milliseconds, and the album grid and song list stay smooth with tens of thousands of items.
- **Albums done right.** Multi-disc albums in `CD1`/`Disc 2` folders are merged, compilations stay together, and artwork comes from the file or from `cover.jpg` in the folder.
- **Browse your way:** albums, artists, songs, genres, decades and your folders, plus smart playlists (most played this month, recently added, never played, forgotten favorites, hi-res, most played).
- **Full quality.** FLAC, ALAC, AAC/M4A, MP3, WAV, AIFF, OGG, Opus, WavPack, APE and DSD (DSF/DFF). Gapless playback, and the output follows each file's own sample rate (44.1, 48, 96, 192 kHz…) when your device supports it. Choose the output device (your DAC), and on Windows use exclusive mode for bit-perfect playback. DSD can go to your DAC unchanged as DoP.
- **CUE sheets.** A whole CD in one FLAC, APE or WavPack file with a `.cue` sheet shows as separate songs, and still plays gapless.
- **Even loudness.** ReplayGain by song or by album (Automatic keeps an album's own dynamics), and Yorify can measure songs that don't have it (EBU R128). Optional crossfade, which never touches the gaps inside an album.
- **Playback your way.** Speed from 0.5× to 2× without changing the pitch, a sleep timer that fades out, "Stop after this song", and long files (audiobooks, podcasts, mixes) that continue where you left off. Balance, mono and headphone crossfeed; with all of them off, playback stays bit-perfect.
- **Synced lyrics.** From a `.lrc` file next to the song or from its tags, or found online on request (LRCLIB). The current line follows the music; click a line to jump there. Persian `.lrc` files in older encodings work too. Write or fix lyrics in Yorify and sync them by tapping along.
- **Equalizer.** Ten bands with presets and a live response curve. It lowers the volume by your largest boost, so the sound never clips; when it's off or flat, playback is bit-perfect.
- **Effects and sound options.** Reverb, echo, chorus, flanger, bass boost, enhancer, voice remover (karaoke) and pitch shift without a speed change. Fades on pause and seek, a gap between songs, skipping silence, surround mixed to stereo, a fixed output sample rate, and peak normalization.
- **Now Playing, mini player and tray.** A full-screen view with big artwork, lyrics and a live spectrum, a small always-on-top player, controls in the menu bar or tray, and global shortcuts that work while Yorify is in the background.
- **Media keys.** Play, pause, next, previous and seeking from your keyboard, headphones, macOS Now Playing, the Windows media overlay and Linux (MPRIS).
- **Picks up where you left off.** The queue and position are restored when you open Yorify again.
- **Drag and drop.** Drop files or folders onto the window to play them, drag songs onto a playlist, and drag to reorder playlists and the queue. Select many songs with ⌘/Ctrl and ⇧.
- **Edit your music.** Change titles, artists, albums, genres, years, composer, BPM, key, comments, lyrics and covers for one song or many; find tags online (MusicBrainz) and album artwork (iTunes), fill tags from file names, and undo the last change. Add chapters to long files.
- **Playlists your way.** Smart playlists you build from rules, tabs for the playlists you have open, grouping by album, bookmarks anywhere in a song, ratings from how often you listen, and M3U, PLS and XSPF import and export.
- **Keep it tidy.** Star ratings, filters and sorting by format, quality, bitrate, year and rating, duplicate songs, missing files, and renaming files into folders from their tags, with a preview first.
- **Convert for your phone.** MP3 (LAME: V0, 320 or 192 kbps), Opus, Ogg Vorbis, FLAC or WAV, or any command-line encoder you have, with tags and artwork. Normalize loudness on the way, or merge songs into one file with a CUE sheet. Your originals stay as they are.
- **Scheduler and alarm clock.** Pause, quit, or put the computer to sleep or shut it down at a time, after a while, or when the music or a conversion ends; wake up to music that rises slowly.
- **Your listening.** Listening time, top songs, artists, albums and genres, by month, year or all time.
- **Last.fm scrobbling,** and updates from inside the app.
- **Light and dark** (or follow the system), skins (see [docs/skins.md](docs/skins.md)), Now Playing coloured by the artwork, **English and Persian** with a full right-to-left layout, keyboard shortcuts and screen-reader labels.
- **Safe with external drives.** If a music drive isn't connected, its albums stay in your library.

<p align="center"><img src="docs/screenshot-fa.png" alt="Yorify in Persian, dark theme, with synced lyrics" width="900"></p>

### Keyboard shortcuts

| Keys | Action |
|---|---|
| `Space` | Play or pause |
| `⌘/Ctrl` + `→` / `←` | Next or previous song |
| `⇧` + `→` / `←` | Seek 10 seconds |
| `⌘/Ctrl` + `↑` / `↓` | Volume |
| `⌘/Ctrl` + `F` | Search |

Global shortcuts (work while Yorify is in the background; turn them off in Settings):

| Keys | Action |
|---|---|
| `⌘⌥` / `Ctrl+Alt` + `P` | Play or pause |
| `⌘⌥` / `Ctrl+Alt` + `→` / `←` | Next or previous song |
| `⌘⌥` / `Ctrl+Alt` + `Y` | Show Yorify |
| `⌘⌥` / `Ctrl+Alt` + `M` | Mini player |

## Build from source

Requirements: [Node.js 22+](https://nodejs.org), [Rust](https://rustup.rs) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS (on Linux also `libasound2-dev`).

```bash
npm install
npm run tauri dev      # run the app with hot reload
npm run tauri build    # build an installer for the current OS
```

Tests:

```bash
npm run check
scripts/make-test-library.sh /tmp/yorify-lib
YORIFY_TEST_LIB=/tmp/yorify-lib cargo test --manifest-path src-tauri/Cargo.toml
```

Two more test sets run by hand: `src-tauri/tests/engine.rs` plays through a real sound device (PulseAudio null sink; see its header), and `src-tauri/tests/online.rs` checks the online lyrics and artwork services.

## Builds and releases

On every pull request and push to `main`, GitHub Actions runs the tests, builds all installers, installs and uninstalls each one on a clean Windows, macOS and Linux machine, and keeps the files as the run's **Artifacts**. The installers share one layout with every YoRHa Software app:

| | Windows | macOS | Linux |
|---|---|---|---|
| Installer | NSIS (`src-tauri/windows/installer.nsi`) | Installer package (`scripts/macos-pkg.sh`) | `.deb` (`scripts/linux-deb.sh`) and AppImage |
| Location | `C:\Program Files\YoRHa Software\Yorify` (for every user; asks for administrator rights) | `/Applications/YoRHa Software/` | `/opt/yorha-software/yorify` |
| Menu | Start → YoRHa Software | Launchpad | Applications → Audio |

Versions follow [semantic versioning](https://semver.org): `1.0.1` for fixes, `1.1.0` for new features, `2.0.0` for big changes. To publish a release, push a version tag (`git tag v1.0.0 && git push origin v1.0.0`) or use **Actions → Build → Run workflow** and tick **release**. CI creates a **draft** GitHub Release with the installers, `SHA256SUMS.txt` and the notes from `docs/releases/<tag>.md` (one file per version). Review it and publish it.

Two features need repository secrets (**Settings → Secrets and variables → Actions**). Without them, builds still work and those features are simply off:

| Secret | What it's for |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Signs in-app updates. Make a key pair with `npx tauri signer generate -w yorify.key`, put the public key in `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`, and keep the private key safe: if it's lost, installed copies can't update anymore. |
| `LASTFM_API_KEY`, `LASTFM_API_SECRET` | Last.fm scrobbling. Create an API account at [last.fm/api/account/create](https://www.last.fm/api/account/create). |

The app checks `latest.json` in the newest release, which the release job makes from the signed update files.

## How it works

| Part | What it does |
|---|---|
| `src-tauri/src/scanner.rs` | Reads tags in parallel (lofty + rayon), groups albums, makes 512 px artwork thumbnails (SIMD resize, scaled JPEG decoding) |
| `src-tauri/src/db.rs` | SQLite with an FTS5 full-text index for instant prefix search |
| `src-tauri/src/decoder.rs` | symphonia decoder with gapless trimming and sample-accurate seeking; APE, WavPack, Opus and DSD (converted to PCM) |
| `src-tauri/src/player.rs` | Audio engine thread: queue, gapless hand-over, crossfade, ReplayGain, sample-rate matching, resume, recovery when a device stops |
| `src-tauri/src/output.rs` | Output devices, and WASAPI exclusive mode on Windows |
| `src-tauri/src/loudness.rs` | EBU R128 loudness measuring for songs without ReplayGain |
| `src-tauri/src/eq.rs` | 10-band biquad equalizer with automatic headroom |
| `src-tauri/src/lyrics.rs` | LRC and tag lyrics (UTF-8, UTF-16, Windows-1256) |
| `src-tauri/src/media.rs` | Media keys and Now Playing through souvlaki |
| `src-tauri/src/watcher.rs` | Watches the music folders and rescans on changes |
| `src-tauri/src/tags.rs` | Tag and cover editing (lofty) |
| `src-tauri/src/online.rs`, `lastfm.rs` | Online lyrics (LRCLIB), artwork (iTunes) and Last.fm scrobbling |
| `src-tauri/src/m3u.rs`, `tray.rs` | M3U import and export; tray menu, mini player and global shortcuts |
| `src-tauri/src/convert.rs` | Converting to MP3 (LAME), FLAC (flacenc) and WAV |
| `src-tauri/src/listening.rs`, `skins.rs` | Listening stats; reading and checking skins |
| `src/` | Svelte 5 interface: virtualised grids and lists, English and Persian |

Your library database, play counts and artwork cache are stored in the app's data folder; your music files are only changed when you edit their info or save artwork into them.

## Contributors

<table>
  <tr>
    <td align="center" width="140">
      <a href="https://github.com/da3m0nz"><img src="https://github.com/da3m0nz.png?size=160" width="72" alt=""><br><b>Da3m0nZ</b></a><br>
      <sub>Design · Product</sub>
    </td>
    <td align="center" width="140">
      <a href="https://github.com/claude"><img src="https://github.com/claude.png?size=160" width="72" alt=""><br><b>Claude</b></a><br>
      <sub>Engineering</sub>
    </td>
  </tr>
</table>

Ideas, bug reports and pull requests are welcome. See [CONTRIBUTING.md](.github/CONTRIBUTING.md).

## License

© 2026 YoRHa Software. Yorify's code is released under the [GNU General Public License, version 3](LICENSE) or (at your option) any later version.

The interface fonts [Inter](https://rsms.me/inter/) and [Vazirmatn](https://github.com/rastikerdar/vazirmatn) are included under the SIL Open Font License (`src/assets/fonts/OFL-*.txt`).

---

## ‏فارسی

<div dir="rtl">

‏**Yorify** موسیقی‌های روی کامپیوتر خودتان را سریع و زیبا پخش می‌کند. پوشهٔ موسیقی‌تان را به آن بدهید تا حس یک اپ استریم (آلبوم‌ها، هنرمندان، جستجوی فوری، پلی‌لیست و متن هماهنگ آهنگ) را برای فایل‌های خودتان با کیفیت کامل داشته باشید. نسخهٔ ویندوز، مک و لینوکس دارد و رابطش کاملاً فارسی است.

### ‏دریافت

| ‏سیستم | ‏فایل | ‏محل نصب |
|---|---|---|
| ویندوز ۱۰ و ۱۱ | [Yorify-Windows-Setup.exe](https://github.com/da3m0nz/Yorify/releases/latest/download/Yorify-Windows-Setup.exe) | `C:\Program Files\YoRHa Software\Yorify` |
| مک ۱۱ به بعد (اپل سیلیکون و اینتل) | [Yorify-macOS.pkg](https://github.com/da3m0nz/Yorify/releases/latest/download/Yorify-macOS.pkg) | `/Applications/YoRHa Software` |
| اوبونتو و دبیان | [Yorify-Linux-amd64.deb](https://github.com/da3m0nz/Yorify/releases/latest/download/Yorify-Linux-amd64.deb) | `/opt/yorha-software/yorify` |
| هر لینوکسی | [Yorify-Linux-x86_64.AppImage](https://github.com/da3m0nz/Yorify/releases/latest/download/Yorify-Linux-x86_64.AppImage) | بدون نصب اجرا می‌شود |

‏همهٔ برنامه‌های YoRHa Software در پوشهٔ **YoRHa Software** نصب می‌شوند. در ویندوز، فایل نصب دسترسی مدیر (Administrator) می‌گیرد و برنامه را برای همهٔ کاربران نصب می‌کند.

### ‏نکتهٔ نصب

‏برنامه‌های YoRHa Software رایگان و متن‌باز هستند. ما گواهی پولی امضای دیجیتال نمی‌خریم؛ برای همین بار اولی که فایل نصب را اجرا می‌کنید، سیستم‌عامل هشدار می‌دهد. این طبیعی است: همهٔ نسخه‌ها را GitHub Actions مستقیماً از همین مخزن می‌سازد.

- ‏**ویندوز:** اگر پیام «Windows protected your PC» آمد، روی **More info** و بعد **Run anyway** بزنید. وقتی ویندوز برای دسترسی مدیر سؤال کرد، **Yes** را بزنید.
- ‏**مک:** اگر پیام داد که فایل نصب «cannot be opened»، روی **Done** بزنید. به **System Settings ← Privacy & Security** بروید، پایین صفحه کنار نام فایل روی **Open Anyway** بزنید و با رمز عبور تأیید کنید.
- ‏**لینوکس:** هشداری نمی‌بینید.

‏برای اطمینان از سالم بودن فایل، آن را با `SHA256SUMS.txt` همان نسخه مقایسه کنید.
### ‏امکانات

- ‏**کتابخانهٔ شما، فوری:** پوشه‌ها یک بار خوانده می‌شوند (حدود ۲۰ هزار آهنگ در کمتر از ۱۰ ثانیه) و از آن به بعد برنامه در کسری از ثانیه باز می‌شود. Yorify پوشه‌ها را زیر نظر دارد و آهنگ‌های تازه یا تغییرکرده خودشان اضافه می‌شوند.
- ‏**سریع در همه‌جا:** جستجو در چند میلی‌ثانیه جواب می‌دهد و فهرست آلبوم‌ها و آهنگ‌ها با ده‌ها هزار مورد هم روان می‌ماند.
- ‏**آلبوم‌های مرتب:** آلبوم‌های چنددیسکی (پوشه‌های `CD1` و `Disc 2`) یکی می‌شوند، مجموعه‌ها کنار هم می‌مانند و کاور از خود فایل یا از `cover.jpg` پوشه خوانده می‌شود.
- ‏**مرور به روش شما:** آلبوم‌ها، هنرمندان، آهنگ‌ها، ژانرها، دهه‌ها و پوشه‌های خودتان، به‌علاوهٔ پلی‌لیست‌های هوشمند (پرپخش‌های این ماه، تازه اضافه‌شده‌ها، هرگز پخش‌نشده‌ها، علاقه‌مندی‌های فراموش‌شده، Hi-Res و پرپخش‌ترین‌ها).
- ‏**کیفیت کامل:** FLAC، ALAC، AAC/M4A، MP3، WAV، AIFF، OGG، Opus، WavPack، APE و DSD (DSF/DFF). پخش بدون فاصله، و اگر کارت صدا پشتیبانی کند خروجی با نرخ نمونه‌برداری خود هر فایل کار می‌کند. کارت صدای خروجی (DAC) را انتخاب کنید و در ویندوز با حالت انحصاری صدا را بدون هیچ تغییری بشنوید. DSD می‌تواند بدون تغییر و به‌صورت DoP به DAC برسد.
- ‏**فایل‌های CUE:** یک سی‌دی کامل در یک فایل FLAC، APE یا WavPack همراه فایل `.cue`، به شکل آهنگ‌های جدا نمایش داده می‌شود و باز هم بدون فاصله پخش می‌شود.
- ‏**بلندی صدای یکسان:** ReplayGain برای هر آهنگ یا هر آلبوم (حالت خودکار دینامیک آلبوم را حفظ می‌کند) و Yorify می‌تواند بلندی آهنگ‌هایی را که این اطلاعات را ندارند اندازه بگیرد (EBU R128). محو شدن بین آهنگ‌ها هم هست، ولی هیچ‌وقت به آهنگ‌های پشت‌سرهم یک آلبوم دست نمی‌زند.
- ‏**پخش به سلیقهٔ شما:** سرعت پخش از ۰٫۵ تا ۲ برابر بدون تغییر زیر و بمی صدا، تایمر خواب که صدا را آرام کم می‌کند، «توقف بعد از این آهنگ»، و فایل‌های طولانی (کتاب صوتی، پادکست، میکس) که از همان جایی که رها کرده‌اید ادامه پیدا می‌کنند. بالانس، مونو و Crossfeed برای هدفون؛ وقتی همه خاموش‌اند، صدا بدون هیچ تغییری پخش می‌شود.
- ‏**متن هماهنگ آهنگ:** از فایل `.lrc` کنار آهنگ یا از اطلاعات خود آهنگ، یا اگر بخواهید از اینترنت (LRCLIB). خط فعلی همراه موسیقی جلو می‌رود و با کلیک روی هر خط به همان‌جا می‌روید. فایل‌های LRC فارسی با رمزگذاری قدیمی (Windows-1256) هم درست نمایش داده می‌شوند. متن آهنگ را در Yorify بنویسید یا اصلاح کنید و با زدن کلید هم‌زمان با آهنگ، هماهنگش کنید.
- ‏**اکولایزر:** ده باند با پیش‌تنظیم‌ها و نمودار زنده. صدا به اندازهٔ بیشترین تقویت پایین می‌آید تا هیچ‌وقت خش‌دار نشود؛ وقتی خاموش یا صاف است، صدا بدون هیچ تغییری پخش می‌شود.
- ‏**افکت‌ها و تنظیمات صدا:** طنین، پژواک، کُر، فلنجر، تقویت بم، شفاف‌کننده، حذف صدای خواننده (کارائوکه) و تغییر زیروبمی بدون تغییر سرعت. محو شدن هنگام مکث و جابه‌جایی، فاصله بین آهنگ‌ها، رد شدن از سکوت، تبدیل صدای فراگیر به استریو، نرخ نمونه‌برداری ثابت برای خروجی و یکسان‌سازی بر اساس اوج صدا.
- ‏**صفحهٔ در حال پخش، پخش‌کنندهٔ کوچک و منوی سیستم:** نمای تمام‌صفحه با کاور بزرگ و متن آهنگ، پخش‌کنندهٔ کوچکی که همیشه رو است، کنترل از نوار منو یا سینی سیستم، و میان‌برهای سراسری که وقتی Yorify پشت پنجره‌های دیگر است هم کار می‌کنند.
- ‏**کلیدهای مدیا:** پخش، توقف، بعدی، قبلی و جابه‌جایی از صفحه‌کلید، هدفون، Now Playing مک، منوی مدیای ویندوز و لینوکس (MPRIS).
- ‏**ادامه از همان‌جا:** صف پخش و جای آهنگ وقتی دوباره Yorify را باز می‌کنید برمی‌گردند.
- ‏**کشیدن و رها کردن:** فایل یا پوشه را روی پنجره بیندازید تا پخش شود، آهنگ‌ها را روی پلی‌لیست بکشید و ترتیب پلی‌لیست و صف را با کشیدن عوض کنید. با ⌘/Ctrl و ⇧ چند آهنگ را با هم انتخاب کنید.
- ‏**ویرایش موسیقی:** نام، هنرمند، آلبوم، ژانر، سال، آهنگساز، ضرب، گام، توضیح، متن ترانه و کاور را برای یک یا چند آهنگ عوض کنید؛ اطلاعات آهنگ را از اینترنت (MusicBrainz) و کاور آلبوم را از iTunes پیدا کنید، اطلاعات را از نام فایل‌ها پر کنید و آخرین تغییر را برگردانید. به فایل‌های طولانی فصل اضافه کنید.
- ‏**پلی‌لیست به روش شما:** پلی‌لیست هوشمند با قانون‌های خودتان، زبانه برای پلی‌لیست‌های باز، دسته‌بندی بر اساس آلبوم، نشانک در هر جای آهنگ، امتیاز از روی دفعات شنیدن، و ورود و ذخیرهٔ M3U، PLS و XSPF.
- ‏**کتابخانهٔ مرتب:** امتیاز ستاره‌ای، فیلتر و مرتب‌سازی بر اساس فرمت، کیفیت، بیت‌ریت، سال و امتیاز، پیدا کردن آهنگ‌های تکراری و فایل‌های پیدانشده، و تغییر نام و مرتب کردن فایل‌ها در پوشه‌ها از روی اطلاعاتشان، با پیش‌نمایش.
- ‏**تبدیل برای گوشی:** MP3 (با LAME: V0، ۳۲۰ یا ۱۹۲ کیلوبیت)، Opus، Ogg Vorbis، FLAC یا WAV، یا هر رمزگذار خط فرمانی که دارید، همراه با اطلاعات آهنگ و کاور. در همان حال بلندی صدا را یکسان کنید یا آهنگ‌ها را با یک فایل CUE در یک فایل یکی کنید. فایل‌های اصلی دست‌نخورده می‌مانند.
- ‏**زمان‌بند و زنگ هشدار:** توقف، بستن برنامه، یا خواباندن و خاموش کردن رایانه در یک ساعت مشخص، پس از مدتی، یا وقتی پخش یا تبدیل تمام شد؛ و بیدار شدن با موسیقی‌ای که آرام بلند می‌شود.
- ‏**آمار شنیدن:** زمان شنیدن، آهنگ‌ها، هنرمندان، آلبوم‌ها و ژانرهای برتر، برای این ماه، یک سال یا همهٔ زمان‌ها.
- ‏**ثبت آهنگ‌ها در Last.fm** و به‌روزرسانی از داخل برنامه.
- ‏**تم روشن و تیره** (یا مثل سیستم)، پوسته‌ها (راهنما در [docs/skins.md](docs/skins.md))، صفحهٔ «در حال پخش» به رنگ کاور، **فارسی و انگلیسی** با چیدمان کامل راست‌به‌چپ، میان‌برهای صفحه‌کلید و برچسب برای صفحه‌خوان.
- ‏**امن برای هارد اکسترنال:** اگر هارد موسیقی وصل نباشد، آلبوم‌هایش از کتابخانه پاک نمی‌شوند.

### ‏میان‌برها

- ‏`Space` پخش یا توقف · `⌘/Ctrl` + `→`/`←` آهنگ بعدی یا قبلی · `⇧` + `→`/`←` ۱۰ ثانیه جلو یا عقب · `⌘/Ctrl` + `↑`/`↓` بلندی صدا · `⌘/Ctrl` + `F` جستجو
- ‏میان‌برهای سراسری: `⌘⌥` یا `Ctrl+Alt` با `P` پخش یا توقف · با `→`/`←` آهنگ بعدی یا قبلی · با `Y` نمایش Yorify · با `M` پخش‌کنندهٔ کوچک

### ‏ساخت از سورس

`npm install` و بعد `npm run tauri dev`. جزئیات در بخش [Build from source](#build-from-source).

</div>

---

<p align="center">
  <a href="https://github.com/da3m0nz">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset=".github/brand/logo-paper.svg">
      <img src=".github/brand/logo-ink.svg" alt="YoRHa Software" height="40">
    </picture>
  </a>
</p>
<p align="center"><sub>Designed by <a href="https://github.com/da3m0nz">Da3m0nZ</a> · Built with <a href="https://github.com/claude">Claude</a> · © 2026 YoRHa Software</sub></p>
