//! Значок в трее и меню.

use super::{wide, with};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
const ID_FLAG: usize = 100;
const ID_EXCLUDE: usize = 200;
const ID_AUTOSTART: usize = 201;
const ID_CONFIG: usize = 202;
const ID_EXIT: usize = 203;
const LABELS: [&str; 8] = [
    "Включено",
    "Исправлять раскладку",
    "Заглавные буквы",
    "Запятые",
    "Два пробела - точка или ?",
    "Точка или ? по Enter в мессенджерах",
    "Заглавная после клика мышью везде",
    "Двойной Shift - исправить последнее слово",
];
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// Проводник рассылает его после перезапуска - значок надо добавить заново.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

fn copy(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    for (d, c) in dst[..n].iter_mut().zip(s.encode_utf16()) {
        *d = c;
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let enabled = with(|a| a.cfg.enabled).unwrap_or(true);
    unsafe {
        let mut d: NOTIFYICONDATAW = zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = hwnd;
        d.uID = 1;
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.uCallbackMessage = WM_TRAY;
        // winresource кладёт иконку под номером 1; выключено - стандартный серый знак
        d.hIcon = if enabled { LoadIconW(GetModuleHandleW(null()), 1 as _) } else { null_mut() };
        if d.hIcon.is_null() {
            d.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        copy(&mut d.szTip, if enabled { "KeyboardFix" } else { "KeyboardFix - выключено" });
        d
    }
}

pub fn add(hwnd: HWND, hello: bool) {
    unsafe {
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::Relaxed);
        let mut d = data(hwnd);
        if hello {
            d.uFlags |= NIF_INFO;
            copy(&mut d.szInfoTitle, "KeyboardFix работает");
            copy(&mut d.szInfo, "Просто печатайте. Pause отменяет исправление, настройки - в этом значке.");
        }
        Shell_NotifyIconW(NIM_ADD, &d);
    }
}

pub fn remove(hwnd: HWND) {
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data(hwnd)) };
}

fn autostart() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide("KeyboardFix").as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        ) == 0
    }
}

fn set_autostart(on: bool) {
    let (key, name) = (wide(RUN_KEY), wide("KeyboardFix"));
    unsafe {
        if !on {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
        } else if let Ok(exe) = std::env::current_exe() {
            let value = wide(&format!("\"{}\"", exe.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            );
        }
    }
}

fn menu(hwnd: HWND) {
    let Some((flags, exe, excluded)) = with(|a| {
        let exe = a.target_exe().to_string();
        let excluded = a.cfg.exclude.contains(&exe);
        (a.cfg.flags().map(|(_, f)| *f), exe, excluded)
    }) else {
        return;
    };
    unsafe {
        let m = CreatePopupMenu();
        let item = |id, text: &str, on: bool| {
            AppendMenuW(m, MF_STRING | if on { MF_CHECKED } else { 0 }, id, wide(text).as_ptr());
        };
        let line = || AppendMenuW(m, MF_SEPARATOR, 0, null());
        for (i, label) in LABELS.iter().enumerate() {
            item(ID_FLAG + i, label, flags[i]);
            if i == 0 {
                line();
            }
        }
        line();
        if !exe.is_empty() {
            item(ID_EXCLUDE, &format!("Не вмешиваться в {}", exe.replace('&', "&&")), excluded);
        }
        item(ID_AUTOSTART, "Запускать вместе с Windows", autostart());
        item(ID_CONFIG, "Открыть файл настроек", false);
        line();
        item(ID_EXIT, "Выход", false);

        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null()) as usize;
        DestroyMenu(m);
        command(hwnd, id, exe);
    }
}

fn toggle(hwnd: HWND, i: usize) {
    with(|a| {
        for (n, (_, f)) in a.cfg.flags().into_iter().enumerate() {
            if n == i {
                *f = !*f;
            }
        }
        a.save();
    });
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data(hwnd)) };
}

fn command(hwnd: HWND, id: usize, exe: String) {
    match id {
        ID_EXCLUDE => {
            with(|a| {
                match a.cfg.exclude.iter().position(|x| *x == exe) {
                    Some(i) => drop(a.cfg.exclude.remove(i)),
                    None => a.cfg.exclude.push(exe),
                }
                a.save();
            });
        }
        ID_AUTOSTART => set_autostart(!autostart()),
        ID_CONFIG => {
            if let Some(path) = with(|a| wide(&a.config_path().display().to_string())) {
                unsafe {
                    ShellExecuteW(
                        null_mut(),
                        null(),
                        wide("notepad.exe").as_ptr(),
                        wide(&format!("\"{}\"", String::from_utf16_lossy(&path[..path.len() - 1]))).as_ptr(),
                        null(),
                        SW_SHOWNORMAL,
                    )
                };
            }
        }
        ID_EXIT => {
            unsafe { DestroyWindow(hwnd) };
        }
        _ if (ID_FLAG..ID_FLAG + LABELS.len()).contains(&id) => toggle(hwnd, id - ID_FLAG),
        _ => {}
    }
}

/// Обрабатывает сообщения значка. `true` - сообщение наше.
pub fn handle(hwnd: HWND, msg: u32, _wp: WPARAM, lp: LPARAM) -> bool {
    if msg == WM_TRAY {
        match lp as u32 {
            WM_LBUTTONUP => toggle(hwnd, 0),
            WM_RBUTTONUP => menu(hwnd),
            _ => {}
        }
        return true;
    }
    if msg != 0 && msg == TASKBAR_CREATED.load(Ordering::Relaxed) {
        add(hwnd, false);
        return true;
    }
    false
}
