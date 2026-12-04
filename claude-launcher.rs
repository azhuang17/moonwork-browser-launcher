// Windows supervisor for a single bundled Chromium profile. IPC is limited to
// window management; the launcher has no access to documents or page content.
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

type Hwnd = isize;
#[link(name = "user32")]
extern "system" {
    fn EnumWindows(callback: extern "system" fn(Hwnd, isize) -> i32, data: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    fn GetClassNameW(hwnd: Hwnd, buffer: *mut u16, length: i32) -> i32;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn IsIconic(hwnd: Hwnd) -> i32;
    fn ShowWindowAsync(hwnd: Hwnd, command: i32) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn PostMessageW(hwnd: Hwnd, message: u32, wparam: usize, lparam: isize) -> i32;
}
struct Windows { pid: u32, handles: Vec<Hwnd> }
extern "system" fn collect(hwnd: Hwnd, data: isize) -> i32 {
    unsafe {
        let result = &mut *(data as *mut Windows);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == result.pid {
            let mut name = [0u16; 64];
            let n = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32);
            if String::from_utf16_lossy(&name[..n as usize]) == "Chrome_WidgetWin_1" {
                result.handles.push(hwnd);
            }
        }
    }
    1
}
fn windows(pid: u32) -> Vec<Hwnd> {
    let mut result = Windows { pid, handles: Vec::new() };
    unsafe { EnumWindows(collect, &mut result as *mut Windows as isize); }
    result.handles
}
fn run() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let profile = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
    fs::create_dir_all(&profile)?;
    let _guard = OpenOptions::new().create(true).write(true).share_mode(0)
        .open(profile.join("moonwork-window.lock"))?;
    let engine = env::current_exe()?.with_file_name("chrome-win").join("chrome.exe");
    let remaining: Vec<_> = args.collect();
    let headless = remaining.iter().any(|s| s == "--headless");
    let mut child = Command::new(engine)
        .arg(format!("--user-data-dir={}", profile.display()))
        .args(["--no-first-run", "--no-default-browser-check", "--disable-background-mode"])
        .args(remaining).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() { break; }
        }
    });
    let started = Instant::now();
    let mut ready = false;
    let mut parent_gone = None;
    loop {
        if child.try_wait()?.is_some() {
            return if ready { Ok(()) } else { Err(io::Error::other("Chromium exited during startup")) };
        }
        if !ready && (headless || windows(child.id()).iter().any(|&h| unsafe { IsWindowVisible(h) != 0 })) {
            ready = true;
            let _ = writeln!(io::stdout().lock(), "ready");
        }
        if !ready && started.elapsed() > Duration::from_secs(25) {
            child.kill()?;
            child.wait()?;
            return Err(io::Error::other("Chromium window startup timed out"));
        }
        let action = match rx.recv_timeout(Duration::from_millis(180)) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                let since = parent_gone.get_or_insert_with(Instant::now);
                if since.elapsed() > Duration::from_secs(15) { child.kill()?; child.wait()?; return Ok(()); }
                thread::sleep(Duration::from_millis(180));
                "close".into()
            }
        };
        match action.as_str() {
            "focus" => {
                if let Some(&h) = windows(child.id()).iter().find(|&&h| unsafe { IsWindowVisible(h) != 0 }) {
                    unsafe { if IsIconic(h) != 0 { ShowWindowAsync(h, 9); } SetForegroundWindow(h); }
                }
            }
            "close" => {
                for h in windows(child.id()) { unsafe { PostMessageW(h, 0x0010, 0, 0); } }
                if headless { child.kill()?; child.wait()?; return Ok(()); }
            }
            _ => {}
        }
    }
}
fn main() {
    if let Err(e) = run() { eprintln!("{e}"); std::process::exit(1); }
}
