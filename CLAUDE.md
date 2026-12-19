# Yorify

A fast player for your own music library: albums, artists, search, playlists, synced lyrics, a 10-band equalizer, gapless playback and media keys, for Windows, macOS and Linux. The interface is in English only. Built with Tauri 2 (Rust) and Svelte 5 + TypeScript.

## This project
- Skills: `.claude/skills/ui-design` (required, for all interface work) and `.claude/skills/github-actions-templates` (CI), both from ckorhonen/claude-skills (MIT, licenses included).
- Run / build: `npm install`, then `npm run tauri dev`. Installers: `npm run tauri build`. The Tauri CLI is pinned to 2.12.6 in `package.json` because the NSIS template is based on its bundler (2.10.6); upgrade both together.
- Tests: `npm run check` (types), then `scripts/make-test-library.sh /tmp/yorify-lib` and `YORIFY_TEST_LIB=/tmp/yorify-lib cargo test --manifest-path src-tauri/Cargo.toml`. Scale benchmark: `src-tauri/tests/bench.rs` (see its header). Run by hand: `src-tauri/tests/engine.rs` (real sound output through a PulseAudio null sink, with `--release`; see its header) and `src-tauri/tests/online.rs` (live LRCLIB and iTunes).
- Code map: `src-tauri/src/` holds `scanner.rs` (library scan, albums, artwork), `db.rs` (SQLite + FTS5 search, the tree browser), `query.rs` (expression search: `genre is jazz and year > 1990`), `cue.rs` (CUE sheets: one file split into songs; paths of songs inside files), `container.rs` (songs inside ZIP archives and SACD images, an unpacked-file cache), `sacd.rs` (SACD ISO reader: TOC, text, DSD and DST frames), `decoder.rs` (symphonia, APE, WavPack, Opus, DSD and DoP; gapless; ranges for CUE songs), `ffmpeg.rs` (Musepack, TAK, TTA, WMA and more through an installed ffmpeg), `check.rs` (damaged files and DR meter), `waveform.rs` (seek bar waveform), `player.rs` (audio engine thread: crossfade, ReplayGain, resume, sleep timer, long-file bookmarks), `tempo.rs` (speed without pitch change), `stereo.rs` (balance, mono, crossfeed), `spectrum.rs` (Now Playing spectrum), `organize.rs` (rename files from tags), `convert.rs` (MP3, Opus, Ogg Vorbis, FLAC, WAV, external encoders, merge with CUE), `listening.rs` (listening stats), `skins.rs` (skin files, see `docs/skins.md`), `output.rs` (devices, WASAPI exclusive), `loudness.rs` (EBU R128), `eq.rs` (equalizer), `fx.rs` (effects, pitch, downmix, silence trim, output resampling), `rules.rs` (rule-based smart playlists), `chapters.rs` (chapters), `correction.rs` (headphone correction from AutoEQ, convolution with an impulse response), `cd.rs` (audio CDs: TOC, reading, MusicBrainz disc ID, AccurateRip, ripping), `acoustid.rs` (identify songs by sound), `backup.rs` (backup and restore), `profiles.rs` (separate libraries), `discord.rs` (Discord Rich Presence), `scheduler.rs` (scheduler and alarm clock), `lyrics.rs` (LRC and tag lyrics), `online.rs` (LRCLIB lyrics, iTunes artwork), `tags.rs` (tag editor, custom fields, ratings/play counts/ReplayGain written to files), `m3u.rs` (M3U, PLS, XSPF), `online.rs` also MusicBrainz tags, `lastfm.rs`, `watcher.rs` (folder watching), `updates.rs` (automatic updates: background download, install when Yorify quits), `startup.rs` (open at login, start in the tray), `popup.rs` (the song-change popup window: size, opacity, time, dragged position), `edge.rs` (the edge bar window: a handle at a screen edge that opens the player controls), `cli.rs` (command-line control: `--next`, `--volume 60`, paths; a second launch hands them to the running copy), `wake.rs` (waking the computer for scheduler alarms: Windows waitable timer, macOS `pmset`), `cast.rs` (Chromecast: discovery, a small media server, the Cast protocol; the player hands playback to it), `tray.rs` (tray, mini player, global shortcuts), `taskbar.rs` (Windows taskbar preview buttons), `media.rs` (media keys and Now Playing via souvlaki) and `commands.rs` (the API the interface calls). The interface is in `src/` (views, components, `lib/state.svelte.ts`; the player is `TopBar.svelte` at the top, or `PlayerBar.svelte`; `lib/nowplaying.svelte.ts` fetches the waveform and artwork colour for every player; the mini player is `views/MiniPlayer.svelte`; the song-change popup is `views/Popup.svelte`; the edge bar is `views/Edge.svelte`; folder mosaics and folder pictures are `components/FolderArt.svelte`; the ⌘K palette is `components/Palette.svelte`; share and recap cards are drawn in `lib/cards.ts`; generated covers come from `lib/gencover.ts`; the Play on picker is `components/CastButton.svelte`; folders shown as playlists are `views/FolderList.svelte`, listed from the `playlist_folders` app setting). Icons: Phosphor (`@phosphor-icons/core`, MIT) through `components/Icon.svelte`.
- README: English only, by the owner's decision (1.1.0); it has no Persian section, unlike the shared layout below. Release notes are English only too.
- Interface text: `src/lib/i18n.svelte.ts`, English only (Persian was removed in 1.1.0; don't add other languages back without asking). Use `<bdi>` around names mixed into a sentence, since song names can be in any script.
- Theme: two styles, Default and Glass, each light, dark or following the system, plus an optional accent from the artwork, in `src/lib/theme.svelte.ts`; Glass has see-through panels over the blurred artwork (`.app-backdrop` in `App.svelte`, `:root[data-glass]` in `src/app.css`); colours are CSS variables in `src/app.css` (`--art` is the playing album's colour). Interface font: Inter in `src/assets/fonts/` (SIL OFL).
- Installers:
  - Windows: Tauri's NSIS template in `src-tauri/windows/installer.nsi` (installMode `perMachine`: `C:\Program Files\YoRHa Software\Yorify`, asks for administrator rights), with each change from the upstream template marked `Yorify:`.
  - macOS: `scripts/macos-pkg.sh` (copied from the brand kit, keep it identical), installing to `/Applications/YoRHa Software/Yorify.app`.
  - Linux: `scripts/linux-deb.sh` (`.deb`, installing to `/opt/yorha-software/yorify`) and Tauri's AppImage.
  - Installer artwork: `src-tauri/windows/installer-*.bmp` and `src-tauri/macos/installer-background*.png`, generated by the brand kit (`yorify` in `APPS`).
- App icon: source `assets/icon.svg` (1024 px); export with `npx tauri icon assets/icon.png -o src-tauri/icons` after rendering it to PNG.
- CI: `.github/workflows/build.yml`. It runs the tests, builds every installer, installs and uninstalls it on clean machines, and runs `rtl.py --check` on the Markdown files.
- Release:
  1. Bump `version` in `package.json`, `package-lock.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and the `yorify` entry in `src-tauri/Cargo.lock`.
  2. Write the notes in a new file, `docs/releases/vX.Y.Z.md` (start with `## Yorify X.Y.Z`), then run `python3 scripts/rtl.py` on it.
  3. Merge, then publish from Actions → Build → Run workflow with **release** (and **publish**) ticked, or push a `vX.Y.Z` tag, which makes a draft. `scripts/release_notes.sh` puts the notes in the shared template; `.github/workflows/release-notes.yml` keeps published notes in step with their file.
- In-app updates: `tauri-plugin-updater` reads `latest.json` from the newest release; CI signs the update files (Windows installer, macOS app, AppImage, and the `.deb`, which `linux-deb.sh` marks as a deb build) with the `TAURI_SIGNING_PRIVATE_KEY` secret (public key in `tauri.conf.json`). Last.fm needs the `LASTFM_API_KEY` and `LASTFM_API_SECRET` secrets at build time, Discord the `DISCORD_CLIENT_ID` variable or secret, and AcoustID the `ACOUSTID_API_KEY` secret (or a key entered in Settings). Without these secrets the features are off but the build works.

## YoRHa Software rules (shared by every YoRHa Software project)

This project is made by **YoRHa Software** (designer and owner: Da3m0nZ, https://github.com/da3m0nz). All YoRHa Software projects must look, read and install the same way. The full brand guide and the artwork generator are in the `brand-kit/` folder of https://github.com/da3m0nz/da3m0nz. Follow these rules in every change.

### Brand
- Palette: paper `#F2F1EC` (background), paper-mid `#E8E5DC`, hairline `#D9D6CC`, ink `#1F1E1C` (text), ink-deep `#14140F` (dark background), mute `#6E6D66` (captions), gold `#E0A23B` (the one brand accent), blue `#3B4FD2` (AI, code, build), coral `#E2664C` (errors), moss `#4F8A5B` (success). Gold and coral are never text colours on paper: use gold-deep `#886000` or coral-deep `#B04028` for text.
- Brand artwork (banners, badges, social preview, installer images) uses **only Inter (English) and Vazirmatn (Persian)**, with text converted to outlines. Labels are Inter SemiBold in capitals with wide letter spacing (`DESKTOP  ·  FREE`).
- Never draw or edit brand artwork by hand: regenerate it with `brand-kit/make.py` and copy the output into `.github/brand/` (README artwork) and the installer art folder. Every image has a light and a dark version where GitHub can show either.
- The logo files are `.github/brand/logo-ink.svg` (light backgrounds) and `logo-paper.svg` (dark). Don't recolour, stretch or redraw them.
- The fonts inside the app itself (for example Doran) stay as they are; the owner holds the license for them.

### README layout
Keep this order and these blocks (they come from `brand-kit/readme_parts.py`, so other projects match):
1. Banner (`<picture>` with `banner-dark.svg` / `banner-light.svg`), the three badges, and the link row.
2. English: short intro and screenshot, **Download** (table: Platform | File | Installs to), **Installation notice**, **Features**, **Build from source**, **Builds and releases**, project-specific sections, **Contributors**, **License**.
3. `## فارسی` inside `<div dir="rtl">`: the same content in Persian (دریافت, نکتهٔ نصب, امکانات, …).
4. The footer with the YoRHa Software logo and "Designed by Da3m0nZ · Built with Claude · © YoRHa Software".

**Contributors** always lists Da3m0nZ (Design · Product) and Claude (Engineering). Don't remove the Installation notice: it tells people how to get past the Windows and macOS warnings.

### Installers and releases
- Every installer puts the app in a **YoRHa Software** folder:
  - Windows: `C:\Program Files\YoRHa Software\<App>`, for all users, Start menu folder **YoRHa Software** (all users). The installer asks for administrator rights (UAC) before it copies anything, and starts the app afterwards as the signed-in user, not as administrator.
  - macOS: `/Applications/YoRHa Software/<App>.app`, built as a `.pkg` with `macos-pkg.sh` (shared, keep it identical in every project).
  - Linux: `/opt/yorha-software/<app>`, with a link in `/usr/bin`.
- Installers are in **English**, short and plain: Welcome → Folder → Install → Finish. Publisher is always **YoRHa Software**. Use the installer artwork from the brand kit. Don't add extra pages, options or bundled software.
- Release file names don't change, because download links and in-app updates depend on them: `<App>-Windows-Setup.exe`, `<App>-macOS.pkg`, `<App>-Linux-amd64.deb`, `<App>-Linux-x86_64.AppImage`. Every release also has `SHA256SUMS.txt`.
- The apps are **not code-signed with paid certificates** (the project is free). macOS apps are signed ad hoc (free) so they run on Apple Silicon. Never add a step that needs a paid certificate, and keep the README's Installation notice in line with what the installers really do.
- If an app's install location ever changes, migrate existing installs (remove the old copy, keep settings, shortcuts and "open at login" working), as the current installers do for the old per-user installs. CI installs the previous release first and checks the move.
- Release notes: every version has its own file, `docs/releases/<tag>.md` (for example `docs/releases/v1.4.6.md`). Never reuse or overwrite another version's notes. The release workflow puts them inside the shared template (`.github/RELEASE_TEMPLATE.md`: download table and installation notice), and the **Release notes** workflow updates a published release whenever its file changes.
- Versions follow semantic versioning: `x.y.Z` fixes, `x.Y.0` features, `X.0.0` big changes.

### Design and skills
- Skills: use the skill collection at https://github.com/ckorhonen/claude-skills. **`ui-design` is required**: copy `skills/ui-design` into this project's `.claude/skills/ui-design` (with its MIT `LICENSE`) before building any interface, and follow it for every screen, component, animation and layout in the app. Add any other skill from the collection that the project needs the same way (`.claude/skills/<name>`, license included) and list them under "This project".
- Look and feel: follow the **Apple Human Interface Guidelines**. Aim for clarity, deference to content and depth, with native-feeling controls, an 8-point spacing grid, generous whitespace, rounded corners, translucent (blurred) materials, smooth motion that respects "reduce motion", full light and dark modes, and full accessibility (contrast, keyboard, screen readers).
- Use the YoRHa Software palette above. In new apps, the interface also uses only Inter (English) and Vazirmatn (Persian). Existing apps keep the fonts they ship with.
- App icon: make it in the same style as the YoRHa FM and RoozPod icons, a **macOS Big Sur–style app icon**:
  - a rounded square ("squircle", about 22% corner radius) inside the standard margin of the icon grid;
  - a soft diagonal gradient in one colour family, chosen so no other YoRHa Software app uses it (YoRHa FM is coral to orange, RoozPod is teal to navy, Yorify is lavender to deep violet);
  - one simple, bold symbol of what the app does, in white or a light tint, with gentle depth (a soft shadow, a little glass or inner light);
  - no words, and still readable at 16 px.
- Keep the icon's source as a 1024 px SVG in the repo and export every size the platforms need (`.ico`, `.icns`, PNGs, tray or menu bar icons). Add the icon to `brand-kit/icons/` and `APPS` in `brand-kit/make.py` so the banners and the profile card use it.

### Persian text on GitHub
- GitHub sets each paragraph's direction from its first letter, so a Persian line that starts with a Latin word, a number or Markdown markup shows left to right. Every Persian line in Markdown (README, release notes, any `.md`) starts with a RIGHT-TO-LEFT MARK (U+200F), after the Markdown markers (`## `, `- `, `> `, table cells). Persian sections also sit inside `<div dir="rtl">`.
- Don't type the mark by hand: run `rtl.py` (in `brand-kit/`, and copied into each project) on the files you changed. CI runs `rtl.py --check` and fails if a Persian line is missing it.

### Working on the code
- Every change goes through a pull request. Merge only when CI is green: CI builds every installer and installs and uninstalls it on clean machines.
- Write commit messages and code comments in plain English. The app's interface text is written in plain, short sentences in both English and Persian.
- License: **GNU GPL v3 or later**. Fonts, sounds and data that ship with the app keep their own licenses (see the README and their credit files). Don't add dependencies whose license isn't compatible with GPL v3.
- Community files (`.github/CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, issue forms, pull request and release templates) are shared by every project: change them in the brand kit and copy them to every project.
