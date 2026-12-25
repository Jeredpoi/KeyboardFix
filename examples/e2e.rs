//! Сквозная проверка: окно с полем ввода + «набор» через SendInput.
//! Запуск: `e2e.exe путь\к\keyboardfix.exe`. Нужна английская раскладка по умолчанию.
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use std::mem::{size_of, zeroed};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::ProcessStatus::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();

    /// Нажатия и отпускания пробела и Enter, дошедшие до окна.
    static SEEN: [std::sync::atomic::AtomicU32; 2] = [const { std::sync::atomic::AtomicU32::new(0) }; 2];

    unsafe fn pump(ms: u64) {
        let t = std::time::Instant::now();
        while t.elapsed().as_millis() < u128::from(ms) {
            unsafe {
                let mut m: MSG = zeroed();
                while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if m.message == WM_INPUTLANGCHANGEREQUEST {
                        println!("запрос раскладки: {:#x}", m.lParam as usize & 0xFFFF);
                    }
                    if matches!(m.message, WM_KEYDOWN | WM_KEYUP) && matches!(m.wParam as u16, VK_SPACE | VK_RETURN) {
                        SEEN[usize::from(m.message == WM_KEYUP)].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    fn key(vk: u16, up: bool) -> INPUT {
        let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as u16;
        let flags = if up { KEYEVENTF_KEYUP } else { 0 };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
        }
    }
    let en = unsafe { LoadKeyboardLayoutW(wide("00000409").as_ptr(), 0) };
    let has_ru = unsafe { LoadKeyboardLayoutW(wide("00000419").as_ptr(), 0) } as usize & 0xFFFF == 0x419;
    unsafe { ActivateKeyboardLayout(en, 0) };
    let press = |c: char| {
        let (vk, shift) = match c {
            ' ' => (VK_SPACE, false),
            '\n' => (VK_RETURN, false),
            '\u{8}' => (VK_BACK, false),
            '\u{13}' => (VK_PAUSE, false),
            c => {
                let v = unsafe { VkKeyScanExW(c as u16, en) };
                ((v & 0xFF) as u16, v & 0x100 != 0)
            }
        };
        let mut b = vec![];
        if shift {
            b.push(key(VK_LSHIFT, false));
        }
        b.extend([key(vk, false), key(vk, true)]);
        if shift {
            b.push(key(VK_LSHIFT, true));
        }
        let n = unsafe { SendInput(b.len() as u32, b.as_ptr(), size_of::<INPUT>() as i32) };
        assert_eq!(n as usize, b.len(), "SendInput: ошибка {}", unsafe { GetLastError() });
    };

    let cfg = std::env::temp_dir().join("kbfix-e2e.ini");
    std::fs::write(&cfg, "messengers=nothing.exe\n").unwrap();
    let learned = keyboardfix::learn::Learned::path(&cfg);
    let _ = std::fs::remove_file(&learned);
    let mut app = std::process::Command::new(std::env::args().nth(1).expect("путь к keyboardfix.exe"))
        .args(["--accept-injected", "--config"])
        .arg(&cfg)
        .spawn()
        .unwrap();
    let mut failed = 0;
    unsafe {
        let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE | ES_MULTILINE as u32;
        let hwnd = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide("e2e").as_ptr(),
            style,
            50,
            50,
            500,
            300,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        // значок в трее может увести фокус на панель задач - берём его после старта
        pump(1500);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        pump(200);
        let fg = GetForegroundWindow();
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, cls.as_mut_ptr(), 64);
        println!("класс активного окна: {}", String::from_utf16_lossy(&cls[..n as usize]));
        println!(
            "окно {hwnd:?}, активное {:?}, фокус {:?}, раскладка {:?}",
            GetForegroundWindow(),
            GetFocus(),
            GetKeyboardLayout(0)
        );
        // (исходный текст, клавиши, пауза между клавишами, ожидание)
        let cases = [
            ("", "ghbdtn ", 20, "Привет "),
            ("", "ghbdtn vbh ", 0, "Привет, мир "),
            ("", "hello world  ", 20, "Hello, world. "),
            ("Some text ", "ghbdtn ", 20, "Some text привет "),
            ("Done. ", "hello ", 20, "Done. Hello "),
            ("", "hello\nworld ", 20, "Hello\r\nWorld "),
            // на лету: без пробела в конце
            ("", "ghbdtn", 30, "Привет"),
            ("", "ghbdtn? rfr ltkf", 0, "Привет, как дела"),
            ("", "z gjitk ljvjq", 10, "Я пошел домой"),
            ("Some text ", "ghbdtn", 30, "Some text привет"),
            // после Enter щёлкнули в конец первой строки (\u{1}) - это уже не начало фразы
            ("", "i was\n\u{1} there ", 20, "I was there \r\n"),
            ("", "ofc it's 5 pm  ", 20, "Ofc it's 5 pm. "),
            ("", "visit github.com now", 5, "Visit github.com now"),
            // Pause отменяет
            ("", "ghbdtn \u{13}", 20, "Ghbdtn "),
            // отмена не отучает от обычного слова
            ("", "ghbdtn rfr ltkf", 20, "Привет, как дела"),
            // \u{2} - пауза: вопрос получает знак сам, а продолжение его снимает
            ("", "ghbdtn rfr ltkf\u{2}", 20, "Привет, как дела?"),
            ("", "rfr ltkf\u{2} e ", 20, "Как дела у "),
            ("", "rnj nj crfpfk xnj ns ghfd  ", 20, "Кто-то сказал, что ты прав. "),
            // стёртая запятая: в следующий раз её не будет
            ("", "z levf. xnj ns \u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8} xnj ns ghfd ", 20, "Я думаю что ты прав "),
            ("", "z levf. xnj ns ghfd \u{2}", 20, "Я думаю что ты прав "),
        ];
        for (init, keys, gap, want) in cases {
            // Esc сбрасывает буфер программы
            let esc = [key(VK_ESCAPE, false), key(VK_ESCAPE, true)];
            SendInput(2, esc.as_ptr(), size_of::<INPUT>() as i32);
            pump(50);
            ActivateKeyboardLayout(en, 0);
            SetWindowTextW(hwnd, wide(init).as_ptr());
            SendMessageW(hwnd, 0xB1, 1000, 1000);
            let mut slowest = 0;
            for c in keys.chars() {
                if c == '\u{2}' {
                    let end = std::time::Instant::now() + std::time::Duration::from_millis(1600);
                    while std::time::Instant::now() < end {
                        pump(10);
                    }
                    continue;
                }
                if c == '\u{1}' {
                    let mut p = POINT { x: 400, y: 8 };
                    windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut p);
                    SetCursorPos(p.x, p.y);
                    let button = |flags| INPUT {
                        r#type: INPUT_MOUSE,
                        Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..zeroed() } },
                    };
                    let click = [button(MOUSEEVENTF_LEFTDOWN), button(MOUSEEVENTF_LEFTUP)];
                    SendInput(2, click.as_ptr(), size_of::<INPUT>() as i32);
                    pump(100);
                    continue;
                }
                let t = std::time::Instant::now();
                press(c);
                slowest = slowest.max(t.elapsed().as_millis());
                if gap > 0 {
                    pump(gap);
                }
            }
            pump(300);
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), 256);
            let got = String::from_utf16_lossy(&buf[..n as usize]);
            let ok = got == want;
            failed += u32::from(!ok);
            if has_ru && got.starts_with("Привет") && gap > 0 {
                let lang = GetKeyboardLayout(0) as usize & 0xFFFF;
                println!("раскладка после исправления: {lang:#x}");
                failed += u32::from(lang != 0x419);
            }
            print!("[до {slowest} мс] ");
            println!(
                "{} {init:?} + {keys:?} -> {got:?}{}",
                if ok { "OK  " } else { "FAIL" },
                if ok { String::new() } else { format!(", ждали {want:?}") }
            );
        }
    }
    let saved = keyboardfix::learn::Learned::load(&cfg).marks;
    println!("выучено правок: {saved}");
    failed += u32::from(saved != 1);
    let [down, up] = SEEN.each_ref().map(|n| n.load(std::sync::atomic::Ordering::Relaxed));
    println!("пробел и Enter: нажатий {down}, отпусканий {up}");
    failed += u32::from(down != up);
    unsafe {
        use std::os::windows::io::AsRawHandle;
        let mut m: PROCESS_MEMORY_COUNTERS = zeroed();
        K32GetProcessMemoryInfo(app.as_raw_handle(), &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
        let (mut a, mut b, mut kernel, mut user): (FILETIME, FILETIME, FILETIME, FILETIME) =
            (zeroed(), zeroed(), zeroed(), zeroed());
        windows_sys::Win32::System::Threading::GetProcessTimes(app.as_raw_handle(), &mut a, &mut b, &mut kernel, &mut user);
        println!(
            "рабочий набор {} КБ, выделено {} КБ, процессор {} мс",
            m.WorkingSetSize / 1024,
            m.PagefileUsage / 1024,
            (kernel.dwLowDateTime + user.dwLowDateTime) / 10_000
        );
    }
    println!("программа жива: {}", app.try_wait().unwrap().is_none());
    if std::env::args().nth(2).is_some() {
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    let _ = app.kill();
    let _ = app.wait();
    std::process::exit(failed as i32);
}
