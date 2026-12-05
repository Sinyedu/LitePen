# Contributing to Litepen

Bug reports, documentation fixes, accessibility improvements, and focused code changes are welcome.

Litepen is a small, native Windows screen annotation tool. Keep changes consistent with its goals: fast startup, low idle CPU and memory use, a simple interface, and no accounts or telemetry. Discuss large features or new dependencies in an issue before investing substantial work.

## Before you start

- Read the [code of conduct](CODE_OF_CONDUCT.md).
- Search [existing issues](https://github.com/Sinyedu/LitePen/issues) and pull requests for related work.
- Use the bug report or feature request template when opening an issue.
- Report vulnerabilities through the [security policy](SECURITY.md), rather than a public issue.

## Development setup

The desktop application currently targets Windows. Install [Rust through rustup](https://rustup.rs/). The repository's rust-toolchain.toml selects stable Rust with the x86_64-pc-windows-gnu host toolchain. A working GNU linker for that toolchain is also required; follow rustup's setup instructions if a linker is missing.

From the repository root:

```powershell
cargo build
cargo run
```

Close any running Litepen instance first: another instance, or another application using Ctrl+Alt+D, can prevent hotkey registration. The overlay captures mouse input in drawing mode; Ctrl+Alt+D toggles that mode and Esc quits.

To build the distributable executable:

```powershell
cargo build --release
# target/release/litepen.exe
```

The logo in assets/logo/Litepen.png is optional at build time. Builds without it use a fallback icon. When it is present, build.rs also embeds it as the .exe icon, which needs `windres` from MinGW-w64 binutils on your PATH (MSYS2: `pacman -S mingw-w64-ucrt-x86_64-binutils`), or its path in the WINDRES environment variable. Debug builds without windres only warn; release builds fail.

## Where code lives

| Path | Responsibility |
| --- | --- |
| src/main.rs | Application state, input, window lifecycle, tray, and hotkey |
| src/logo.rs | The logo emblem used for the tray, window, and .exe icons |
| build.rs | Embeds the logo, including the .exe icon resource |
| src/layered.rs | Windows layered window rendering and GDI resources |
| src/capture.rs | Screen capture and snapshot saving |
| src/shapes.rs | Stroke geometry, drawing, and eraser hit testing |
| src/toolbar.rs | Toolbar layout, controls, popups, and tooltips |
| src/text.rs | Font loading and text rendering |
| web/ | Astro landing page |

## Checks and testing

Run the checks relevant to your change:

```powershell
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

CI runs the same checks, plus the website build, on every pull request and push to main. Clippy warnings fail the build.

The capture test requires an interactive Windows desktop. If you are working in a headless session, run the remaining tests with:

```powershell
cargo test -- --skip capture::tests::captures_requested_size
```

State that the capture test was skipped in your pull request. Changes to capture still need verification on an interactive desktop. Avoid unrelated cleanup and identify any checks you could not complete.

For changes to input, rendering, or Windows integration, manually check the affected behavior. Useful checks include drawing and erasing, undo and clear, toolbar docks and popups, Ctrl+Alt+D and tray actions, clicks on empty and annotated areas in click-through mode, and snapshots. Open saved PNGs to check their content. Mention your Windows version, display scaling, and monitor setup when relevant.

For performance changes, compare release builds under the same conditions. Include measurements and the method used; preserve the event loop's ability to sleep when idle.

### Website changes

Install a Node.js version supported by the locked Astro version and use npm:

```powershell
cd web
npm ci
npm run dev
# Before submitting:
npm run build
```

Check affected pages at narrow and wide viewport sizes, including keyboard navigation for interactive elements. Commit source changes, not generated build output or node_modules.

## Submitting a pull request

1. Fork the repository and create a branch for one coherent change.
2. Implement the change in the module that owns the behavior, and add or update tests where they provide useful regression coverage.
3. Keep unsafe Windows API calls documented, validate their results, and release owned handles on all paths.
4. Update user documentation when behavior or shortcuts change.
5. Open a pull request explaining the problem, result, and how you verified it. Title it in [Conventional Commits](https://www.conventionalcommits.org/) style, such as `fix: keep shortcuts working on AZERTY layouts`, since the title becomes the commit on main. Link related issues and include screenshots for visible changes when useful.

Do not include private screen content, credentials, or personal paths in screenshots and logs. By submitting a contribution, you agree to license it under the project's [MIT license](../LICENSE).
