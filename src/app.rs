//! The window, buttons and once-per-half-second timer.
use crate::audio;
use crate::schedule::*;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const STATUS: i32 = 100;
const ALARMS: i32 = 101;
const TEST: i32 = 102;
const STOP: i32 = 103;
const CHANGE_FILE: i32 = 104;
const UNMUTE: i32 = 105;
const SKIP: i32 = 106;
const BEFORE: i32 = 107;
const SAVE_BEFORE: i32 = 108;
const CLOSE_AT: i32 = 109;
const UNMUTE_AT: i32 = 110;
const SAVE_HOURS: i32 = 111;
const H_DATE: i32 = 112;
const H_TIME: i32 = 113;
const H_ADD: i32 = 114;
const H_LIST: i32 = 115;
const H_REMOVE: i32 = 116;
const AUTOSTART: i32 = 117;
const EXIT: i32 = 118;

const CLASS: PCWSTR = w!("LeeLeeAnnouncerWindow");
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: PCWSTR = w!("LeeLeeAnnouncer");

struct App {
    dir: PathBuf,
    cfg: Config,
    muted: BTreeSet<String>,
    skip: Option<Date>,
    released: Option<Date>,
    last: (Date, u32),
    note: String,
}

thread_local!(static APP: RefCell<Option<App>> = RefCell::new(None));

/// Runs `f` on the app state. Never show a dialog or send window messages that
/// re-enter this from inside `f`.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> R {
    APP.with(|a| f(a.borrow_mut().as_mut().expect("app not ready")))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// (date, seconds after midnight) from the PC clock.
unsafe fn now() -> (Date, u32) {
    let t = GetLocalTime();
    let date = Date { y: t.wYear as i32, m: t.wMonth as u32, d: t.wDay as u32 };
    (date, t.wHour as u32 * 3600 + t.wMinute as u32 * 60 + t.wSecond as u32)
}

impl App {
    fn full_path(&self, file: &str) -> PathBuf {
        let p = PathBuf::from(file);
        if p.is_absolute() { p } else { self.dir.join(file) }
    }

    unsafe fn log(&mut self, msg: &str) {
        let (d, s) = now();
        let line = format!("{} {:02}:{:02}:{:02}  {}\r\n", d.text(), s / 3600, s / 60 % 60, s % 60, msg);
        let path = self.dir.join("log.txt");
        if std::fs::metadata(&path).map_or(false, |m| m.len() > 500_000) {
            let _ = std::fs::remove_file(&path);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(line.as_bytes());
        }
    }

    unsafe fn save_config(&mut self) {
        if std::fs::write(self.dir.join("config.txt"), self.cfg.to_text()).is_err() {
            self.note = "Could not save settings. Move the folder to C:\\LeeLee.".into();
        }
    }

    fn save_state(&self) {
        let mut s = String::new();
        if let Some(d) = self.skip {
            s += &format!("skip={}\n", d.text());
        }
        if let Some(d) = self.released {
            s += &format!("released={}\n", d.text());
        }
        for id in &self.muted {
            s += &format!("muted={id}\n");
        }
        let _ = std::fs::write(self.dir.join("state.txt"), s);
    }

    fn load_state(&mut self) {
        let text = std::fs::read_to_string(self.dir.join("state.txt")).unwrap_or_default();
        for line in text.lines() {
            match line.split_once('=') {
                Some(("skip", v)) => self.skip = Date::parse(v),
                Some(("released", v)) => self.released = Date::parse(v),
                Some(("muted", v)) => {
                    self.muted.insert(v.to_string());
                }
                _ => {}
            }
        }
    }

    /// Mute others while a clip plays, and all night after closing.
    unsafe fn sync_mute(&mut self) {
        let (date, secs) = now();
        let night = self.cfg.closed_night(date, secs / 60);
        let closed = night.is_some() && night != self.released && night != self.skip;
        let want = closed || audio::is_playing();
        let before = self.muted.len();
        if audio::apply_mute(want, &mut self.muted) {
            self.save_state();
            let what = if self.muted.len() > before { "Muted other sound" } else { "Restored other sound" };
            self.log(what);
        }
    }

    unsafe fn play(&mut self, index: usize) {
        let Some(alarm) = self.cfg.alarms.get(index).cloned() else { return };
        let path = self.full_path(&alarm.file);
        // Mute first so the music does not overlap the first words.
        if path.is_file() {
            audio::apply_mute(true, &mut self.muted);
            self.save_state();
        }
        if path.is_file() && audio::play(&path.to_string_lossy()) {
            self.note.clear();
            self.log(&format!("Playing {}", alarm.file));
        } else {
            self.note = format!("Cannot play {}", alarm.file);
            self.log(&self.note.clone());
        }
        self.sync_mute();
    }

    unsafe fn tick(&mut self) {
        let (date, secs) = now();
        let (last_date, last_secs) = self.last;
        self.last = (date, secs);
        let since = if date == last_date && secs >= last_secs { last_secs } else { secs.saturating_sub(1) };
        if self.skip != Some(date) {
            if let Some(i) = self.cfg.due(date, since, secs) {
                self.play(i);
            }
        }
        self.sync_mute();
    }

    unsafe fn status(&self) -> String {
        let (date, secs) = now();
        let mut s = format!("Now {}  ({})    ", show_time(secs / 60), date.text());
        match self.cfg.closing(date) {
            None => s += "Store closed today.",
            Some(c) => {
                s += &format!("Closing today: {}", show_time(c));
                if self.skip == Some(date) {
                    s += "    Announcements SKIPPED today.";
                } else if let Some(t) = self
                    .cfg
                    .alarms
                    .iter()
                    .filter_map(|a| self.cfg.alarm_time(date, a))
                    .filter(|t| t * 60 > secs)
                    .min()
                {
                    s += &format!("    Next announcement: {}", show_time(t));
                }
            }
        }
        if !self.muted.is_empty() {
            s += "\nOther sound is MUTED by this program.";
        }
        if !self.note.is_empty() {
            s += &format!("\n{}", self.note);
        }
        s
    }
}

unsafe fn item(hwnd: HWND, id: i32) -> HWND {
    GetDlgItem(hwnd, id)
}

unsafe fn get_text(hwnd: HWND, id: i32) -> String {
    let mut buf = [0u16; 260];
    let n = GetWindowTextW(item(hwnd, id), &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe fn set_text(hwnd: HWND, id: i32, s: &str) {
    if get_text(hwnd, id) != s {
        let v = wide(s);
        let _ = SetWindowTextW(item(hwnd, id), PCWSTR(v.as_ptr()));
    }
}

unsafe fn send(hwnd: HWND, id: i32, msg: u32, wp: usize, lp: isize) -> isize {
    SendMessageW(item(hwnd, id), msg, WPARAM(wp), LPARAM(lp)).0
}

unsafe fn selected(hwnd: HWND, id: i32) -> Option<usize> {
    let i = send(hwnd, id, LB_GETCURSEL, 0, 0);
    if i < 0 { None } else { Some(i as usize) }
}

unsafe fn fill(hwnd: HWND, id: i32, rows: &[String]) {
    let keep = selected(hwnd, id);
    send(hwnd, id, LB_RESETCONTENT, 0, 0);
    for r in rows {
        let v = wide(r);
        send(hwnd, id, LB_ADDSTRING, 0, v.as_ptr() as isize);
    }
    if let Some(i) = keep.filter(|i| *i < rows.len()) {
        send(hwnd, id, LB_SETCURSEL, i, 0);
    }
}

unsafe fn refresh_lists(hwnd: HWND) {
    let (alarms, holidays) = with(|a| {
        let (date, _) = now();
        let alarms: Vec<String> = a
            .cfg
            .alarms
            .iter()
            .map(|al| {
                let time = a.cfg.alarm_time(date, al).map(show_time).unwrap_or_else(|| "--".into());
                let when = match al.before {
                    0 => "At closing".into(),
                    n if n > 0 => format!("{n} min before"),
                    n => format!("{} min after", -n),
                };
                let missing = if a.full_path(&al.file).is_file() { "" } else { "  (MISSING)" };
                format!("{time}\t{when}\t{}{missing}", al.file)
            })
            .collect();
        let holidays: Vec<String> = a
            .cfg
            .holidays
            .iter()
            .map(|h| {
                let t = h.close.map(|c| format!("closes {}", show_time(c)));
                format!("{}\t{}", h.date.text(), t.unwrap_or_else(|| "closed all day".into()))
            })
            .collect();
        (alarms, holidays)
    });
    fill(hwnd, ALARMS, &alarms);
    fill(hwnd, H_LIST, &holidays);
}

unsafe fn refresh_status(hwnd: HWND) {
    let (s, skipping) = with(|a| (a.status(), a.skip == Some(now().0)));
    set_text(hwnd, STATUS, &s);
    set_text(hwnd, SKIP, if skipping { "Undo skip today" } else { "Skip today" });
}

unsafe fn message(hwnd: HWND, text: &str) {
    let v = wide(text);
    MessageBoxW(hwnd, PCWSTR(v.as_ptr()), w!("Lee Lee Announcer"), MB_OK | MB_ICONINFORMATION);
}

unsafe fn autostart_enabled() -> bool {
    RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, RRF_RT_REG_SZ, None, None, None).is_ok()
}

unsafe fn set_autostart(on: bool) -> bool {
    let mut key = HKEY::default();
    if RegCreateKeyW(HKEY_CURRENT_USER, RUN_KEY, &mut key).is_err() {
        return false;
    }
    let ok = if on {
        let Ok(exe) = std::env::current_exe() else { return false };
        let value = wide(&format!("\"{}\" /min", exe.display()));
        let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2);
        RegSetValueExW(key, RUN_NAME, 0, REG_SZ, Some(bytes)).is_ok()
    } else {
        RegDeleteValueW(key, RUN_NAME).is_ok()
    };
    let _ = RegCloseKey(key);
    ok
}

unsafe fn choose_file(hwnd: HWND) -> Option<String> {
    let mut buf = [0u16; 520];
    let filter: Vec<u16> = "Audio (*.wav;*.mp3)\0*.wav;*.mp3\0\0".encode_utf16().collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if !GetOpenFileNameW(&mut ofn).as_bool() {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..n]))
}

unsafe fn command(hwnd: HWND, id: i32, code: u32) {
    let alarm = selected(hwnd, ALARMS);
    match id {
        ALARMS if code == LBN_SELCHANGE => {
            if let Some(i) = alarm {
                let b = with(|a| a.cfg.alarms[i].before);
                set_text(hwnd, BEFORE, &b.to_string());
            }
        }
        TEST | CHANGE_FILE | SAVE_BEFORE if alarm.is_none() => {
            message(hwnd, "First click an announcement in the list.")
        }
        TEST => with(|a| a.play(alarm.unwrap())),
        STOP => with(|a| {
            audio::stop();
            a.sync_mute();
        }),
        CHANGE_FILE => {
            // The dialog runs its own message loop, so do not hold the app state.
            if let Some(path) = choose_file(hwnd) {
                with(|a| {
                    let prefix = format!("{}\\", a.dir.display());
                    let short = path.strip_prefix(&prefix).unwrap_or(&path).to_string();
                    a.cfg.alarms[alarm.unwrap()].file = short;
                    a.save_config();
                });
                refresh_lists(hwnd);
            }
        }
        SAVE_BEFORE => match get_text(hwnd, BEFORE).trim().parse::<i32>() {
            Ok(n) if (-120..=240).contains(&n) => {
                with(|a| {
                    a.cfg.alarms[alarm.unwrap()].before = n;
                    a.cfg.sort_alarms();
                    a.save_config();
                });
                refresh_lists(hwnd);
            }
            _ => message(hwnd, "Type minutes before closing, from -120 to 240.\nUse a minus number for after closing."),
        },
        SAVE_HOURS => {
            let close = parse_time(&get_text(hwnd, CLOSE_AT));
            let unmute = parse_time(&get_text(hwnd, UNMUTE_AT));
            match (close, unmute) {
                (Some(c), Some(u)) if u < c => {
                    with(|a| {
                        a.cfg.close = c;
                        a.cfg.unmute = u;
                        a.save_config();
                    });
                    refresh_lists(hwnd);
                    message(hwnd, "Hours saved.");
                }
                _ => message(hwnd, "Type times like 9:00 PM and 8:30 AM."),
            }
        }
        H_ADD => {
            let date = Date::parse(&get_text(hwnd, H_DATE));
            let text = get_text(hwnd, H_TIME);
            let close = parse_time(&text);
            let closed = text.trim().eq_ignore_ascii_case("closed");
            match date {
                Some(date) if closed || close.map_or(false, |c| c > with(|a| a.cfg.unmute)) => {
                    with(|a| {
                        a.cfg.set_holiday(Holiday { date, close });
                        a.save_config();
                    });
                    refresh_lists(hwnd);
                }
                _ => message(hwnd, "Date: like 2026-12-31\nClosing time: like 7:00 PM, or the word closed"),
            }
        }
        H_REMOVE => {
            if let Some(i) = selected(hwnd, H_LIST) {
                with(|a| {
                    a.cfg.holidays.remove(i);
                    a.save_config();
                });
                refresh_lists(hwnd);
            }
        }
        UNMUTE => with(|a| {
            let (date, secs) = now();
            a.released = a.cfg.closed_night(date, secs / 60);
            audio::stop();
            a.save_state();
            a.sync_mute();
        }),
        SKIP => with(|a| {
            let today = now().0;
            a.skip = if a.skip == Some(today) { None } else { Some(today) };
            audio::stop();
            a.save_state();
            a.sync_mute();
        }),
        AUTOSTART => {
            let want = send(hwnd, AUTOSTART, BM_GETCHECK, 0, 0) == 1;
            if !set_autostart(want) {
                message(hwnd, "Windows would not change the startup setting.");
            }
        }
        EXIT => {
            let q = w!("Exit? No announcements will play until you start the program again.");
            if MessageBoxW(hwnd, q, w!("Lee Lee Announcer"), MB_YESNO | MB_ICONWARNING) == IDYES {
                let _ = DestroyWindow(hwnd);
                return;
            }
        }
        _ => return,
    }
    refresh_status(hwnd);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            let new_day = with(|a| {
                let old = a.last.0;
                a.tick();
                old != a.last.0
            });
            if new_day {
                refresh_lists(hwnd);
            }
            refresh_status(hwnd);
        }
        WM_COMMAND => command(hwnd, (wp.0 & 0xffff) as i32, (wp.0 >> 16) as u32 & 0xffff),
        // The X button only minimizes, so nobody stops the announcements by accident.
        WM_CLOSE => {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
        WM_DESTROY => {
            with(|a| {
                audio::stop();
                audio::apply_mute(false, &mut a.muted);
                a.save_state();
                a.log("Program closed");
            });
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

unsafe fn control(parent: HWND, class: PCWSTR, text: &str, style: u32, rect: (i32, i32, i32, i32), id: i32) {
    let v = wide(text);
    let ex = if class == w!("EDIT") || class == w!("LISTBOX") { WS_EX_CLIENTEDGE } else { WINDOW_EX_STYLE(0) };
    let child = CreateWindowExW(
        ex,
        class,
        PCWSTR(v.as_ptr()),
        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
        rect.0,
        rect.1,
        rect.2,
        rect.3,
        parent,
        HMENU(id as isize),
        None,
        None,
    );
    let font = GetStockObject(DEFAULT_GUI_FONT);
    SendMessageW(child, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
}

unsafe fn build(h: HWND) {
    let (label, button, edit) = (w!("STATIC"), w!("BUTTON"), w!("EDIT"));
    let tab = WS_TABSTOP.0;
    let list = tab | WS_VSCROLL.0 | (LBS_NOTIFY | LBS_USETABSTOPS | LBS_NOINTEGRALHEIGHT) as u32;
    let field = tab | ES_AUTOHSCROLL as u32;
    let group = BS_GROUPBOX as u32;

    control(h, label, "", 0, (12, 10, 600, 48), STATUS);
    control(h, label, "Time today", 0, (16, 62, 80, 16), 0);
    control(h, label, "When", 0, (96, 62, 100, 16), 0);
    control(h, label, "Audio file", 0, (200, 62, 200, 16), 0);
    control(h, w!("LISTBOX"), "", list, (12, 80, 600, 108), ALARMS);
    control(h, button, "Play / test", tab, (12, 196, 110, 28), TEST);
    control(h, button, "Stop sound", tab, (128, 196, 100, 28), STOP);
    control(h, button, "Change audio file...", tab, (234, 196, 134, 28), CHANGE_FILE);
    control(h, button, "Unmute music now", tab, (374, 196, 128, 28), UNMUTE);
    control(h, button, "Skip today", tab, (508, 196, 104, 28), SKIP);
    control(h, label, "Selected announcement: minutes before closing", 0, (12, 236, 270, 18), 0);
    control(h, edit, "", field, (286, 232, 60, 23), BEFORE);
    control(h, button, "Save", tab, (354, 230, 70, 27), SAVE_BEFORE);

    control(h, button, "Normal hours", group, (12, 266, 600, 58), 0);
    control(h, label, "Closing time", 0, (24, 293, 75, 18), 0);
    control(h, edit, "", field, (102, 290, 90, 23), CLOSE_AT);
    control(h, label, "Music back on at", 0, (214, 293, 95, 18), 0);
    control(h, edit, "", field, (314, 290, 90, 23), UNMUTE_AT);
    control(h, button, "Save hours", tab, (428, 288, 100, 27), SAVE_HOURS);

    control(h, button, "Holidays / special days", group, (12, 332, 600, 148), 0);
    control(h, label, "Date (YYYY-MM-DD)", 0, (24, 357, 110, 18), 0);
    control(h, edit, "", field, (140, 354, 90, 23), H_DATE);
    control(h, label, "Closing time (or \"closed\")", 0, (244, 357, 140, 18), 0);
    control(h, edit, "", field, (388, 354, 90, 23), H_TIME);
    control(h, button, "Add / update", tab, (494, 352, 104, 27), H_ADD);
    control(h, w!("LISTBOX"), "", list, (24, 386, 454, 84), H_LIST);
    control(h, button, "Remove", tab, (494, 386, 104, 27), H_REMOVE);

    let check = tab | BS_AUTOCHECKBOX as u32;
    control(h, button, "Start with Windows", check, (12, 492, 160, 22), AUTOSTART);
    control(h, button, "Exit program", tab, (508, 488, 104, 28), EXIT);

    let stops: [i32; 2] = [56, 124];
    send(h, ALARMS, LB_SETTABSTOPS, stops.len(), stops.as_ptr() as isize);
    let hstops: [i32; 1] = [70];
    send(h, H_LIST, LB_SETTABSTOPS, 1, hstops.as_ptr() as isize);

    let (close, unmute) = with(|a| (a.cfg.close, a.cfg.unmute));
    set_text(h, CLOSE_AT, &show_time(close));
    set_text(h, UNMUTE_AT, &show_time(unmute));
    set_text(h, H_DATE, &now().0.text());
    send(h, AUTOSTART, BM_SETCHECK, autostart_enabled() as usize, 0);
    refresh_lists(h);
    refresh_status(h);
}

pub unsafe fn run() {
    // Only one copy: a second start just shows the first window.
    let _mutex = CreateMutexW(None, true, w!("LeeLeeAnnouncerSingleInstance"));
    if GetLastError().is_err_and(|e| e.code() == ERROR_ALREADY_EXISTS.to_hresult()) {
        let other = FindWindowW(CLASS, None);
        ShowWindow(other, SW_RESTORE);
        SetForegroundWindow(other);
        return;
    }
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    // Keep the PC from going to sleep.
    SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);

    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let saved = std::fs::read_to_string(dir.join("config.txt"));
    let first_run = saved.is_err();
    let (date, secs) = now();
    let mut app = App {
        dir,
        cfg: saved.map(|t| Config::parse(&t)).unwrap_or_default(),
        muted: BTreeSet::new(),
        skip: None,
        released: None,
        last: (date, secs.saturating_sub(60)),
        note: String::new(),
    };
    app.load_state();
    if first_run {
        app.save_config();
        set_autostart(true);
    }
    app.log("Program started");
    APP.with(|a| *a.borrow_mut() = Some(app));

    let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    let class = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        hInstance: instance,
        lpszClassName: CLASS,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hIcon: LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
        hbrBackground: HBRUSH(16), // COLOR_BTNFACE + 1
        ..Default::default()
    };
    RegisterClassW(&class);
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let mut r = RECT { left: 0, top: 0, right: 624, bottom: 528 };
    let _ = AdjustWindowRect(&mut r, style, false);
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        CLASS,
        w!("Lee Lee International Supermarket - Closing Announcer"),
        style,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        r.right - r.left,
        r.bottom - r.top,
        None,
        None,
        instance,
        None,
    );
    build(hwnd);
    let minimized = std::env::args().any(|a| a == "/min");
    ShowWindow(hwnd, if minimized { SW_SHOWMINNOACTIVE } else { SW_SHOW });
    SetTimer(hwnd, 1, 500, None);

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        if !IsDialogMessageW(hwnd, &msg).as_bool() {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
