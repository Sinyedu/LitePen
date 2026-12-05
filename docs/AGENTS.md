# AGENTS.md

Guidance for AI coding agents working in this repository. Human contributors should read [CONTRIBUTING.md](CONTRIBUTING.md); this file follows it and adds what an agent needs.

## Project

Litepen is a small, native screen-annotation overlay for Windows, written in Rust. Ctrl+Alt+D toggles between drawing and click-through mode; the toolbar and tray icon stay available. It ships as one portable `litepen.exe`. The landing page in `web/` is an Astro site deployed to Vercel.

Product constraints, which every change must keep:

- Fast startup, low memory, and near-zero idle CPU. The event loop sleeps (`ControlFlow::Wait`) until there is input or a toast expires; never add a timer-driven redraw.
- No accounts, network access, or telemetry. The only files written are snapshots in `Pictures\Litepen`. Changing that requires updating the README and the privacy page (`web/src/pages/privacy.astro`).
- Few, small dependencies. Discuss a new crate in an issue first and justify its size.
- A simple interface: prefer one good default over a setting.

## Layout

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | `App` state, input handling, window lifecycle, tray, global hotkey |
| `src/layered.rs` | Per-pixel-alpha layered windows (`UpdateLayeredWindow`), click-through, GDI resources |
| `src/capture.rs` | Screen capture and snapshot saving |
| `src/shapes.rs` | Stroke geometry, drawing, eraser hit testing |
| `src/toolbar.rs` | Toolbar layout per dock, hit testing, icons, popups, tooltips, HSV color math |
| `src/text.rs` | Font loading and text rendering (fontdue) |
| `src/logo.rs` | Crops the logo to its emblem; shared by the app and `build.rs` |
| `build.rs` | When `assets/logo/Litepen.png` exists: sets `cfg(has_logo)` and embeds the .exe icon (writes a `.res`, converts it with `windres`; release builds fail without it) |
| `web/` | Astro landing, privacy, and terms pages |
| `.github/workflows/` | `ci.yml` (checks on PRs and main), `release.yml` (tag `v*` publishes a release) |

Two windows exist: the annotation window, and an owned toolbar window above it. Both render on the CPU with tiny-skia into a layered window. Fully transparent pixels pass mouse input through; while drawing, the annotation window is filled with a 1/255 alpha "input catcher" so it receives clicks.

## Commands

The toolchain is `stable-x86_64-pc-windows-gnu`, pinned by `rust-toolchain.toml`.

```powershell
cargo build
cargo run                       # close any running Litepen first (hotkey conflict)
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test -- --skip capture::tests::captures_requested_size   # headless sessions
cargo build --release           # target/release/litepen.exe

cd web; npm ci; npm run build   # website
```

`capture::tests::captures_requested_size` needs an interactive desktop. Agents usually run headless, so skip it and say so. CI runs fmt, Clippy with warnings as errors, the tests, and the website build. All must pass.

## Code standards

- Format with rustfmt (default settings) and keep Clippy clean. Use Rust 2024 idioms, such as let-chains (`if let … && …`) instead of nested `if`.
- Put behavior in the module that owns it (see Layout). Keep `main.rs` as the coordinator; don't add drawing or geometry there.
- Each module starts with a `//!` comment saying what it owns. Comments explain why, not what. Keep them current when behavior changes.
- `unsafe` blocks get a `// SAFETY:` comment. Check every Win32 return value and release owned handles (DCs, bitmaps, GDI objects) on every path, including errors and `Drop`.
- Startup and other user-facing failures should show a toast or message, not panic: release builds use `panic = "abort"` and have no console.
- Keep rendering allocation-light, and request a redraw only when state visibly changes.
- Name constants instead of using magic numbers. Use `const` for fixed values, not configuration.
- Use American spelling in code, docs, and UI text (color, license).

## Tests

- Add a regression test for each bug fix and for new logic, next to the code in a `#[cfg(test)] mod tests`.
- Tests must run without a desktop or window, except tests explicitly marked as needing one (and skipped in CI). Test pure functions and `App` methods directly.
- Input, rendering, or Windows integration changes also need a manual check: draw and erase, undo and clear, toolbar docks and popups, Ctrl+Alt+D and the tray, click-through on empty and annotated areas, and snapshots (open the PNG).

## User-visible changes

When behavior or shortcuts change, update all of these together:

- `README.md` (features and shortcuts table)
- the `//!` key list at the top of `src/main.rs`
- tooltips in `src/toolbar.rs` (`tooltip_text`)
- `web/src/pages/index.astro` (shortcuts and FAQ)

## Releases

The version lives only in `Cargo.toml`; the website reads it at build time. To release, bump the version in a pull request, merge it, then push a tag `vX.Y.Z` that matches. `release.yml` tests, builds, checksums, and publishes `litepen.exe`. Never commit build output (`target/`, `web/dist/`, `web/node_modules/`).

## Pull requests

- Branch from `main`; `main` is protected and changes land through pull requests with passing CI.
- One coherent change per pull request. Fill in `.github/PULL_REQUEST_TEMPLATE.md` and link the issue (`Closes #N`).
- Don't include private screen content, credentials, or personal paths in screenshots, logs, or fixtures.
