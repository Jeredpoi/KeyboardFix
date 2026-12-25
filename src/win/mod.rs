//! Хуки, ввод и цикл сообщений.
//!
//! Всё живёт в одном потоке. Обработчик хука только считает (микросекунды) и
//! при необходимости подменяет пробел/Enter пачкой SendInput: пачка встаёт в
//! очередь ввода целиком, поэтому быстрый набор не перемешивается с правкой.

mod tray;

use keyboardfix::config::Config;
use keyboardfix::engine::{Ctx, Edit, Engine};
use keyboardfix::learn::Learned;
use keyboardfix::{ipc, layout};
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Метка наших событий, чтобы хук их пропускал.
const MAGIC: usize = 0x4B46_4958;
const WM_QUERY_CONTEXT: u32 = WM_APP + 2;
/// Здесь не вводят паролей - можно править первое же слово на лету.
const OFFICE: [&str; 5] = ["winword.exe", "powerpnt.exe", "onenote.exe", "wordpad.exe", "obsidian.exe"];
const WM_SYNC_MOUSE: u32 = WM_APP + 3;
const TIMER_REHOOK: usize = 1;
const TIMER_ASK: usize = 2;
const TIMER_LEARNED: usize = 3;
/// Выученное пишем на диск не из обработчика клавиш, а чуть позже.
const LEARNED_MS: u32 = 1000;
/// Столько не печатают, прежде чем поставить "?".
const ASK_MS: u32 = 1200;
/// Автоповтор приходит чаще. Если дольше - отпускание клавиши мы пропустили
/// (Win+L, окно администратора), и это новое нажатие.
const REPEAT_MS: u32 = 1100;
const EM_GETSEL: u32 = 0xB0;
const EM_LINEINDEX: u32 = 0xBB;
const EM_GETLINE: u32 = 0xC4;
const EM_LINEFROMCHAR: u32 = 0xC9;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Активное окно и что о нём известно.
#[derive(Default)]
struct Target {
    hwnd: isize,
    exe: String,
    excluded: bool,
    messenger: bool,
    trusted: bool,
    /// Окно самой программы.
    own: bool,
}

pub struct App {
    pub cfg: Config,
    path: PathBuf,
    hwnd: HWND,
    engine: Engine,
    target: Target,
    /// Когда клавишу нажали в последний раз; 0 - отпущена.
    down: [u32; 256],
    /// Напечатана буква: если дальше пауза, проверим, не вопрос ли это.
    ask_later: bool,
    last_key: u32,
    kbd_hook: HHOOK,
    mouse_hook: HHOOK,
    shift_tap: u32,
    shift_clean: bool,
    /// Принимать чужой программный ввод (для автотестов).
    accept_injected: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Доступ к состоянию; при повторном входе - `None`, а не паника.
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn pressed(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// Окно с фокусом внутри активного окна.
fn focused(fg: HWND) -> (HWND, u32) {
    unsafe {
        let tid = GetWindowThreadProcessId(fg, null_mut());
        let mut gui: GUITHREADINFO = zeroed();
        gui.cbSize = size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(tid, &mut gui) != 0 && !gui.hwndFocus.is_null() {
            return (gui.hwndFocus, GetWindowThreadProcessId(gui.hwndFocus, null_mut()));
        }
        (fg, tid)
    }
}

/// Русская (`true`) или английская раскладка; остальные не поддерживаются.
fn layout_lang(hkl: HKL) -> Option<bool> {
    match hkl as usize & 0x3FF {
        0x09 => Some(false),
        0x19 => Some(true),
        _ => None,
    }
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize]).to_lowercase()
}

fn exe_name(hwnd: HWND) -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().unwrap_or("").to_lowercase()
    }
}

/// Полноэкранная игра: там пробел - это прыжок, а не конец слова.
fn is_fullscreen_game(hwnd: HWND) -> bool {
    unsafe {
        if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION {
            return false;
        }
        let class = class_name(hwnd);
        if class.starts_with("chrome_") || class.starts_with("mozilla") {
            return false;
        }
        let mut r: RECT = zeroed();
        let mut m: MONITORINFO = zeroed();
        m.cbSize = size_of::<MONITORINFO>() as u32;
        GetWindowRect(hwnd, &mut r);
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m) == 0 {
            return false;
        }
        let mon = m.rcMonitor;
        r.left <= mon.left && r.top <= mon.top && r.right >= mon.right && r.bottom >= mon.bottom
    }
}

fn is_password(hwnd: HWND) -> bool {
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    class_name(hwnd).contains("edit") && style & ES_PASSWORD as u32 != 0
}

fn key_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: MAGIC } },
    }
}

/// Придержанная клавиша: код, скан-код, флаги.
type Tail = (u16, u16, u32);

/// Стереть, напечатать и дослать клавишу, которую мы придержали. `None` - Windows
/// не приняла ничего, `Some(false)` - только часть.
fn send(edit: &Edit, tail: Option<Tail>) -> Option<bool> {
    let mut batch = Vec::with_capacity((edit.back + edit.text.len() + 1) * 2);
    for _ in 0..edit.back {
        batch.push(key_input(VK_BACK, 0x0E, 0));
        batch.push(key_input(VK_BACK, 0x0E, KEYEVENTF_KEYUP));
    }
    for unit in edit.text.encode_utf16() {
        batch.push(key_input(0, unit, KEYEVENTF_UNICODE));
        batch.push(key_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    // только нажатие: отпустит её сам пользователь, иначе отпусканий будет два
    // и сайт, который ждёт keyup от Enter, отправит сообщение дважды
    if let Some((vk, scan, flags)) = tail {
        batch.push(key_input(vk, scan, flags));
    }
    if batch.is_empty() {
        return Some(true);
    }
    let n = unsafe { SendInput(batch.len() as u32, batch.as_ptr(), size_of::<INPUT>() as i32) } as usize;
    (n > 0).then_some(n == batch.len())
}

fn switch_layout(ru: bool) {
    unsafe {
        let mut list = [null_mut(); 16];
        let n = GetKeyboardLayoutList(list.len() as i32, list.as_mut_ptr());
        let found = list[..n.max(0) as usize].iter().find(|&&h| layout_lang(h) == Some(ru));
        if let Some(&hkl) = found {
            let (focus, _) = focused(GetForegroundWindow());
            PostMessageW(focus, WM_INPUTLANGCHANGEREQUEST, 0, hkl as LPARAM);
        }
    }
}

enum Action {
    Pass,
    /// Придержать клавишу и выполнить правку.
    Replace(Edit, Option<Tail>),
}

impl App {
    /// Курсор куда-то переставили мышью или сменой окна.
    fn moved(&mut self) {
        self.engine.reset(self.click_ctx(), self.target.trusted);
    }

    fn click_ctx(&self) -> Ctx {
        if self.target.messenger || self.cfg.cap_after_click { Ctx::Start } else { Ctx::Unknown }
    }

    fn refresh_target(&mut self) {
        let fg = unsafe { GetForegroundWindow() };
        if fg as isize == self.target.hwnd {
            return;
        }
        let exe = exe_name(fg);
        let messenger = self.cfg.messengers.contains(&exe);
        self.target = Target {
            hwnd: fg as isize,
            excluded: self.cfg.exclude.contains(&exe),
            messenger,
            own: class_name(fg) == ipc::UI_CLASS.to_lowercase(),
            trusted: messenger || OFFICE.contains(&exe.as_str()),
            exe,
        };
        self.moved();
    }

    pub fn target_exe(&self) -> &str {
        &self.target.exe
    }

    pub fn save(&mut self) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&self.path, self.cfg.render());
        self.forget_target();
        let ui = find(ipc::UI_CLASS);
        if !ui.is_null() {
            unsafe { PostMessageW(ui, ipc::WM_RELOAD, 0, 0) };
        }
    }

    /// Список исключений мог измениться - определим окно заново.
    fn forget_target(&mut self) {
        self.target = Target::default();
        self.engine.reset(Ctx::Unknown, false);
    }

    fn hook_keyboard(&mut self) {
        unsafe {
            // сначала новый: если не выйдет, останется прежний
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), GetModuleHandleW(null()), 0);
            if !hook.is_null() {
                let old = std::mem::replace(&mut self.kbd_hook, hook);
                if !old.is_null() {
                    UnhookWindowsHookEx(old);
                }
            }
        }
    }

    /// Мышь слушаем, только пока клик что-то меняет: в играх и при обычной
    /// работе мышью хука нет вообще.
    fn sync_mouse_hook(&mut self) {
        unsafe {
            let need = self.engine.cares_about_click(self.click_ctx());
            if need && self.mouse_hook.is_null() {
                self.mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), GetModuleHandleW(null()), 0);
            } else if !need && !self.mouse_hook.is_null() {
                UnhookWindowsHookEx(self.mouse_hook);
                self.mouse_hook = null_mut();
            }
        }
    }

    fn key_up(&mut self, k: &KBDLLHOOKSTRUCT) -> Action {
        self.down[(k.vkCode & 0xFF) as usize] = 0;
        let shift = matches!(k.vkCode as u16, VK_LSHIFT | VK_RSHIFT | VK_SHIFT);
        if !shift || !self.cfg.double_shift || !std::mem::take(&mut self.shift_clean) {
            return Action::Pass;
        }
        if k.time.wrapping_sub(std::mem::replace(&mut self.shift_tap, k.time)) < 350 {
            self.shift_tap = 0;
            if self.cfg.enabled
                && let Some(edit) = self.convert(k.time)
            {
                return Action::Replace(edit, None);
            }
        }
        Action::Pass
    }

    /// Pause: отменить или перевести. В исключённых программах ничему не учимся.
    fn convert(&mut self, now: u32) -> Option<Edit> {
        let cfg =
            Config { learn: self.cfg.learn && !self.target.excluded, exclude: Vec::new(), messengers: Vec::new(), ..self.cfg };
        self.engine.convert(now, &cfg)
    }

    fn save_learned(&mut self) {
        if std::mem::take(&mut self.engine.news) {
            self.engine.learned.save(&self.path);
            let ui = find(ipc::UI_CLASS);
            if !ui.is_null() {
                unsafe { PostMessageW(ui, ipc::WM_RELOAD, 0, 0) };
            }
        }
    }

    /// Перестали печатать: возможно, пора поставить "?".
    fn paused(&mut self) -> Option<Edit> {
        // окно могло смениться само, без клавиш и мыши
        if !self.cfg.enabled
            || self.target.excluded
            || unsafe { GetForegroundWindow() } != self.target.hwnd as HWND
            || [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN, VK_LBUTTON].into_iter().any(pressed)
        {
            return None;
        }
        let edit = self.engine.idle(&self.cfg)?;
        match self.replace(edit, None) {
            Action::Replace(edit, _) => Some(edit),
            Action::Pass => None,
        }
    }

    /// Последняя проверка перед вмешательством в текст.
    fn replace(&mut self, edit: Edit, tail: Option<Tail>) -> Action {
        let fg = self.target.hwnd as HWND;
        if is_fullscreen_game(fg) || is_password(focused(fg).0) {
            self.engine.reset(Ctx::Unknown, false);
            return Action::Pass;
        }
        Action::Replace(edit, tail)
    }

    fn key_down(&mut self, k: &KBDLLHOOKSTRUCT) -> Action {
        let vk = k.vkCode as u16;
        let before = std::mem::replace(&mut self.down[(vk & 0xFF) as usize], k.time.max(1));
        let held = before != 0 && k.time.wrapping_sub(before) < REPEAT_MS;
        self.last_key = k.time;
        let is_shift = matches!(vk, VK_LSHIFT | VK_RSHIFT | VK_SHIFT);
        if is_shift {
            self.shift_clean |= !held;
        } else {
            self.shift_clean = false;
            self.shift_tap = 0;
        }
        if !self.cfg.enabled {
            return Action::Pass;
        }
        if matches!(vk, VK_LCONTROL | VK_RCONTROL | VK_CONTROL | VK_LMENU | VK_RMENU | VK_MENU | VK_LWIN | VK_RWIN) {
            self.engine.layout_may_change();
        }
        // Модификаторы сами по себе курсор не двигают.
        if is_shift
            || matches!(
                vk,
                VK_LCONTROL
                    | VK_RCONTROL
                    | VK_CONTROL
                    | VK_LMENU
                    | VK_RMENU
                    | VK_MENU
                    | VK_LWIN
                    | VK_RWIN
                    | VK_CAPITAL
                    | VK_NUMLOCK
            )
        {
            return Action::Pass;
        }
        self.refresh_target();
        // идёт тренировка слепой печати
        if self.target.own && !unsafe { GetPropW(self.target.hwnd as HWND, wide(ipc::RAW_PROP).as_ptr()) }.is_null() {
            return Action::Pass;
        }
        let win = pressed(VK_LWIN) || pressed(VK_RWIN);
        if win && vk == VK_SPACE {
            return Action::Pass; // смена раскладки: курсор на месте, набранное ещё в силе
        }
        if win || pressed(VK_CONTROL) || pressed(VK_MENU) {
            self.engine.reset(Ctx::Unknown, self.target.trusted);
            return Action::Pass;
        }
        // Чужой программный ввод (макросы, менеджеры паролей) не разбираем.
        if k.flags & LLKHF_INJECTED != 0 && !self.accept_injected {
            self.engine.reset(Ctx::Unknown, self.target.trusted);
            return Action::Pass;
        }
        // в игре буфер не заводим - значит, нет и хука мыши
        if self.engine.is_idle() && !self.target.messenger && is_fullscreen_game(self.target.hwnd as HWND) {
            self.moved();
            return Action::Pass;
        }
        let shift = pressed(VK_SHIFT);
        let scan = k.scanCode as u16;
        // В исключённых программах работает только ручное исправление.
        let off = Config {
            layout: false,
            live: false,
            capitals: false,
            commas: false,
            ask: false,
            learn: false,
            double_space: false,
            enter_end: false,
            exclude: Vec::new(),
            messengers: Vec::new(),
            ..self.cfg
        };
        let auto = !self.target.excluded;
        let cfg = if auto { &self.cfg } else { &off };

        match vk {
            // удержание не должно мигать раскладкой туда-сюда
            VK_PAUSE if held => {}
            VK_PAUSE => {
                return match self.convert(k.time) {
                    Some(edit) => Action::Replace(edit, None),
                    None => Action::Pass,
                };
            }
            VK_BACK => self.engine.backspace(),
            VK_LEFT | VK_RIGHT if !shift => self.engine.arrow(vk == VK_LEFT, self.target.trusted, cfg),
            VK_DELETE if !shift => self.engine.delete(self.target.trusted),
            VK_SPACE | VK_RETURN => {
                let edit = if vk == VK_SPACE {
                    self.engine.space(k.time, held, cfg)
                } else {
                    self.engine.enter(shift, self.target.messenger, k.time, cfg)
                };
                if let Some(edit) = edit {
                    // у Enter на цифровом блоке свой флаг
                    let flags = if k.flags & LLKHF_EXTENDED != 0 { KEYEVENTF_EXTENDEDKEY } else { 0 };
                    return self.replace(edit, Some((vk, scan, flags)));
                }
            }
            _ => {
                let (_, tid) = focused(self.target.hwnd as HWND);
                let lang = layout_lang(unsafe { GetKeyboardLayout(tid) });
                let extended = k.flags & LLKHF_EXTENDED != 0;
                let caps = unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0;
                let c = match (vk, lang) {
                    (VK_NUMPAD0..=VK_NUMPAD9, _) => char::from_digit(u32::from(vk - VK_NUMPAD0), 10),
                    (_, Some(ru)) if !extended && layout::is_standard(k.scanCode, vk) => {
                        layout::from_scan(k.scanCode, shift, caps, ru)
                    }
                    _ => None,
                };
                match c {
                    Some(c) => {
                        self.ask_later = auto;
                        let edit = self.engine.char(c, lang == Some(true), held, k.time, cfg);
                        if auto && self.engine.wants_context() {
                            unsafe { PostMessageW(self.hwnd, WM_QUERY_CONTEXT, self.engine.generation as WPARAM, 0) };
                        }
                        if let Some(edit) = edit {
                            return self.replace(edit, None);
                        }
                    }
                    // стрелки, Tab, Esc, Delete, F-клавиши
                    None => self.engine.reset(Ctx::Unknown, self.target.trusted),
                }
            }
        }
        Action::Pass
    }
}

unsafe extern "system" fn on_key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(lp as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != MAGIC {
                let action = with(|app| {
                    let action = match wp as u32 {
                        WM_KEYDOWN | WM_SYSKEYDOWN => app.key_down(k),
                        _ => app.key_up(k),
                    };
                    app.sync_mouse_hook();
                    if app.engine.news {
                        SetTimer(app.hwnd, TIMER_LEARNED, LEARNED_MS, None);
                    }
                    if std::mem::take(&mut app.ask_later) && app.engine.may_ask(&app.cfg) {
                        SetTimer(app.hwnd, TIMER_ASK, ASK_MS, None);
                    }
                    action
                });
                // SendInput снова вызовет этот хук, поэтому состояние уже отпущено
                if let Some(Action::Replace(edit, tail)) = action {
                    let sent = send(&edit, tail);
                    if let Some(ru) = edit.to_ru.filter(|_| sent.is_some()) {
                        switch_layout(ru);
                    }
                    let key_down = matches!(wp as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                    if sent != Some(true) {
                        // что теперь в поле - неизвестно
                        with(|app| app.engine.reset(Ctx::Unknown, false));
                    }
                    if sent.is_some() && key_down {
                        return 1;
                    }
                }
            }
        }
        CallNextHookEx(null_mut(), code, wp, lp)
    }
}

unsafe extern "system" fn on_mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(wp as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) {
        with(|app| {
            app.moved();
            // снимаем хук не изнутри него самого, а чуть позже
            unsafe { PostMessageW(app.hwnd, WM_SYNC_MOUSE, 0, 0) };
        });
    }
    unsafe { CallNextHookEx(null_mut(), code, wp, lp) }
}

/// Спрашивает у стандартного поля ввода, что стоит перед курсором.
fn query_context(generation: u32) {
    unsafe {
        let (edit, _) = focused(GetForegroundWindow());
        let class = class_name(edit);
        if !class.contains("edit") || is_password(edit) {
            return;
        }
        let ask = |msg, wp: WPARAM, lp: LPARAM| {
            let mut out = 0usize;
            let ok = SendMessageTimeoutW(edit, msg, wp, lp, SMTO_ABORTIFHUNG, 30, &mut out);
            (ok != 0).then_some(out)
        };
        let mut sel = [0u32; 2];
        let mut read = || {
            ask(EM_GETSEL, &raw mut sel[0] as WPARAM, &raw mut sel[1] as LPARAM)?;
            let pos = sel[1] as usize;
            let line = ask(EM_LINEFROMCHAR, pos, 0)?;
            let start = ask(EM_LINEINDEX, line, 0)?;
            let len = pos.checked_sub(start)?;
            let mut buf = vec![0u16; (len + 1).max(2)];
            if buf.len() > 4096 {
                return None;
            }
            buf[0] = buf.len() as u16;
            let got = ask(EM_GETLINE, line, buf.as_mut_ptr() as LPARAM)?;
            let mut line = &buf[..len.min(got).min(buf.len())];
            // Wine отдаёт строку обрезанной; у простого Edit можно взять весь текст.
            if line.contains(&0) {
                if class != "edit" || pos > 8192 {
                    return None;
                }
                buf = vec![0u16; pos + 1];
                ask(WM_GETTEXT, buf.len(), buf.as_mut_ptr() as LPARAM)?;
                line = buf.get(start..pos)?;
            }
            Some((String::from_utf16_lossy(line), start == 0))
        };
        if let Some((text, at_start)) = read() {
            with(|app| app.engine.set_context(generation, &text, at_start));
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_QUERY_CONTEXT => query_context(wp as u32),
        ipc::WM_SHOW => open_ui(ipc::PAGE_HOME),
        ipc::WM_RELOAD => {
            with(|app| {
                // файл занят - остаёмся при своих, а не сбрасываем всё
                if let Some(cfg) = load(&app.path) {
                    app.cfg = cfg;
                }
                app.forget_target();
                app.sync_mouse_hook();
            });
            tray::refresh(hwnd);
        }
        ipc::WM_QUIT_CORE => unsafe {
            DestroyWindow(hwnd);
        },
        WM_SYNC_MOUSE => {
            with(App::sync_mouse_hook);
        }
        ipc::WM_LEARNED => {
            with(|app| app.engine.set_learned(Learned::load(&app.path)));
        }
        WM_TIMER if wp == TIMER_LEARNED => {
            unsafe { KillTimer(hwnd, TIMER_LEARNED) };
            with(App::save_learned);
        }
        WM_TIMER if wp == TIMER_ASK => {
            unsafe { KillTimer(hwnd, TIMER_ASK) };
            if let Some(edit) = with(App::paused).flatten()
                && send(&edit, None) != Some(true)
            {
                with(|app| app.engine.reset(Ctx::Unknown, false));
            }
        }
        // Windows молча снимает хук, если система подвисала; после сна - тоже.
        WM_TIMER | WM_POWERBROADCAST => {
            // Если только что печатали - хук жив, и буфер терять незачем.
            let idle = |app: &App| (unsafe { GetMessageTime() } as u32).wrapping_sub(app.last_key) > 60_000;
            with(|app| {
                if msg == WM_POWERBROADCAST || idle(app) {
                    app.hook_keyboard();
                    // без хука могли напечатать что угодно
                    app.engine.reset(Ctx::Unknown, app.target.trusted);
                    app.sync_mouse_hook();
                }
            });
            return 1;
        }
        WM_DESTROY => {
            with(App::save_learned);
            tray::remove(hwnd); // пока окно ещё существует
            unsafe { PostQuitMessage(0) }
        }
        _ => {
            if tray::handle(hwnd, msg, wp, lp) {
                return 0;
            }
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
    }
    0
}

fn find(class: &str) -> HWND {
    unsafe { FindWindowW(wide(class).as_ptr(), null()) }
}

fn load(path: &std::path::Path) -> Option<Config> {
    std::fs::read(path).map(|b| Config::parse(&String::from_utf8_lossy(&b))).ok()
}

/// Показывает окно программы: уже открытое или новым процессом.
pub fn open_ui(page: usize) {
    let ui = find(ipc::UI_CLASS);
    if !ui.is_null() {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(ui, &mut pid);
            AllowSetForegroundWindow(pid);
            PostMessageW(ui, ipc::WM_PAGE, page, 0);
        }
        return;
    }
    let Some(path) = with(|a| a.path.clone()) else { return };
    if let Ok(exe) = std::env::current_exe()
        && let Ok(child) = std::process::Command::new(exe).arg("--ui").arg(page.to_string()).arg("--config").arg(path).spawn()
    {
        unsafe { AllowSetForegroundWindow(child.id()) };
    }
}

pub fn run() {
    let (mut accept_injected, mut updated, mut show) = (false, false, false);
    let mut path = None;
    let mut ui: Option<usize> = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--accept-injected") => accept_injected = true,
            Some("--updated") => updated = true,
            Some("--settings") => show = true,
            Some("--ui") => ui = args.next().and_then(|p| p.to_str()?.parse().ok()),
            Some("--config") => path = args.next().map(PathBuf::from),
            _ => {}
        }
    }
    let path = path.unwrap_or_else(|| {
        let base = std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
        base.join("KeyboardFix").join("config.ini")
    });
    if let Some(page) = ui {
        return crate::ui::run(path, page);
    }

    unsafe {
        let mutex = CreateMutexW(null(), 0, wide("Local\\KeyboardFix.Single").as_ptr());
        // после обновления ждём, пока прежняя версия закроется
        if mutex.is_null() || WaitForSingleObject(mutex, if updated { 10_000 } else { 0 }) == WAIT_TIMEOUT {
            let running = find(ipc::CORE_CLASS);
            if !running.is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(running, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(running, ipc::WM_SHOW, 0, 0);
            }
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            keyboardfix::update::cleanup(&exe);
        }
        // Хук обязан отвечать мгновенно даже под нагрузкой; работы у потока почти нет.
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);

        let first_run = !path.exists();
        let cfg = load(&path).unwrap_or_default();
        let instance = GetModuleHandleW(null());
        let class = wide(ipc::CORE_CLASS);
        let wc = WNDCLASSW { lpfnWndProc: Some(wnd_proc), hInstance: instance, lpszClassName: class.as_ptr(), ..zeroed() };
        RegisterClassW(&wc);
        // Обычное скрытое окно, а не HWND_MESSAGE: иначе не придут TaskbarCreated и WM_POWERBROADCAST.
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("KeyboardFix").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let mut app = App {
            cfg,
            path,
            hwnd,
            engine: Engine::default(),
            target: Target::default(),
            down: [0; 256],
            ask_later: false,
            last_key: 0,
            kbd_hook: null_mut(),
            mouse_hook: null_mut(),
            shift_tap: 0,
            shift_clean: false,
            accept_injected,
        };
        app.engine.set_learned(Learned::load(&app.path));
        app.hook_keyboard();
        if app.kbd_hook.is_null() {
            MessageBoxW(
                null_mut(),
                wide("Не удалось подключиться к клавиатуре.").as_ptr(),
                wide("KeyboardFix").as_ptr(),
                MB_ICONERROR,
            );
            return;
        }
        if first_run {
            app.save();
        }
        APP.with(|a| *a.borrow_mut() = Some(app));
        tray::add(hwnd);
        if first_run || updated || show {
            open_ui(if updated { ipc::PAGE_UPDATE } else { ipc::PAGE_HOME });
        }
        SetTimer(hwnd, TIMER_REHOOK, 5 * 60 * 1000, None);

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
        with(|app| {
            UnhookWindowsHookEx(app.kbd_hook);
            if !app.mouse_hook.is_null() {
                UnhookWindowsHookEx(app.mouse_hook);
            }
        });
    }
}
