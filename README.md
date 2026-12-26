# Rust Explorer

This project made for fun using AI. For coding, I used QWEN 3.8 27B. If somebody want to continue and finish this "explorer.exe" you can try. I'm checking all pull requests, so you can send me for the review. And for people who don't understand what is this. This is an alternative for the Windows explorer which use RUST as core language. Good luck. 

For now, this is just the foundation.

Under is text by AI.

## Requirements

Windows 11, a Windows Rust toolchain, and the MSVC build tools.

## Build and run

```powershell
cargo test
cargo test -- --include-ignored
cargo build --release
cargo run --release
cargo run --release -- "$env:PUBLIC\\Documents"
cargo run --release -- --desktop
cargo run --release -- --shell-host
```

The release executable is `target/release/rust-explorer.exe`. Press Esc to close the desktop or shell host. The extended tests use temporary files and Windows Search.

The shell host is experimental. When run in an existing Windows session it runs alongside the current shell and may create an additional taskbar. Windows provides [Shell Launcher](https://learn.microsoft.com/en-us/windows/configuration/shell-launcher/) for supported editions and deployments. This project does not configure it. Full replacement requires validation in a separate Windows session or virtual machine.

## Features

- Tabs, navigation history, breadcrumbs, folder tree, and search
- Native icon, list, details, tile, and content views with sorting and grouping
- Shell namespace browsing, file operations, clipboard, and drag and drop
- Thumbnails, preview and details panes, and Shell context menus
- Separate desktop with movable icons, grid alignment, and saved positions
- Shell host with a taskbar, window switching, show desktop, clock, and a searchable application launcher
- Pin and unpin applications from the Rust launcher and taskbar
- Tab session restoration, integrated window tabs, and themed popup menus with keyboard navigation
- System light and dark app themes, with high contrast colors when enabled

## Packaging

Run `powershell -File scripts/package.ps1` to create a portable ZIP in `dist`. Existing archives are preserved. For an installer, build the release and open `installer/RustExplorer.iss` in Inno Setup.

## Project status

The interface and behavior are still being compared with Windows 11 Explorer. Notification area integration, system flyouts, Windows Start search, modern context menus, folder templates, complete accessibility, and multi-monitor shell behavior remain incomplete. See the [compatibility matrix](docs/compatibility.md) and [development plan](AGENTS.md).

## References

- [Microsoft Windows Explorer development documentation](https://learn.microsoft.com/en-us/windows/win32/shell/developing-with-windows-explorer)
- [Win32 dark and light themes](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/apply-windows-themes)
- [Windows 11 Explorer overview and menu screenshots](https://www.windowscentral.com/whats-new-file-explorer-windows-11)
