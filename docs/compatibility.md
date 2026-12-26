# Windows 11 compatibility

Rust Explorer uses public Windows APIs and native controls. The following matrix describes current behavior and remaining verification. Full parity has not been established.

| Area | Implementation | Limitations |
|---|---|---|
| Window | Native tabs, integrated caption buttons, navigation, command buttons | Caption snapping and visual comparison across DPI settings remain unverified |
| Address | Breadcrumbs and editable paths | Segment menus and full history are incomplete |
| Navigation | Lazy Shell folder tree | Some system sections and tree updates are missing |
| Views | Icons, list, details, tiles, content, grouping | Tile and content layout and thumbnail behavior require interactive verification |
| Sorting | Name, modified date, type, size | Localized ordering can differ from Explorer |
| Folder settings | Saved view, size, grouping, sorting | Folder templates and extended columns are missing |
| Shell | Desktop, This PC, network, libraries, Recycle Bin | Cloud providers and devices need testing |
| Desktop | Opt-in desktop surface, grid, auto-arrange, saved positions | Multi-monitor behavior and shell-session integration need testing |
| Taskbar | Window buttons, switching, minimize, show desktop, clock, persistent pins | Notification area, jump lists, grouping, and system flyouts are missing |
| Launcher | Native searchable application list from the Shell Apps folder | Windows Start search, recommendations, and system integration are missing |
| Shell hosting | Explicit `--shell-host` mode, appbar positioning and work-area restoration | Does not configure Windows to launch it as the shell; deployment and recovery are unverified |
| Operations | IFileOperation and system dialogs | Conflict, undo, and recovery scenarios need testing |
| Clipboard | IDataObject | External providers need testing |
| Drag and drop | Native OLE interfaces | Interactive cross-application testing is pending |
| Context menus | Native themed popup windows, command menus, system IContextMenu fallback | Modern menu and extension coverage are partial |
| Preview | System preview handlers and thumbnails | Depends on installed handlers |
| Search | Shell search folder with filename fallback | Content search depends on Windows Search |
| Appearance | System app and taskbar themes, high contrast palette, DPI scaling, themed popup menus | Dark appearance was compared interactively; light, high contrast, accessibility and multiple DPI settings remain unverified |
| Language | English application labels | Shell-provided names follow Windows language settings |

## Verification

`cargo test -- --include-ignored` exercises model behavior, saved settings, native controls, Shell enumeration, search, notifications, and file operations using temporary files. Interactive visual and accessibility checks remain necessary.

## Public references

- [Windows Explorer development](https://learn.microsoft.com/en-us/windows/win32/shell/developing-with-windows-explorer)
- [Shell namespace](https://learn.microsoft.com/en-us/windows/win32/shell/namespace-intro)
- [File operations](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ifileoperation)
- [Win32 theme support](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/apply-windows-themes)
- [List-view styles](https://learn.microsoft.com/en-us/windows/win32/controls/list-view-window-styles)
- [Application desktop toolbars](https://learn.microsoft.com/en-us/windows/win32/shell/application-desktop-toolbars)
- [Windows Shell Launcher](https://learn.microsoft.com/en-us/windows/configuration/shell-launcher/)
- [Windows 11 menu screenshots](https://www.windowscentral.com/whats-new-file-explorer-windows-11)
- [View and Show menu examples](https://bvres.org/schoolhouse_files/General%20Tutorials/Using%20File%20Explorer%2011.pdf)
