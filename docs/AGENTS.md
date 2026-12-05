# AGENTS.md

Guidance for AI coding agents working in this repository. Human contributors should read [CONTRIBUTING.md](CONTRIBUTING.md); this file follows it and adds what an agent needs.

## Project

Litepen is a small, native screen-annotation overlay for Windows, written in Rust. Ctrl+Alt+D toggles between drawing and click-through mode; the toolbar and tray icon stay available. It ships as one portable `litepen.exe`. The landing page in `web/` is an Astro site deployed to Vercel.

Product constraints, which every change must keep:

- Fast startup, low memory, and near-zero idle CPU. The event loop sleeps (`ControlFlow::Wait`) until there is input or a toast expires; never add a timer-driven redraw.
- No accounts or telemetry. No network access unless the user explicitly triggers it (such as clicking "Check for updates"); never at startup or in the background. Any request must be documented on the privacy page (`web/src/pages/privacy.astro`) and in the README: what is sent, to whom, and when.
- Files written: snapshots in the user's Pictures folder (`Litepen` subfolder), and, once #6 lands, one small settings file in `%APPDATA%\Litepen`. Nothing else; any new file or location requires updating the README and the privacy page.
- The website collects nothing either: no analytics, tracking scripts, cookies, or third-party embeds in `web/`.
- Dependencies are judged case by case: add a crate only when it clearly beats writing the code ourselves. Prefer `windows-sys` features over new crates for Win32 APIs. A pull request that adds a runtime dependency states the release `.exe` size before and after (currently about 1.8 MB).
- A simple interface: prefer one good default over a setting.
- English only, in the app and on the website. Keep UI strings inline; don't add a translation system until there is real demand.
- Releases are not code-signed, so SmartScreen warns on first run. The README explains this, and every release lists a SHA-256 checksum. Keep both until signing is added.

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

## Platforms

Litepen targets Windows 10 version 1809 and later, and Windows 11 (x64). APIs available since 1809, such as per-monitor DPI awareness v2, can be used without fallbacks; anything newer needs a runtime check and a fallback. macOS and Linux ports should stay possible, so keep platform-specific code at the edges:

- Win32 calls (`windows-sys`) belong in the platform modules: `layered.rs` (window presentation, click-through, work area) and `capture.rs` (screen capture, file locations). Add a new platform module for new OS integration, such as the clipboard or a single-instance lock, rather than spreading Win32 calls through other files.
- `shapes.rs`, `toolbar.rs`, `text.rs` and `logo.rs` stay platform-neutral: tiny-skia, fontdue and plain Rust only.
- In `main.rs`, keep `winit::platform::windows` and other OS-specific setup confined to window and tray creation.
- Don't build a cross-platform abstraction layer (traits, `cfg` trees for other OSes) before a port actually starts; just keep the boundary clean.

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
- Keep files under about 600 lines. `main.rs` and `toolbar.rs` are over it: the next change that touches one of them should also move a cohesive part into its own module (for example, keyboard mapping out of `main.rs`, or popups out of `toolbar.rs`), in a separate commit from the behavior change.
- Each module starts with a `//!` comment saying what it owns. Add `///` on items whose purpose or constraints aren't obvious from the name; documenting every public item is not required. Comments explain why, not what. Keep them current when behavior changes.
- Fallible functions return `Result<T, String>` with a short, user-readable message, which callers show in a toast or message box. Don't add error crates or error enums unless a caller has to react differently to specific failures.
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

The version lives only in `Cargo.toml`; the website reads it at build time. To release, bump the version (and `Cargo.lock`) and update `CHANGELOG.md` in a pull request (rename `[Unreleased]` to the new version and date, add a fresh empty `[Unreleased]` above it, add the version's comparison link and move the `[Unreleased]` link's base to the new tag; release notes come from that section, and the release fails without it), merge it, then push a tag `vX.Y.Z` on the merge commit. `release.yml` checks that the tag matches `Cargo.toml`, tests, builds, checksums, and publishes `litepen.exe`; the website's download link always serves the newest release. Agents may prepare the version-bump pull request; the maintainer merges it and pushes the tag. Never commit build output (`target/`, `web/dist/`, `web/node_modules/`).

## Pull requests

- Branch from `main`; `main` is protected and changes land through squash-merged pull requests with passing CI (the **Rust** and **Website** checks).
- One coherent change per pull request. Fill in `.github/PULL_REQUEST_TEMPLATE.md` and link the issue (`Closes #N`).
- Commit messages and pull request titles follow [Conventional Commits](https://www.conventionalcommits.org/): `type(scope): summary` in the imperative, lowercase after the colon. Types: `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `ci`, `build`, `chore`. Scopes are optional: `web` for the website, or a module name such as `capture`. Examples: `feat: copy snapshots to the clipboard`, `fix(web): read the version with a ?raw import`, `chore: release 0.1.4`. The pull request title becomes the squash commit on `main`, so it matters most.
- Don't include private screen content, credentials, or personal paths in screenshots, logs, or fixtures.

## What agents may do

Without asking:

- Create branches, commit, and push those branches.
- Open pull requests and issues, and comment on them.

Ask the maintainer first:

- Merging any pull request, including Dependabot's.
- Pushing tags or publishing releases.
- Closing or relabeling issues, or changing repository settings, rulesets, secrets, or workflow permissions.

Never:

- Push directly to `main`, force-push a shared branch, or rewrite published tags.
- Skip hooks or checks, or weaken CI (removing a check, allowing warnings) to make a change pass.
- Add network access, telemetry, or new files on disk without the documentation above.
- Stop or kill processes you didn't start; ask instead.
