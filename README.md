<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/brand/banner-dark.svg">
    <img src=".github/brand/banner-light.svg" alt="Yorify · A music player for your local library" width="100%">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/da3m0nz/Yorify/releases/latest"><img src=".github/brand/badge-download.svg" alt="Download the latest release" height="24"></a>
  <img src=".github/brand/badge-platforms.svg" alt="Platforms" height="24">
  <a href="https://github.com/da3m0nz"><img src=".github/brand/badge-yorha.svg" alt="Made by YoRHa Software" height="24"></a>
</p>

<p align="center">
  <a href="#screenshots"><b>Screenshots</b></a> &nbsp;·&nbsp;
  <a href="#download"><b>Download</b></a> &nbsp;·&nbsp;
  <a href="#features"><b>Features</b></a> &nbsp;·&nbsp;
  <a href="#build-from-source"><b>Build from source</b></a> &nbsp;·&nbsp;
  <a href="#contributors"><b>Contributors</b></a>
</p>

**Yorify** turns the music folders on your computer into a searchable library on Windows, macOS and Linux. Play an album gaplessly, follow synced lyrics or build a playlist from tags you already use.

## Screenshots

<p align="center"><img src="docs/screenshots/home.webp" alt="Yorify home with recently played and recently added albums" width="920"></p>

[Open the Songs view](docs/screenshots/songs.webp) to see filters, track details and the player. Both screenshots use the current interface with a sample library and simulated playback state.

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

- **Add a folder** on first launch. Albums and artists come from file tags, with artwork from embedded images or `cover.jpg`.
- **Find music** with `Ctrl+K` or `⌘K`. Try `genre is jazz and year > 1990` to narrow the results.
- **Listen** with ReplayGain, a 10- or 18-band equalizer and optional headphone correction. Put a matching `.lrc` file beside a song for timed lyrics.
- **Manage your files** with the tag editor, duplicate finder and format converter. Show a song in its folder, move songs to another folder (plays, ratings and playlists stay) or send them to the Recycle Bin, right from the song menu. Back up your ratings, favorites and playlists before moving computers.
- **Discover your own library** with song and artist radio, daily mixes, Autoplay and AutoMix, and bring your likes and history over from Spotify or Apple Music.
- **Add YoRHa FM** from Settings → Plugins: internet radio, live video, podcasts and focus sounds inside Yorify, without installing a second app. It shows in the sidebar and plays through Yorify's player bar and media keys.

<details>
<summary>Browsing, search and album artwork</summary>

- **Folder monitoring.** Yorify indexes your music folders and watches for new or changed files.
- **Albums done right.** Multi-disc albums in `CD1`/`Disc 2` folders are merged, compilations stay together, and artwork comes from a `cover`, `folder` or `front` picture in the folder (JPEG, PNG, WebP, GIF or BMP) or from the file, and changes as soon as you add or replace the picture.
- **Browse your way:** albums, artists, songs, genres, decades and your folders, a tree browser you arrange yourself (genre › artist › album, year › album, format, quality, rating…), plus smart playlists (most played this month, recently added, never played, forgotten favorites, hi-res, most played). Choose which columns the song list shows, and shuffle by song, by album or by folder. Folders show a 2×2 mosaic of their first albums, or their own `cover` picture. If you keep one folder per playlist, Folders → **Show in Playlists** (or the tick when you add a folder) lists those folders as playlists, on their own **Folders** tab in the sidebar.
- **Search like a pro.** Type words to search everything, or ask exact questions: `genre is jazz and year > 1990`, `rating >= 4 and not artist has live`, `added within 30`, `format is flac and bitdepth >= 24`.

</details>

<details>
<summary>Formats, playback, lyrics and audio processing</summary>

- **Full quality.** FLAC, ALAC, AAC/M4A, MP3, WAV, AIFF, OGG, Opus, WavPack, APE and DSD (DSF/DFF); with [ffmpeg](https://ffmpeg.org) installed, also Musepack, TAK, TTA, WMA, AC3, DTS, Matroska audio and Speex. Gapless playback, and the output follows each file's own sample rate (44.1, 48, 96, 192 kHz…) when your device supports it. Choose the output device (your DAC), and on Windows use exclusive mode for bit-perfect playback. DSD can go to your DAC unchanged as DoP.
- **CUE sheets.** A whole CD in one FLAC, APE or WavPack file with a `.cue` sheet, or with the sheet inside its tags, shows as separate songs, and still plays gapless.
- **ZIP archives, SACD images and HDCD.** Songs inside `.zip` files play without unpacking them yourself, and show up like any other album. SACD `.iso` images show as albums with their songs, titles and artists, and play in stereo (DSD, or DST through ffmpeg). Checking files finds HDCD CDs among your rips; with ffmpeg installed, they play decoded, with their full dynamic range.
- **Audio CDs.** Put in a CD to play it, named from MusicBrainz by its disc ID (or name it yourself), or rip it to tagged FLAC files. Rips use your drive's read offset and are checked song by song against AccurateRip.
- **Even loudness.** ReplayGain by song or by album (Automatic keeps an album's own dynamics), and Yorify can measure songs that don't have it (EBU R128). Optional crossfade, which never touches the gaps inside an album.
- **Playback your way.** Speed from 0.5× to 2× without changing the pitch, a sleep timer that fades out, "Stop after this song", and long files (audiobooks, podcasts, mixes) that continue where you left off. Balance, mono and headphone crossfeed; with all of them off, playback stays bit-perfect.
- **Synced lyrics.** From a `.lrc` file next to the song or from its tags, or found online on request (LRCLIB). The current line follows the music; click a line to jump there. Persian `.lrc` files in older encodings work too. Write or fix lyrics in Yorify and sync them by tapping along.
- **Equalizer.** Ten or eighteen bands with presets and a live response curve. It lowers the volume by your largest boost, so the sound never clips; when it's off or flat, playback is bit-perfect.
- **Headphone correction and convolution.** Pick your headphones from the more than 8,000 AutoEQ profiles to make them sound neutral, or open any EqualizerAPO `ParametricEQ.txt`. Play through an impulse response (a room correction, a speaker or a space) with a mix and a level.
- **Effects and sound options.** Reverb, echo, chorus, flanger, bass boost, enhancer, voice remover (karaoke) and pitch shift without a speed change. Put the effects in the order you like and save them as presets. Fades on pause and seek, a gap between songs, skipping silence, surround mixed to stereo, stereo spread over 5.1 or 7.1 speakers, a fixed output sample rate, and peak normalization.

</details>

<details>
<summary>Radio, mixes, discovery and leaving Spotify behind</summary>

- **Song analysis.** Yorify works out each song's tempo (BPM), key and energy in the background, on your computer.
- **Radio and Autoplay.** Start a radio from any song or artist: similar songs from your library, by genre, era, related artists, tempo, key and energy. When the queue ends, Autoplay keeps the music going with songs like the last ones.
- **Mixes on Home.** Six Daily Mixes from what you play, On Repeat, Time Capsule (what you loved years ago) and Forgotten Favorites, fresh every day. Play one or save it as a playlist.
- **AutoMix.** Songs blend on the beat, the way a DJ would: the next song comes in on a beat of the last one, past its silence.
- **Artist pages.** A photo and a short biography from Wikipedia, and the full discography from MusicBrainz, with the albums you don't have yet. New albums from the artists you play most show up on Home.
- **Bring your listening.** Import liked songs, your listening history and playlists from Spotify (its privacy download or Exportify) or Apple Music (Library.xml or the Play Activity file). Songs are matched to your library, and you see which ones are missing.
- **Your year in music.** Story pages with your minutes, top genres, artists and songs, and how you listened, with a playlist of your top 50 and a card to share.

</details>

<details>
<summary>Player controls, shortcuts and queue</summary>

- **A mini player you can live in.** Big artwork, every playback control, volume, synced lyrics and the queue in a small rounded window that stays on top if you like, shrinks to a single bar, and fades when you leave it alone. Yorify minimizes while it is open.
- **Now Playing, visualizer and tray.** A full-screen view with big artwork, lyrics and a live spectrum, a full-screen visualizer (bars, a ring around the artwork, the wave or a soft glow, in the artwork's colors, or technical meters: oscilloscope, spectrogram, peak and VU meters), controls in the menu bar or tray, previous, play and next buttons in the Windows taskbar preview, and, if you like, the song's waveform in the seek bar.
- **Your keys.** Change every shortcut, inside Yorify and system-wide (they work while Yorify is in the background).
- **Media keys.** Play, pause, next, previous and seeking from your keyboard, headphones, macOS Now Playing, the Windows media overlay and Linux (MPRIS).
- **Picks up where you left off.** The queue and position are restored when you open Yorify again.
- **Drag and drop.** Drop files or folders onto the window to play them, drag songs onto a playlist, and drag to reorder playlists and the queue. Select many songs with ⌘/Ctrl and ⇧.

</details>

<details>
<summary>Tagging, playlists, file management and conversion</summary>

- **Edit your music.** Change titles, artists, albums, genres, years, composer, BPM, key, comments, lyrics, any custom field and covers for one song or many; find tags online (MusicBrainz), identify a song by its sound (AcoustID), tag a whole album from its MusicBrainz release, and find album artwork (iTunes). Batch changes: find and replace, capitals, build a field from others, number tracks, remove a field. Fill tags from file names, and undo the last change. Put album artwork into many files at once, take it out, or save it as `cover.jpg`. Add chapters to long files.
- **Playlists your way.** Smart playlists you build from rules, tabs for the playlists you have open, grouping by album, bookmarks anywhere in a song, ratings from how often you listen, and M3U, PLS and XSPF import and export.
- **Keep it tidy.** Star ratings, filters and sorting by format, quality, bitrate, year and rating, duplicate songs, missing files, and renaming files into folders from their tags, with a preview first. Check every file for damage, see each song's and album's dynamic range (DR), and save ratings, play counts and ReplayGain into the files so other players see them too.
- **Convert for your phone.** MP3 (LAME: V0, 320 or 192 kbps), Opus, Ogg Vorbis, FLAC or WAV, or any command-line encoder you have, with tags and artwork. Normalize loudness on the way, merge songs into one file with a CUE sheet, or just copy songs to a folder or a device as they are. Your originals stay as they are.

</details>

<details>
<summary>Scheduling, statistics, backups and integrations</summary>

- **Scheduler and alarm clock.** Pause, quit, or put the computer to sleep or shut it down at a time, after a while, or when the music or a conversion ends; wake up to music that rises slowly, and Yorify can wake the computer from sleep for it (Windows and macOS).
- **Your listening.** Listening time, top songs, artists, albums and genres, by month, year or all time.
- **Back up and restore.** One file holds your ratings, favorites, play counts and history, playlists, bookmarks, chapters, lyrics and settings, and a restore finds your songs even after they moved. Back up every week by itself, if you like.
- **Profiles.** Separate libraries, each with its own folders, playlists, play counts and settings: one for audiobooks, or one per person.
- **Last.fm scrobbling, Discord** (show what's playing on your profile), and **automatic updates**: new versions download in the background and install when you quit Yorify (Settings → Updates).
- **A clean, modern look.** The player sits at the bottom, at the top with the song in a small display in the middle, or floating over the page. Two styles, Default and Glass (see-through panels over the blurred artwork of the song that is playing), each light or dark or following the system, and an accent color that can follow the artwork. Skins (see [docs/skins.md](docs/skins.md)), keyboard shortcuts and screen-reader labels.
- **Play on other devices.** Send the music to a Chromecast, a Google speaker or a TV with Chromecast built in from the **Play on** button; the queue, seeking and volume keep working from Yorify. On a Mac, AirPlay speakers work too: choose one in Sound settings and Yorify follows it.
- **Quick and friendly.** ⌘/Ctrl+K finds any song, album, artist, playlist or action. Scroll over the volume to change it, and over the progress bar to seek. A small popup shows the next song while you work in another app; drag it where you like and choose its size, opacity and how long it stays. The edge bar puts a small handle at the bottom or a side of the screen that opens the player controls. Yorify can open at login, quietly in the tray, greets you by name, and shows what's new after each update. Albums without artwork get a colorful cover of their own.
- **Share what you love.** Make an image card of a song, or of a few lyric lines you choose, and a recap card of your month or year, then save it or copy it. Listening stats show a 12-week activity grid and your listening streaks.
- **Safe with external drives.** If a music drive isn't connected, its albums stay in your library.

</details>

### Keyboard shortcuts

These are the defaults; change any of them in Settings → Keyboard shortcuts.

| Keys | Action |
|---|---|
| `Space` | Play or pause |
| `⌘/Ctrl` + `→` / `←` | Next or previous song |
| `⇧` + `→` / `←` | Seek 10 seconds |
| `⌘/Ctrl` + `↑` / `↓` | Volume |
| `⌘/Ctrl` + `F` | Search |
| `⌘/Ctrl` + `K` | Quick search and actions |

Global shortcuts (work while Yorify is in the background; turn them off in Settings):

| Keys | Action |
|---|---|
| `⌘⌥` / `Ctrl+Alt` + `P` | Play or pause |
| `⌘⌥` / `Ctrl+Alt` + `→` / `←` | Next or previous song |
| `⌘⌥` / `Ctrl+Alt` + `Y` | Show Yorify |
| `⌘⌥` / `Ctrl+Alt` + `M` | Mini player |

### Command line

Control Yorify from a terminal or a script. If Yorify is already open, the running copy does it.

| Command | Action |
|---|---|
| `yorify --play-pause` | Play or pause (also `--play`, `--pause`, `--stop`) |
| `yorify --next` / `--prev` | Next or previous song |
| `yorify --forward 30` / `--back 10` | Seek by seconds |
| `yorify --volume 60` | Set the volume (0–100) |
| `yorify --show` / `--mini` / `--quit` | Show Yorify, the mini player, or quit |
| `yorify song.flac folder/` | Play songs; folders are added to the library |

On Linux, `yorify` is on your path. On Windows, run the program in `C:\Program Files\YoRHa Software\Yorify`; on macOS, the one in `/Applications/YoRHa Software/Yorify.app/Contents/MacOS`.

## Build from source

Requirements: [Node.js 22+](https://nodejs.org), [Rust](https://rustup.rs) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS (on Linux also `libasound2-dev`).

```bash
npm ci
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

A few features need repository secrets (**Settings → Secrets and variables → Actions**). Without them, builds still work and those features are simply off:

| Secret | What it's for |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Signs in-app updates. Make a key pair with `npx tauri signer generate -w yorify.key`, put the public key in `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`, and keep the private key safe: if it's lost, installed copies can't update anymore. |
| `LASTFM_API_KEY`, `LASTFM_API_SECRET` | Last.fm scrobbling. Create an API account at [last.fm/api/account/create](https://www.last.fm/api/account/create). |
| `DISCORD_CLIENT_ID` (a secret or a variable) | Showing what's playing on Discord. Create an application named Yorify in the [Discord Developer Portal](https://discord.com/developers/applications), add an art asset named `yorify` (the app icon), and use its Application ID. |
| `ACOUSTID_API_KEY` | Identifying songs by sound. Register an application at [acoustid.org](https://acoustid.org/new-application). Without it, people can still enter their own key in Settings. |

The app checks `latest.json` in the newest release, which the release job makes from the signed update files (the Windows installer, the macOS app, the AppImage and the `.deb`).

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
| `src-tauri/src/correction.rs` | Headphone correction (parametric EQ, AutoEQ) and FFT convolution with impulse responses |
| `src-tauri/src/cd.rs` | Audio CDs: TOC and audio reading, MusicBrainz disc IDs, AccurateRip, ripping to FLAC |
| `src-tauri/src/acoustid.rs` | Chromaprint fingerprints (rusty-chromaprint) and AcoustID lookups |
| `src-tauri/src/backup.rs`, `profiles.rs`, `discord.rs` | Backup and restore, separate libraries, Discord Rich Presence |
| `src-tauri/src/lyrics.rs` | LRC and tag lyrics (UTF-8, UTF-16, Windows-1256) |
| `src-tauri/src/media.rs` | Media keys and Now Playing through souvlaki |
| `src-tauri/src/watcher.rs` | Watches the music folders and rescans on changes |
| `src-tauri/src/tags.rs` | Tag and cover editing (lofty) |
| `src-tauri/src/online.rs`, `lastfm.rs` | Online lyrics (LRCLIB), artwork (iTunes) and Last.fm scrobbling |
| `src-tauri/src/m3u.rs`, `tray.rs` | M3U import and export; tray menu, mini player and global shortcuts |
| `src-tauri/src/convert.rs` | Converting to MP3 (LAME), FLAC (flacenc) and WAV |
| `src-tauri/src/listening.rs`, `skins.rs` | Listening stats; reading and checking skins |
| `src/` | Svelte 5 interface: virtualised grids and lists |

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

The interface font [Inter](https://rsms.me/inter/) is included under the SIL Open Font License (`src/assets/fonts/OFL-Inter.txt`), and Persian and Arabic text uses [Vazirmatn](https://github.com/rastikerdar/vazirmatn), under the same license (`src/assets/fonts/OFL-Vazirmatn.txt`). The icons are [Phosphor Icons](https://phosphoricons.com), MIT License. Headphone profiles come from [AutoEQ](https://github.com/jaakkopasanen/AutoEq) (MIT License), downloaded when you search. Song identification uses [AcoustID](https://acoustid.org) and [rusty-chromaprint](https://github.com/darksv/rusty-chromaprint) (MIT License); disc names come from [MusicBrainz](https://musicbrainz.org) and rip checks from [AccurateRip](http://www.accuraterip.com).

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
