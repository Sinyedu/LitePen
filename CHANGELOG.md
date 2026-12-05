# Changelog

All notable changes to Litepen are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- This changelog. The release workflow publishes each version's section as the release notes.

## [0.1.3] - 2026-12-05

### Added

- The executable now has the Litepen logo as its icon.
- The website shows the current version.

## [0.1.2] - 2026-12-05

### Added

- `-` and `+` (also `=`) change the stroke size, in addition to `[` and `]`.
- Website: the drawing demo works with touch and pen, its shortcuts apply only while it has focus, and tap targets are larger.

## [0.1.1] - 2026-12-05

### Fixed

- Snapshots no longer overwrite an existing file.
- Clicks on drawn pixels pass through in click-through mode.
- A taken `Ctrl+Alt+D` hotkey no longer aborts startup.
- The toolbar stays interactive, in its own window above the annotation window.

### Added

- Website: an interactive drawing demo, and privacy and terms pages.
- Release workflow: pushing a `v*` tag builds, tests and publishes `litepen.exe` with its SHA-256 checksum.

## [0.1.0] - 2026-12-05

First release.

### Added

- Pen and highlighter with a color picker and size slider.
- Line, arrow, rectangle, ellipse and polygon shapes.
- Stroke eraser, undo and clear.
- Snapshots of the screen with annotations, saved to `Pictures\Litepen`.
- Click-through mode, toggled with `Ctrl+Alt+D`.
- Dockable toolbar (top, left or right) and a system tray icon.

[Unreleased]: https://github.com/Sinyedu/LitePen/compare/v0.1.3...HEAD
[0.1.3]: https://github.com/Sinyedu/LitePen/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/Sinyedu/LitePen/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/Sinyedu/LitePen/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Sinyedu/LitePen/releases/tag/v0.1.0
