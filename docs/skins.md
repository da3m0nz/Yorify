# Yorify skins

A skin changes Yorify's colours and corner radius. It is one `.json` file in the
**skins** folder (Settings → Appearance → Open skins folder). After adding or
changing a file, press the reload button next to the skin list.

## Format

```json
{
  "name": "Skin name",
  "author": "Who made it",
  "light": { "--bg": "#f4f6ff", "--accent": "#3b4fd2" },
  "dark": { "--bg": "#0d1020", "--accent": "#6b7cff" }
}
```

- `light` is used in the light theme and `dark` in the dark theme. A skin with
  only one of them uses it for both.
- A skin only needs the values it changes; everything else stays as in Yorify.
- The file name (without `.json`) is the skin's id; `name` is shown in Settings.

## Values a skin can change

| Variable | What it is | Value |
|---|---|---|
| `--bg` | Window background | colour |
| `--bg-elev` | Raised surfaces (menus, dialogs) | colour |
| `--bg-hover` | Rows and buttons under the pointer | colour |
| `--bg-active` | Selected rows, chips, fields | colour |
| `--material` | Translucent sidebar and player bar | colour (with transparency) |
| `--material-solid` | The same where blur is unavailable | colour |
| `--border` | Hairlines | colour |
| `--text` | Main text | colour |
| `--text-2` | Secondary text | colour |
| `--text-3` | Captions | colour |
| `--accent` | Buttons, sliders, highlights | colour |
| `--accent-text` | Accent used for text | colour |
| `--on-accent` | Text on accent buttons | colour |
| `--danger` | Errors and delete actions | colour |
| `--scrim` | Dimming behind dialogs | colour |
| `--shadow` | Shadow of cards and dialogs | shadow, or `none` |
| `--radius-sm`, `--radius`, `--radius-lg` | Corner radius (small, normal, large) | 0 to 40 `px` |

Colours can be `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`,
`hsla()` or a colour name. Shadows look like `0 8px 24px rgba(0, 0, 0, 0.2)`
(several can be separated by commas).

## Rules

- Only the variables above are accepted, with plain values: a skin can't load
  images, fonts or anything from the internet, and can't change the layout.
  A file with anything else is listed under the skin picker with the reason,
  and isn't used.
- Keep text readable: aim for a contrast of at least 4.5:1 between `--text` and
  `--bg`, and between `--on-accent` and `--accent`.
- The interface fonts (Inter and Vazirmatn) stay the same.
