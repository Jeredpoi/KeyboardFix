//! Окно программы: отдельный процесс, запускается фоновой частью с `--ui`.
//! Здесь само окно и сообщения; содержимое - в app.rs и pages.

mod app;
mod draw;
mod pages;
mod theme;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{EM_SETLIMITTEXT, EM_SETSEL, MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

use app::{Action, App, CAPTION, EditSpot, Effect, FIELDS, Field, PAGES, Page};
use keyboardfix::ipc;

/// Рабочий поток -> окно: есть новости об обновлении.
pub const WM_NEWS: u32 = WM_APP + 1;
const TIMER_ANIM: usize = 1;
const TIMER_STATS: usize = 2;
const SIZE: (f32, f32) = (1080.0, 668.0);
const MIN_SIZE: (f32, f32) = (980.0, 520.0);
/// Ширина края, за который тянут размер.
const EDGE: i32 = 6;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static EDITS: Cell<[HWND; 3]> = const { Cell::new([HWND(std::ptr::null_mut()); 3]) };
    static EDIT_PROC: Cell<WNDPROC> = const { Cell::new(None) };
    /// То, что сейчас показано в полях; отдельно от App: нужно и тогда, когда он занят.
    static SPOTS: Cell<[Option<EditSpot>; 3]> = const { Cell::new([None; 3]) };
    static LAST_FOCUS: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

/// Доступ к состоянию. None - оно уже занято кадром выше по стеку.
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Меняет состояние, перерисовывает окно и выполняет отложенные действия.
fn update(hwnd: HWND, f: impl FnOnce(&mut App)) {
    with(f);
    redraw(hwnd);
    while let Some(fx) = with(|a| std::mem::take(&mut a.fx)).filter(|fx| !fx.is_empty()) {
        for e in fx {
            perform(hwnd, e);
        }
    }
}

fn redraw(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn edit(field: Field) -> HWND {
    EDITS.get()[field as usize]
}

fn edit_text(field: Field) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(edit(field), &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn perform(hwnd: HWND, effect: Effect) {
    unsafe {
        match effect {
            Effect::Focus(field) => {
                let target = field.map_or(hwnd, edit);
                if GetFocus() != target {
                    let _ = SetFocus(Some(target));
                }
            }
            Effect::Add(field) => {
                let text = edit_text(field);
                if with(|a| a.add_program(field, &text)) == Some(true) {
                    let _ = SetWindowTextW(edit(field), w!(""));
                }
                redraw(hwnd);
            }
            Effect::Raw(on) => {
                let name = HSTRING::from(ipc::RAW_PROP);
                if on {
                    let _ = SetPropW(hwnd, &name, Some(HANDLE(1 as _)));
                    SetTimer(Some(hwnd), TIMER_STATS, 1000, None);
                } else {
                    let _ = RemovePropW(hwnd, &name);
                    let _ = KillTimer(Some(hwnd), TIMER_STATS);
                }
            }
            Effect::Web => {
                ShellExecuteW(None, w!("open"), &HSTRING::from(keyboardfix::update::PAGE), None, None, SW_SHOWNORMAL);
            }
            Effect::Reload => post_core(ipc::WM_RELOAD),
            Effect::Learned => post_core(ipc::WM_LEARNED),
            Effect::Restart => {
                post_core(ipc::WM_QUIT_CORE);
                let path = with(|a| a.path.clone());
                if let (Ok(exe), Some(path)) = (std::env::current_exe(), path) {
                    let _ = std::process::Command::new(exe).arg("--updated").arg("--config").arg(path).spawn();
                }
                let _ = DestroyWindow(hwnd);
            }
            Effect::Minimize => {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            Effect::Zoom => {
                let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
            }
            Effect::Close => {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

fn post_core(msg: u32) {
    unsafe {
        if let Ok(core) = FindWindowW(&HSTRING::from(ipc::CORE_CLASS), None) {
            let _ = PostMessageW(Some(core), msg, WPARAM(0), LPARAM(0));
        }
    }
}

fn open_page(hwnd: HWND, page: usize) {
    update(hwnd, |a| match page {
        ipc::PAGE_TRAINER => a.go(Page::Trainer),
        ipc::PAGE_MEMORY => a.go(Page::Memory),
        ipc::PAGE_UPDATE => {
            a.go(Page::Updates);
            a.check();
        }
        _ => a.go(Page::Home),
    });
}

fn scale(hwnd: HWND) -> f32 {
    unsafe { GetDpiForWindow(hwnd) as f32 / 96.0 }
}

fn loword(v: isize) -> i32 {
    i32::from(v as i16)
}

/// Координаты мыши из lParam в логических пикселях.
fn mouse(hwnd: HWND, lp: LPARAM) -> (f32, f32) {
    let k = scale(hwnd);
    (loword(lp.0) as f32 / k, loword(lp.0 >> 16) as f32 / k)
}

/// `config` - файл настроек (рядом с ним progress.ini), `page` - ipc::PAGE_*.
pub fn run(config: PathBuf, page: usize) {
    unsafe {
        let class = HSTRING::from(ipc::UI_CLASS);
        if let Ok(open) = FindWindowW(&class, None) {
            let mut pid = 0;
            GetWindowThreadProcessId(open, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let _ = PostMessageW(Some(open), ipc::WM_PAGE, WPARAM(page), LPARAM(0));
            return;
        }
        let Ok(module) = GetModuleHandleW(None) else { return };
        let instance = HINSTANCE(module.0);
        let icon = |metric| {
            let size = GetSystemMetrics(metric);
            LoadImageW(Some(instance), PCWSTR(1 as _), IMAGE_ICON, size, size, LR_SHARED).map(|h| HICON(h.0)).unwrap_or_default()
        };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hIcon: icon(SM_CXICON),
            hIconSm: icon(SM_CXSMICON),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let at = CW_USEDEFAULT;
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            &class,
            w!("KeyboardFix"),
            style,
            at,
            at,
            800,
            600,
            None,
            None,
            Some(instance),
            None,
        ) else {
            return;
        };
        let Ok(gfx) = draw::Gfx::new() else {
            MessageBoxW(None, w!("Не удалось подготовить графику Direct2D."), w!("KeyboardFix"), MB_ICONERROR);
            return;
        };
        create_edits(hwnd, instance);
        APP.with(|a| *a.borrow_mut() = Some(App::new(gfx, config, hwnd.0 as isize)));
        set_fonts(hwnd);
        read_system(hwnd);
        place(hwnd);
        open_page(hwnd, page);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
        update(hwnd, |a| {
            if let Some(focus) = a.focus {
                a.set_focus(focus);
            }
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_KEYDOWN && key_down(hwnd, &msg) {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe fn create_edits(hwnd: HWND, instance: HINSTANCE) {
    let mut edits = EDITS.get();
    for f in FIELDS {
        unsafe {
            let style = WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_CHILD;
            let Ok(e) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                None,
                style,
                0,
                0,
                10,
                10,
                Some(hwnd),
                None,
                Some(instance),
                None,
            ) else {
                continue;
            };
            SendMessageW(e, EM_SETLIMITTEXT, Some(WPARAM(if f == Field::Try { 500 } else { 200 })), None);
            let old = SetWindowLongPtrW(e, GWLP_WNDPROC, edit_proc as *const () as isize);
            EDIT_PROC.set(std::mem::transmute::<isize, WNDPROC>(old));
            edits[f as usize] = e;
        }
    }
    EDITS.set(edits);
}

/// Шрифты полей: GDI, в физических пикселях.
fn set_fonts(hwnd: HWND) {
    let Some(name) = with(|a| a.g.text_font.clone()) else { return };
    let k = scale(hwnd);
    for f in FIELDS {
        let px = if f == Field::Try { 19.0 } else { 14.0 };
        unsafe {
            let font = CreateFontW(
                -(px * k).round() as i32,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                &name,
            );
            let old = SendMessageW(edit(f), WM_GETFONT, None, None);
            SendMessageW(edit(f), WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            let _ = DeleteObject(HGDIOBJ(old.0 as _));
        }
    }
}

/// Тема и анимация из настроек Windows.
fn read_system(hwnd: HWND) {
    unsafe {
        let mut animate = windows::core::BOOL(1);
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animate).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        let theme = theme::Theme::system();
        with(|a| {
            a.theme = theme;
            a.animate = animate.as_bool();
        });
        let dark = windows::core::BOOL::from(theme.dark);
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4);
        // рамки своей нет, а тень от системы нужна
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cyTopHeight: 1, ..Default::default() });
    }
    redraw(hwnd);
}

/// Первый показ: по центру рабочей области и не больше неё.
fn place(hwnd: HWND) {
    let k = scale(hwnd);
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
        let work = info.rcWork;
        let (ww, wh) = (work.right - work.left, work.bottom - work.top);
        let (w, h) = (((SIZE.0 * k) as i32).min(ww), ((SIZE.1 * k) as i32).min(wh));
        let (x, y) = (work.left + (ww - w) / 2, work.top + (wh - h) / 2);
        let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
}

fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let mut client = RECT::default();
    let (zoomed, active) = unsafe {
        BeginPaint(hwnd, &mut ps);
        let _ = GetClientRect(hwnd, &mut client);
        (IsZoomed(hwnd).as_bool(), GetActiveWindow() == hwnd)
    };
    let k = scale(hwnd);
    let (w, h) = (client.right.max(1), client.bottom.max(1));
    let spots = with(|a| {
        a.size = (w as f32 / k, h as f32 / k);
        (a.zoomed, a.active) = (zoomed, active);
        if a.g.begin(hwnd, w as u32, h as u32, k * 96.0).is_err() {
            return None;
        }
        a.paint();
        // окно могло стать выше, а страница короче
        if a.scroll > a.max_scroll() && !a.exercising() {
            a.scroll = a.max_scroll();
            a.moving = true;
        }
        a.moving |= !a.g.end();
        Some((a.edits, a.moving))
    });
    unsafe {
        let _ = EndPaint(hwnd, &ps);
        if let Some(Some((spots, moving))) = spots {
            place_edits(hwnd, spots, k);
            if moving {
                SetTimer(Some(hwnd), TIMER_ANIM, 12, None);
            } else {
                let _ = KillTimer(Some(hwnd), TIMER_ANIM);
            }
        }
    }
}

/// Ставит настоящие поля туда, где для них нарисованы рамки.
fn place_edits(hwnd: HWND, spots: [Option<EditSpot>; 3], k: f32) {
    let before = SPOTS.replace(spots);
    for f in FIELDS {
        let (e, spot, old) = (edit(f), spots[f as usize], before[f as usize]);
        unsafe {
            match spot {
                None if IsWindowVisible(e).as_bool() || old.is_some() => {
                    if GetFocus() == e {
                        let _ = SetFocus(Some(hwnd));
                    }
                    let _ = ShowWindow(e, SW_HIDE);
                }
                None => {}
                Some(s) => {
                    let px = |v: f32| (v * k).round() as i32;
                    let (x, y, w, h) = (px(s.rect.x), px(s.rect.y), px(s.rect.w), px(s.rect.h));
                    let mut r = RECT::default();
                    let _ = GetWindowRect(e, &mut r);
                    let mut at = POINT { x: r.left, y: r.top };
                    let _ = ScreenToClient(hwnd, &mut at);
                    if old.is_none() || (at.x, at.y, r.right - r.left, r.bottom - r.top) != (x, y, w, h) {
                        let _ = SetWindowPos(e, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    }
                    if old.is_none_or(|o| (o.back, o.ink) != (s.back, s.ink)) {
                        let _ = InvalidateRect(Some(e), None, true);
                    }
                }
            }
        }
    }
}

/// Клавиши, общие для окна и полей. `true` - дальше не передавать.
fn key_down(hwnd: HWND, msg: &MSG) -> bool {
    let key = VIRTUAL_KEY(msg.wParam.0 as u16);
    let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    let (scan, extended, repeat) = ((msg.lParam.0 >> 16) as u32 & 0xFF, msg.lParam.0 >> 24 & 1 != 0, msg.lParam.0 >> 30 & 1 != 0);
    let field = FIELDS.into_iter().find(|f| edit(*f) == msg.hwnd);
    let (exercising, settling) = with(|a| (a.exercising(), a.settling())).unwrap_or_default();
    if held(VK_CONTROL) || held(VK_MENU) {
        return false;
    }
    if exercising {
        if key == VK_ESCAPE {
            update(hwnd, |a| {
                a.keys_used = true;
                a.leave();
            });
        } else if !repeat && !extended {
            let caps = unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0;
            update(hwnd, |a| a.press(scan, held(VK_SHIFT), caps));
        }
        return true;
    }
    if settling {
        return true;
    }
    if (VK_F1.0..VK_F1.0 + PAGES.len() as u16).contains(&key.0) {
        let page = PAGES[(key.0 - VK_F1.0) as usize].0;
        update(hwnd, |a| a.go(page));
        return true;
    }
    match key {
        VK_TAB => update(hwnd, |a| a.tab(held(VK_SHIFT))),
        VK_ESCAPE if field != Some(Field::Try) => update(hwnd, |a| a.leave()),
        VK_RETURN if field.is_some() => update(hwnd, |a| a.submit(field.unwrap_or(Field::Try))),
        _ if field.is_some() => return false,
        VK_RETURN | VK_SPACE => {
            if !repeat {
                update(hwnd, |a| {
                    a.keys_used = true;
                    if let Some(f) = a.focus.filter(|f| a.items.iter().any(|i| i.action == *f)) {
                        a.kick((f, 1), 1.0);
                        a.act(f);
                    }
                });
            }
        }
        VK_DELETE => update(hwnd, |a| {
            if let Some(f @ (Action::Remove(..) | Action::Forget(..))) = a.focus {
                a.act(f);
            }
        }),
        VK_LEFT => update(hwnd, |a| a.arrow(-1.0, 0.0)),
        VK_RIGHT => update(hwnd, |a| a.arrow(1.0, 0.0)),
        VK_UP => update(hwnd, |a| a.arrow(0.0, -1.0)),
        VK_DOWN => update(hwnd, |a| a.arrow(0.0, 1.0)),
        VK_PRIOR => scroll_by(hwnd, -400.0),
        VK_NEXT => scroll_by(hwnd, 400.0),
        VK_HOME => scroll_by(hwnd, -1e6),
        VK_END => scroll_by(hwnd, 1e6),
        _ => return false,
    }
    true
}

fn scroll_by(hwnd: HWND, d: f32) {
    update(hwnd, |a| a.scroll = (a.scroll + d).clamp(0.0, a.max_scroll()));
}

fn set_hover(hwnd: HWND, action: Option<Action>) {
    if with(|a| a.hover != action) == Some(true) {
        update(hwnd, |a| a.hover = action);
    }
}

fn track_leave(hwnd: HWND, flags: TRACKMOUSEEVENT_FLAGS) {
    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: flags, hwndTrack: hwnd, dwHoverTime: 0 };
    unsafe {
        let _ = TrackMouseEvent(&mut t);
    }
}

fn hit_test(hwnd: HWND, lp: LPARAM) -> u32 {
    unsafe {
        let mut p = POINT { x: loword(lp.0), y: loword(lp.0 >> 16) };
        let mut c = RECT::default();
        let _ = ScreenToClient(hwnd, &mut p);
        let _ = GetClientRect(hwnd, &mut c);
        let k = scale(hwnd);
        let (x, y) = (p.x as f32 / k, p.y as f32 / k);
        let button = with(|a| a.caption_at(x, y)).flatten();
        if !IsZoomed(hwnd).as_bool() {
            let e = (EDGE as f32 * k) as i32;
            // над кнопками край тоньше, чтобы в них было легко попасть
            let top = if button.is_some() { 1 } else { e };
            let corner = e * 2;
            let (left, right) = (p.x < e, p.x >= c.right - if button.is_some() { 1 } else { e });
            let (up, down) = (p.y < top, p.y >= c.bottom - e);
            if up || down || left || right {
                let (l, r) = (p.x < corner, p.x >= c.right - corner);
                let (u, d) = (p.y < corner, p.y >= c.bottom - corner);
                return match (u, d, l, r) {
                    (true, _, true, _) => HTTOPLEFT,
                    (true, _, _, true) => HTTOPRIGHT,
                    (_, true, true, _) => HTBOTTOMLEFT,
                    (_, true, _, true) => HTBOTTOMRIGHT,
                    _ if up => HTTOP,
                    _ if down => HTBOTTOM,
                    _ if left => HTLEFT,
                    _ => HTRIGHT,
                };
            }
        }
        match button {
            Some(Action::Close) => HTCLOSE,
            // HTMAXBUTTON включает подсказку раскладки окон в Windows 11
            Some(Action::Zoom) => HTMAXBUTTON,
            Some(_) => HTMINBUTTON,
            None if y < CAPTION && with(|a| a.item_at(x, y).is_none()) != Some(false) => HTCAPTION,
            None => HTCLIENT,
        }
    }
}

fn caption_action(hit: usize) -> Option<Action> {
    match hit as u32 {
        HTCLOSE => Some(Action::Close),
        HTMAXBUTTON => Some(Action::Zoom),
        HTMINBUTTON => Some(Action::Minimize),
        _ => None,
    }
}

/// Клиентская область - всё окно. У развёрнутого Windows прячет рамку за краем экрана, её вычитаем.
fn frame(hwnd: HWND, r: &mut RECT) {
    unsafe {
        if !IsZoomed(hwnd).as_bool() {
            return;
        }
        let dpi = GetDpiForWindow(hwnd);
        let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        let (x, y) = (GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + pad, GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + pad);
        r.left += x;
        r.right -= x;
        r.top += y;
        r.bottom -= y;
        // иначе скрытая панель задач не сможет выехать
        let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
        if SHAppBarMessage(ABM_GETSTATE, &mut bar) as u32 & ABS_AUTOHIDE != 0 {
            r.bottom -= 2;
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let default = || unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    match msg {
        WM_NCCALCSIZE if wp.0 != 0 => unsafe { frame(hwnd, &mut (*(lp.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0]) },
        // без -1 система рисует поверх нас старый заголовок
        WM_NCACTIVATE => {
            redraw(hwnd);
            return unsafe { DefWindowProcW(hwnd, msg, wp, LPARAM(-1)) };
        }
        WM_NCHITTEST => return LRESULT(hit_test(hwnd, lp) as isize),
        WM_GETMINMAXINFO => unsafe {
            let k = scale(hwnd);
            let info = &mut *(lp.0 as *mut MINMAXINFO);
            info.ptMinTrackSize = POINT { x: (MIN_SIZE.0 * k) as i32, y: (MIN_SIZE.1 * k) as i32 };
        },
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => paint(hwnd),
        // из свёрнутого окна мышь уже ушла
        WM_SIZE if wp.0 as u32 == SIZE_MINIMIZED => set_hover(hwnd, None),
        WM_SIZE => redraw(hwnd),
        WM_TIMER => match wp.0 {
            TIMER_ANIM | TIMER_STATS => redraw(hwnd),
            _ => return default(),
        },
        WM_DPICHANGED => unsafe {
            let r = *(lp.0 as *const RECT);
            set_fonts(hwnd);
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            redraw(hwnd);
        },
        WM_SETTINGCHANGE => read_system(hwnd),
        WM_CTLCOLOREDIT => {
            let edits = EDITS.get();
            let spot = (0..3).find(|&i| edits[i].0 as isize == lp.0).and_then(|i| SPOTS.get()[i]);
            let Some(s) = spot else { return default() };
            unsafe {
                let dc = HDC(wp.0 as _);
                SetTextColor(dc, theme::colorref(s.ink));
                SetBkColor(dc, theme::colorref(s.back));
                SetDCBrushColor(dc, theme::colorref(s.back));
                return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
            }
        }
        WM_COMMAND if lp.0 != 0 => {
            let Some(f) = FIELDS.into_iter().find(|f| edit(*f).0 as isize == lp.0) else { return default() };
            match (wp.0 >> 16) as u32 {
                EN_SETFOCUS => update(hwnd, |a| a.focus = Some(Action::Edit(f))),
                EN_KILLFOCUS => redraw(hwnd),
                EN_CHANGE if f == Field::Try => {
                    let text = edit_text(f);
                    update(hwnd, |a| a.tried(&text));
                }
                EN_CHANGE => update(hwnd, |a| a.complaint = None),
                _ => {}
            }
        }
        WM_ACTIVATE => {
            unsafe {
                if wp.0 & 0xFFFF == 0 {
                    LAST_FOCUS.set(GetFocus());
                } else {
                    let last = LAST_FOCUS.get();
                    let target = if IsWindowVisible(last).as_bool() { last } else { hwnd };
                    let _ = SetFocus(Some(target));
                }
            }
            redraw(hwnd);
        }
        WM_MOUSEMOVE => {
            let (x, y) = mouse(hwnd, lp);
            track_leave(hwnd, TME_LEAVE);
            if with(|a| a.down == Some(Action::Scroll)) == Some(true) {
                update(hwnd, |a| a.drag_scroll(y));
            }
            set_hover(hwnd, with(|a| a.item_at(x, y).map(|i| i.action)).flatten());
        }
        WM_MOUSELEAVE => set_hover(hwnd, None),
        WM_SETCURSOR if loword(lp.0) as u32 == HTCLIENT && HWND(wp.0 as _) == hwnd => {
            let shape = match with(|a| a.hover).flatten() {
                None | Some(Action::Scroll) => IDC_ARROW,
                Some(Action::Edit(_)) => IDC_IBEAM,
                Some(_) => IDC_HAND,
            };
            unsafe { SetCursor(LoadCursorW(None, shape).ok()) };
            return LRESULT(1);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = mouse(hwnd, lp);
            unsafe { SetCapture(hwnd) };
            update(hwnd, |a| {
                a.keys_used = false;
                let hit = a.item_at(x, y).map(|i| i.action);
                (a.down, a.hover) = (hit, hit);
                a.grab = (y, a.scroll);
                match hit {
                    // поле берёт фокус сразу, как настоящее
                    Some(Action::Edit(f)) => {
                        a.down = None;
                        a.act(Action::Edit(f));
                    }
                    Some(Action::Scroll) | None => {}
                    Some(action) => a.set_focus(action),
                }
            });
        }
        WM_LBUTTONUP => {
            let (x, y) = mouse(hwnd, lp);
            update(hwnd, |a| {
                let over = a.item_at(x, y).map(|i| i.action);
                if let Some(down) = a.down.take()
                    && over == Some(down)
                {
                    a.act(down);
                }
            });
            // сразу пришлёт WM_CAPTURECHANGED, поэтому последним
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        WM_CAPTURECHANGED => update(hwnd, |a| a.down = None),
        WM_MOUSEWHEEL => scroll_by(hwnd, loword(wp.0 as isize >> 16) as f32 * -0.7),
        // ---- кнопки заголовка ----
        WM_NCMOUSEMOVE => {
            track_leave(hwnd, TME_LEAVE | TME_NONCLIENT);
            set_hover(hwnd, caption_action(wp.0));
            return default();
        }
        WM_NCMOUSELEAVE => update(hwnd, |a| (a.hover, a.down) = (None, None)),
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if caption_action(wp.0).is_some() => {
            update(hwnd, |a| a.down = caption_action(wp.0));
        }
        WM_NCLBUTTONUP if caption_action(wp.0).is_some() => update(hwnd, |a| {
            if a.down.take() == caption_action(wp.0)
                && let Some(action) = caption_action(wp.0)
            {
                a.act(action);
            }
        }),
        // одиночный Alt не должен уводить фокус в невидимое меню
        WM_SYSCOMMAND if wp.0 as u32 & 0xFFF0 == SC_KEYMENU && lp.0 == 0 => {}
        ipc::WM_RELOAD => update(hwnd, |a| a.reload()),
        ipc::WM_PAGE => {
            open_page(hwnd, wp.0);
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
            }
        }
        WM_NEWS => update(hwnd, |a| a.receive()),
        WM_DESTROY => {
            unsafe {
                let _ = RemovePropW(hwnd, &HSTRING::from(ipc::RAW_PROP));
                for f in FIELDS {
                    let font = SendMessageW(edit(f), WM_GETFONT, None, None);
                    SendMessageW(edit(f), WM_SETFONT, None, None);
                    let _ = DeleteObject(HGDIOBJ(font.0 as _));
                }
                PostQuitMessage(0);
            }
            // графика освобождается вместе с состоянием
            let app = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take()));
            drop(app);
        }
        _ => return default(),
    }
    LRESULT(0)
}

/// Поле ввода: рисует подсказку, пока пусто.
unsafe extern "system" fn edit_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        // Ctrl+A обработан ниже, а сам EDIT на него только пищит
        if msg == WM_CHAR && wp.0 == 1 {
            return LRESULT(0);
        }
        let result = CallWindowProcW(EDIT_PROC.get(), hwnd, msg, wp, lp);
        match msg {
            WM_KEYDOWN if wp.0 == VK_A.0 as usize && GetKeyState(VK_CONTROL.0 as i32) < 0 => {
                SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
            WM_PAINT if GetWindowTextLengthW(hwnd) == 0 => {
                let edits = EDITS.get();
                let Some(i) = (0..3).find(|&i| edits[i] == hwnd) else { return result };
                let Some(spot) = SPOTS.get()[i] else { return result };
                let hint =
                    if i == Field::Try as usize { "Попробуйте: ghbdtn rfr ltkf" } else { "Имя программы" };
                let mut text: Vec<u16> = hint.encode_utf16().collect();
                let mut r = RECT::default();
                let _ = GetClientRect(hwnd, &mut r);
                r.left += 2;
                let dc = GetDC(Some(hwnd));
                let font = SendMessageW(hwnd, WM_GETFONT, None, None);
                let old = SelectObject(dc, HGDIOBJ(font.0 as _));
                SetTextColor(dc, theme::colorref(spot.hint));
                SetBkMode(dc, TRANSPARENT);
                let _ = HideCaret(Some(hwnd));
                DrawTextW(dc, &mut text, &mut r, DT_SINGLELINE | DT_NOPREFIX);
                let _ = ShowCaret(Some(hwnd));
                SelectObject(dc, old);
                ReleaseDC(Some(hwnd), dc);
            }
            // тут EDIT рисует мимо WM_PAINT и стирает подсказку
            WM_SETFOCUS | WM_KILLFOCUS | WM_CHAR | WM_KEYDOWN | WM_SETTEXT if GetWindowTextLengthW(hwnd) == 0 => {
                let _ = InvalidateRect(Some(hwnd), None, true);
            }
            _ => {}
        }
        result
    }
}
