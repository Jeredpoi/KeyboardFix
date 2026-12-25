//! Значок в трее и меню.

use super::{open_ui, wide, with};
use keyboardfix::ipc;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
const ID_ENABLED: usize = 100;
const ID_SETTINGS: usize = 101;
const ID_EXCLUDE: usize = 200;
const ID_TRAINER: usize = 202;
const ID_UPDATE: usize = 201;
const ID_EXIT: usize = 203;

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

pub fn add(hwnd: HWND) {
    unsafe {
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::Relaxed);
        Shell_NotifyIconW(NIM_ADD, &data(hwnd));
    }
}

pub fn remove(hwnd: HWND) {
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data(hwnd)) };
}

fn menu(hwnd: HWND) {
    let Some((enabled, exe, excluded)) = with(|a| {
        let exe = a.target_exe().to_string();
        let excluded = a.cfg.exclude.contains(&exe);
        (a.cfg.enabled, exe, excluded)
    }) else {
        return;
    };
    unsafe {
        let m = CreatePopupMenu();
        let item = |id, text: &str, on: bool| {
            AppendMenuW(m, MF_STRING | if on { MF_CHECKED } else { 0 }, id, wide(text).as_ptr());
        };
        let line = || AppendMenuW(m, MF_SEPARATOR, 0, null());
        item(ID_ENABLED, "Включено", enabled);
        if !exe.is_empty() {
            item(ID_EXCLUDE, &format!("Не исправлять в {}", exe.replace('&', "&&")), excluded);
        }
        line();
        item(ID_SETTINGS, "Настройки", false);
        item(ID_TRAINER, "Тренажёр печати", false);
        item(ID_UPDATE, "Проверить обновления", false);
        line();
        item(ID_EXIT, "Выход", false);

        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null()) as usize;
        PostMessageW(hwnd, WM_NULL, 0, 0); // иначе следующее меню может сразу закрыться
        DestroyMenu(m);
        command(hwnd, id, exe);
    }
}

pub fn toggle(hwnd: HWND, i: usize) {
    with(|a| {
        for (n, (_, f)) in a.cfg.flags().into_iter().enumerate() {
            if n == i {
                *f = !*f;
            }
        }
        a.save();
    });
    refresh(hwnd);
}

/// Перерисовывает значок после смены настроек.
pub fn refresh(hwnd: HWND) {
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
        ID_ENABLED => toggle(hwnd, 0),
        ID_SETTINGS => open_ui(ipc::PAGE_HOME),
        ID_TRAINER => open_ui(ipc::PAGE_TRAINER),
        ID_UPDATE => open_ui(ipc::PAGE_UPDATE),
        ID_EXIT => {
            unsafe { DestroyWindow(hwnd) };
        }
        _ => {}
    }
}

/// Обрабатывает сообщения значка. `true` - сообщение наше.
pub fn handle(hwnd: HWND, msg: u32, _wp: WPARAM, lp: LPARAM) -> bool {
    if msg == WM_TRAY {
        match lp as u32 {
            WM_LBUTTONUP => open_ui(ipc::PAGE_HOME),
            WM_RBUTTONUP => menu(hwnd),
            _ => {}
        }
        return true;
    }
    if msg != 0 && msg == TASKBAR_CREATED.load(Ordering::Relaxed) {
        add(hwnd);
        return true;
    }
    false
}
