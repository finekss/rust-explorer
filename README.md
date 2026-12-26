# Rust Explorer

A native Windows file manager built in Rust using Win32 controls and public Shell APIs. It runs alongside Windows Explorer. The optional desktop window does not replace the Windows shell or taskbar.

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
```

The release executable is `target/release/rust-explorer.exe`. Press Esc to close the separate desktop window. The extended tests use temporary files and Windows Search.

## Features

- Tabs, navigation history, breadcrumbs, folder tree, and search
- Native icon, list, and details views with sorting and grouping
- Shell namespace browsing, file operations, clipboard, and drag and drop
- Thumbnails, preview and details panes, and Shell context menus
- Separate desktop with movable icons, grid alignment, and saved positions
- System light and dark app themes, with high contrast colors when enabled

## Packaging

Run `powershell -File scripts/package.ps1` to create a portable ZIP in `dist`. Existing archives are preserved. For an installer, build the release and open `installer/RustExplorer.iss` in Inno Setup.

## Project status

The interface and behavior are still being compared with Windows 11 Explorer. Modern context menus, folder templates, complete accessibility, and multi-monitor desktop behavior remain incomplete. See the [compatibility matrix](docs/compatibility.md) and [development plan](AGENTS.md).

## References

- [Microsoft Windows Explorer development documentation](https://learn.microsoft.com/en-us/windows/win32/shell/developing-with-windows-explorer)
- [Win32 dark and light themes](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/apply-windows-themes)
- [Windows 11 Explorer overview and menu screenshots](https://www.windowscentral.com/whats-new-file-explorer-windows-11)
