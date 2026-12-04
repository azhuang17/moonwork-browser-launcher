# Building the MoonWork browser launcher

This Windows-only Rust process supervises one browser profile. MoonWork uses it for its native browser window. The desktop client and browser engine are supplied separately.

## Build

On Windows x64 with Rust and MSVC build tools installed, run from the repository root:

```powershell
rustc --edition=2021 -C opt-level=2 --crate-name launcher claude-launcher.rs -o claude-launcher.exe
```

Place the browser distribution under `chrome-win/` next to the launcher. The executable is `chrome-win/chrome.exe`. Obtain the browser from its publisher. The first launcher argument is a dedicated profile directory. All subsequent arguments are passed to the browser. Only accept arguments from a trusted caller.

## Window lifecycle

The launcher exclusively locks its profile directory and writes `ready` to stdout when the browser window is visible. Its caller may send `focus` or `close` as individual lines on stdin. On disconnection the launcher asks the browser to close. Browser login data stays in the browser profile.

## Code signing policy

Local builds produce unsigned executables. The project has not been approved for a public signing service.
