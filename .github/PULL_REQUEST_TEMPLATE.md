## What changes?

Describe the problem and the resulting behavior.

Closes #

## Type of change

- [ ] Bug fix
- [ ] New feature or behavior change
- [ ] Performance
- [ ] Documentation
- [ ] Website
- [ ] Build, CI or dependencies

## Verification

CI runs formatting, Clippy (warnings are errors), the tests and the website build. List any other checks you ran and their results: manual testing, with your Windows version, display scaling and monitor setup for desktop changes, or browsers and viewport sizes for website changes. Explain skipped checks, such as the capture test, which needs an interactive desktop.

For performance claims, include before/after release measurements and how you measured them. Add screenshots or a short recording for visible changes, with private information removed.

## Checklist

- [ ] The change is focused and follows [CONTRIBUTING.md](https://github.com/Sinyedu/LitePen/blob/HEAD/docs/CONTRIBUTING.md).
- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass locally, or I explained why not.
- [ ] I added or updated regression tests where appropriate.
- [ ] I updated the README, the website and the shortcut docs for user-visible changes, if applicable.
- [ ] I reviewed added dependencies and Windows resource handling, if applicable.
