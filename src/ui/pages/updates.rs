//! Обновления: номер версии на клавишах и одна кнопка.

use std::sync::mpsc;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use keyboardfix::VERSION;
use keyboardfix::update::{self, Release};

use crate::ui::WM_NEWS;
use crate::ui::app::{Action, App, Effect};
use crate::ui::draw::{Rect, rect, style};

pub enum State {
    Idle,
    Checking,
    Latest,
    Found(Release),
    Loading(Release),
    /// Причина и что предложить: повторить проверку или установку.
    Failed(String, Option<Release>),
}

/// Ответ рабочего потока.
pub enum News {
    Checked(Result<Release, String>),
    Installed(Result<(), String>),
}

impl App {
    fn work(&mut self, job: impl FnOnce() -> News + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.news = rx;
        let hwnd = self.hwnd;
        std::thread::spawn(move || {
            let _ = tx.send(job());
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as _)), WM_NEWS, WPARAM(0), LPARAM(0));
            }
        });
    }

    pub fn check(&mut self) {
        if !matches!(self.update, State::Checking | State::Loading(_)) {
            self.update = State::Checking;
            self.work(|| News::Checked(update::latest()));
        }
    }

    pub fn install(&mut self) {
        let release = match &self.update {
            State::Found(r) | State::Failed(_, Some(r)) => r.clone(),
            _ => return,
        };
        self.update = State::Loading(release.clone());
        self.work(move || {
            let exe = std::env::current_exe().map_err(|_| "Не удалось найти файл программы.".to_string());
            News::Installed(exe.and_then(|exe| update::install(&release, &exe)))
        });
    }

    pub fn receive(&mut self) {
        let Ok(news) = self.news.try_recv() else { return };
        let old = std::mem::replace(&mut self.update, State::Idle);
        self.update = match (news, old) {
            (News::Checked(Ok(r)), _) if update::is_newer(&r.version, VERSION) => State::Found(r),
            (News::Checked(Ok(_)), _) => State::Latest,
            (News::Checked(Err(e)), _) => State::Failed(e, None),
            (News::Installed(Err(e)), State::Loading(r)) => State::Failed(e, Some(r)),
            (News::Installed(Err(e)), _) => State::Failed(e, None),
            (News::Installed(Ok(())), old) => {
                self.fx.push(Effect::Restart);
                old
            }
        };
        // кнопка сменилась - фокус остаётся на ней
        if matches!(self.focus, Some(Action::Check | Action::Install)) {
            let ready = matches!(self.update, State::Found(_) | State::Failed(_, Some(_)));
            self.set_focus(if ready { Action::Install } else { Action::Check });
        }
    }

    pub fn updates(&mut self, col: Rect) -> f32 {
        let t = self.theme;
        self.title("Обновления", "Номер вашей версии", col);
        let busy = matches!(self.update, State::Checking | State::Loading(_));
        let (mut x, y) = (col.x, col.y + 96.0);
        for (i, c) in VERSION.chars().enumerate() {
            let w = if c == '.' { 44.0 } else { 84.0 };
            // пока идёт работа, клавиши нажимаются волной
            let mut press = 0.0;
            if busy && self.animate {
                self.moving = true;
                press = (self.clock() * 5.0 - i as f32 * 0.7).sin().max(0.0);
            }
            let top = self.g.cap(rect(x, y, w, 88.0), press, t.key, t.key_side);
            self.g.text(&c.to_string(), top, style(38.0, t.latin).semi().center());
            x += w + 8.0;
        }

        let y = y + 122.0;
        let (head, about, main) = match &self.update {
            State::Idle => {
                ("Новая версия ставится одной кнопкой".into(), "Настройки и результаты тренажёра сохранятся.".into(), None)
            }
            State::Checking => ("Проверяю…".into(), "Обычно это пара секунд.".into(), None),
            State::Latest => ("У вас последняя версия".into(), String::new(), None),
            State::Found(r) => (
                format!("Вышла версия {}", r.version),
                "Программа скачает её, поставит и перезапустится. Настройки сохранятся.".into(),
                Some((format!("Установить {}", r.version), Action::Install)),
            ),
            State::Loading(r) => (format!("Скачиваю версию {}…", r.version), "Окно перезапустится само.".into(), None),
            State::Failed(e, r) => {
                let what =
                    if r.is_some() { "Не удалось обновить" } else { "Не удалось проверить" };
                (what.into(), e.clone(), r.as_ref().map(|r| (format!("Установить {}", r.version), Action::Install)))
            }
        };
        let bad = matches!(self.update, State::Failed(..));
        self.g.text(&head, rect(col.x, y, col.w, 30.0), style(20.0, if bad { t.error } else { t.ink }).semi());
        let mut y = y + 36.0;
        if !about.is_empty() {
            let s = style(14.0, t.muted).wrap();
            let h = self.g.measure(&about, &s, 560.0).1;
            self.g.text(&about, rect(col.x, y, 560.0, h + 4.0), s);
            y += h;
        }
        y += 24.0;

        let mut x = col.x;
        if !busy {
            let (label, action) = main.unwrap_or(("Проверить обновления".into(), Action::Check));
            let w = self.button_width(&label);
            self.button(&label, rect(x, y, w, 44.0), action, true);
            x += w + 24.0;
        }
        self.link("Страница на GitHub", x, y + 10.0, Action::Web);
        let note = "В интернет программа выходит только отсюда: проверить версию и скачать новую.";
        self.g.text(note, rect(col.x, y + 72.0, col.w, 20.0), style(13.0, t.muted));
        y + 92.0
    }
}
