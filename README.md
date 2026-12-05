<p align="center">
  <img src="assets/logo/Litepen.png" alt="Litepen" width="220">
</p>

<p align="center">
  <b>Draw on your screen, then get out of the way.</b><br>
  A tiny, free screen-annotation overlay for Windows.
</p>

<p align="center">
  <a href="https://github.com/Sinyedu/LitePen/releases/latest/download/litepen.exe"><b>Download for Windows</b></a>
  · <a href="https://github.com/Sinyedu/LitePen/releases/latest">Releases</a>
  · <a href="LICENSE">MIT</a>
</p>

## What is Litepen?

Press **Ctrl + Alt + D**, sketch over anything on your screen, press it again and carry on working.
Litepen is for the moments you need to point at something: a call, a tutorial, a code review, a lesson.

Existing tools for this tend to be heavy: installers, accounts, background services. Litepen does one
thing, instantly, and disappears when you are done. No account, no telemetry, no settings maze.

## Features

- **Pen and highlighter** with a color picker and size slider
- **Shapes**: line, arrow, rectangle, ellipse and polygon (adjustable sides)
- **Stroke eraser**, undo and clear
- **Snapshot** the screen with your annotations on it
- **Click-through mode**: drawings stay visible while you use the apps underneath
- **Dockable toolbar** (top, left or right) and a system tray icon

## Shortcuts

| Keys             | Action                                  |
| ---------------- | --------------------------------------- |
| `Ctrl` `Alt` `D` | Toggle drawing / click-through (global) |
| `P` `H` `E`      | Pen, highlighter, eraser                |
| `1`–`5`          | Preset colors                          |
| `-` `+`          | Smaller / larger stroke (or `[` `]`)    |
| `,` `.`          | Fewer / more polygon sides              |
| `S` `Z` `C`      | Snapshot, undo, clear                   |
| `Esc`            | Quit                                    |

## Performance

A single native Rust executable (about 1.7 MB) with no runtime, web view or background updater.
The overlay is drawn on the CPU and the event loop sleeps until there is input.

Measured on one Windows 11 machine with the release build:

|                   |                                                     |
| ----------------- | --------------------------------------------------- |
| Launch to overlay | ~70–150 ms                                          |
| Memory            | ~40 MB working set (~18 MB private)                 |
| Idle CPU          | effectively zero (redraws on input, not on a timer) |

## Install

Download `litepen.exe` from the [latest release](https://github.com/Sinyedu/LitePen/releases/latest) and run it.
It is portable: nothing is installed. The only files it writes are the snapshots you take, saved to `Pictures\Litepen`.
See the [privacy policy](https://litepen.vercel.app/privacy): Litepen collects no data.

### "Windows protected your PC"

Litepen is new and not yet code-signed, so SmartScreen may warn on first run. This is not a virus
detection; Windows does this for any unsigned program without download reputation. Click **More info**,
then **Run anyway**. Each release lists a SHA-256 checksum, and you can compare it with
`Get-FileHash litepen.exe` in PowerShell. Or build from source below.

## Build from source

Requires Rust (the repo pins the `x86_64-pc-windows-gnu` toolchain).

```sh
cargo build --release
# target/release/litepen.exe
```

The landing page lives in [`web/`](web) (Astro): `cd web && npm ci && npm run dev`. See the [contribution guide](docs/CONTRIBUTING.md) for full setup, and the [changelog](CHANGELOG.md) for what changed in each version.

## Contributing and community

Contributions are welcome. Read the [contribution guide](docs/CONTRIBUTING.md) for setup, testing, and pull requests.

- [Get help or report a bug](docs/SUPPORT.md)
- [Code of conduct](docs/CODE_OF_CONDUCT.md)
- [Report a security vulnerability](docs/SECURITY.md)

## License

[MIT](LICENSE) © 2026 Simon Nyblom
