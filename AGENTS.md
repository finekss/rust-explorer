# Rust Explorer development

## Goal

Build a native Rust file manager that follows Windows 11 Explorer behavior and appearance using public Windows interfaces. The separate desktop is opt-in. Do not claim full parity until it has been verified.

## Rules

- Use Win32, COM, and documented Shell APIs. Keep WebView, HTML, and CSS out of the application.
- Preserve user files and changes. Do not replace or restart the Windows shell.
- Release COM, GDI, and window resources. Respect thread ownership.
- Move slow I/O off the UI thread and cancel stale work.
- Follow system themes, high contrast, DPI, keyboard navigation, and accessibility requirements.
- Run `cargo fmt`, `cargo test`, and `cargo build --release` after changes.
- Keep this plan and the compatibility matrix current. Mark only verified work complete.
- Keep local binaries, Ghidra projects, build output, and personal paths out of version control.

## Implemented

- [x] Native window, tabs, history, breadcrumbs, and address editing
- [x] Background enumeration and cancellation
- [x] Shell namespace browsing and navigation tree
- [x] Icon, list, and details views with per-folder settings
- [x] Sorting, grouping, and icon sizes
- [x] Shell file operations, clipboard, and drag and drop
- [x] Thumbnails, preview and details panes, and extended context menu
- [x] Shell search with a filename fallback
- [x] Change notifications and fallback directory monitoring
- [x] Separate desktop with icon positions, grid alignment, and auto-arrange
- [x] System theme detection and fixed desktop scrolling behavior
- [x] Portable packaging and installer script

## Remaining

- [ ] Compare actual window and menu screenshots at multiple DPI settings
- [ ] Refine modern command and context menus
- [ ] Add folder templates, extended columns, and additional view types
- [ ] Test conflicts, undo, recovery, cloud providers, and network locations
- [ ] Verify desktop dragging and layout on multiple monitors
- [ ] Verify high contrast, screen readers, keyboard access, and live theme changes
- [ ] Add language selection and session restoration
- [ ] Verify installer and portability on another machine
