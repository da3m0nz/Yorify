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

- **Your library, instantly.** Yorify reads your folders once (about 20,000 songs in under 10 seconds), then opens in a fraction of a second: later scans only read new or changed files.
- **Fast everywhere.** Search answers in a few milliseconds, and the album grid and song list stay smooth with tens of thousands of items.
- **Albums done right.** Multi-disc albums in `CD1`/`Disc 2` folders are merged, compilations stay together, and artwork comes from the file or from `cover.jpg` in the folder.
- **Full quality.** FLAC, ALAC, AAC/M4A, MP3, WAV, AIFF and OGG. Gapless playback, and the audio output follows each file's own sample rate (44.1, 48, 96, 192 kHz…) when your device supports it. Hi-res files are marked in gold.
- **Synced lyrics.** From a `.lrc` file next to the song, or from the song's tags. The current line follows the music; click a line to jump there. Persian `.lrc` files in older encodings work too.
- **Equalizer.** Ten bands with presets and a live response curve. It lowers the volume by your largest boost, so the sound never clips; when it's off or flat, playback is bit-perfect.
- **Media keys.** Play, pause, next, previous and seeking from your keyboard, headphones, macOS Now Playing, the Windows media overlay and Linux (MPRIS).
- **Queue, playlists and favorites,** play counts, recently added and recently played.
- **Light and dark** (or follow the system), **English and Persian** with a full right-to-left layout, keyboard shortcuts and screen-reader labels.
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

## Builds and releases

On every pull request and push to `main`, GitHub Actions runs the tests, builds all installers, installs and uninstalls each one on a clean Windows, macOS and Linux machine, and keeps the files as the run's **Artifacts**. The installers share one layout with every YoRHa Software app:

| | Windows | macOS | Linux |
|---|---|---|---|
| Installer | NSIS (`src-tauri/windows/installer.nsi`) | Installer package (`scripts/macos-pkg.sh`) | `.deb` (`scripts/linux-deb.sh`) and AppImage |
| Location | `C:\Program Files\YoRHa Software\Yorify` (for every user; asks for administrator rights) | `/Applications/YoRHa Software/` | `/opt/yorha-software/yorify` |
| Menu | Start → YoRHa Software | Launchpad | Applications → Audio |

Versions follow [semantic versioning](https://semver.org): `1.0.1` for fixes, `1.1.0` for new features, `2.0.0` for big changes. To publish a release, push a version tag (`git tag v1.0.0 && git push origin v1.0.0`) or use **Actions → Build → Run workflow** and tick **release**. CI creates a **draft** GitHub Release with the installers, `SHA256SUMS.txt` and the notes from `docs/releases/<tag>.md` (one file per version). Review it and publish it.

## How it works

| Part | What it does |
|---|---|
| `src-tauri/src/scanner.rs` | Reads tags in parallel (lofty + rayon), groups albums, makes 512 px artwork thumbnails (SIMD resize, scaled JPEG decoding) |
| `src-tauri/src/db.rs` | SQLite with an FTS5 full-text index for instant prefix search |
| `src-tauri/src/decoder.rs` | symphonia decoder with gapless trimming and sample-accurate seeking |
| `src-tauri/src/player.rs` | Audio engine thread: queue, gapless hand-over, sample-rate matching |
| `src-tauri/src/eq.rs` | 10-band biquad equalizer with automatic headroom |
| `src-tauri/src/lyrics.rs` | LRC and tag lyrics (UTF-8, UTF-16, Windows-1256) |
| `src-tauri/src/media.rs` | Media keys and Now Playing through souvlaki |
| `src/` | Svelte 5 interface: virtualised grids and lists, English and Persian |

Your library database, play counts and artwork cache are stored in the app's data folder; your music files are only read, never changed.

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

- ‏**کتابخانهٔ شما، فوری:** پوشه‌ها یک بار خوانده می‌شوند (حدود ۲۰ هزار آهنگ در کمتر از ۱۰ ثانیه) و از آن به بعد برنامه در کسری از ثانیه باز می‌شود؛ فقط فایل‌های تازه یا تغییرکرده دوباره خوانده می‌شوند.
- ‏**سریع در همه‌جا:** جستجو در چند میلی‌ثانیه جواب می‌دهد و فهرست آلبوم‌ها و آهنگ‌ها با ده‌ها هزار مورد هم روان می‌ماند.
- ‏**آلبوم‌های مرتب:** آلبوم‌های چنددیسکی (پوشه‌های `CD1` و `Disc 2`) یکی می‌شوند، مجموعه‌ها کنار هم می‌مانند و کاور از خود فایل یا از `cover.jpg` پوشه خوانده می‌شود.
- ‏**کیفیت کامل:** FLAC، ALAC، AAC/M4A، MP3، WAV، AIFF و OGG. پخش بدون فاصله، و اگر کارت صدا پشتیبانی کند خروجی صدا با نرخ نمونه‌برداری خود هر فایل کار می‌کند. فایل‌های Hi-Res با رنگ طلایی مشخص می‌شوند.
- ‏**متن هماهنگ آهنگ:** از فایل `.lrc` کنار آهنگ یا از اطلاعات خود آهنگ. خط فعلی همراه موسیقی جلو می‌رود و با کلیک روی هر خط به همان‌جا می‌روید. فایل‌های LRC فارسی با رمزگذاری قدیمی (Windows-1256) هم درست نمایش داده می‌شوند.
- ‏**اکولایزر:** ده باند با پیش‌تنظیم‌ها و نمودار زنده. صدا به اندازهٔ بیشترین تقویت پایین می‌آید تا هیچ‌وقت خش‌دار نشود؛ وقتی خاموش یا صاف است، صدا بدون هیچ تغییری پخش می‌شود.
- ‏**کلیدهای مدیا:** پخش، توقف، بعدی، قبلی و جابه‌جایی از صفحه‌کلید، هدفون، Now Playing مک، منوی مدیای ویندوز و لینوکس (MPRIS).
- ‏**صف پخش، پلی‌لیست و علاقه‌مندی‌ها،** تعداد پخش، تازه اضافه‌شده‌ها و اخیراً شنیده‌شده‌ها.
- ‏**تم روشن و تیره** (یا مثل سیستم)، **فارسی و انگلیسی** با چیدمان کامل راست‌به‌چپ، میان‌برهای صفحه‌کلید و برچسب برای صفحه‌خوان.
- ‏**امن برای هارد اکسترنال:** اگر هارد موسیقی وصل نباشد، آلبوم‌هایش از کتابخانه پاک نمی‌شوند.

### ‏میان‌برها

- ‏`Space` پخش یا توقف · `⌘/Ctrl` + `→`/`←` آهنگ بعدی یا قبلی · `⇧` + `→`/`←` ۱۰ ثانیه جلو یا عقب · `⌘/Ctrl` + `↑`/`↓` بلندی صدا · `⌘/Ctrl` + `F` جستجو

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
