#define AppVersion "0.1.0"

[Setup]
AppId={{69C84367-27B2-4F80-8653-7CE293F6D219}
AppName=Rust Explorer
AppVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\Rust Explorer
DefaultGroupName=Rust Explorer
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
MinVersion=10.0.22000
OutputDir=..\dist
OutputBaseFilename=RustExplorer-Setup
UninstallDisplayIcon={app}\rust-explorer.exe
Compression=lzma2
SolidCompression=yes

[Files]
Source: "..\target\release\rust-explorer.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"
Source: "..\docs\compatibility.md"; DestDir: "{app}\docs"
Source: "..\AGENTS.md"; DestDir: "{app}"

[Icons]
Name: "{group}\Rust Explorer"; Filename: "{app}\rust-explorer.exe"
