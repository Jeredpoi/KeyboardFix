//! Тренажёр: список уроков, упражнение и результат.

use std::time::Instant;

use keyboardfix::layout;
use keyboardfix::trainer::{self, Lesson, Outcome, Progress, Session, Stats};

use crate::ui::app::{Action, App, CAPTION, Effect, plural};
use crate::ui::draw::{Gfx, Rect, rect, style};
use crate::ui::theme::{alpha, mix};

pub enum Stage {
    List,
    Run(Box<Run>),
    Done(Summary),
}

pub struct Run {
    index: usize,
    lesson: Lesson,
    session: Session,
    start: Instant,
    /// Клавиша, нажатая по ошибке: подсвечена до следующего нажатия.
    wrong: Option<u32>,
}

pub struct Summary {
    index: usize,
    lesson: Lesson,
    stats: Stats,
    stars: u8,
    record: bool,
    before: Option<Stats>,
    /// Пальцы ещё печатают: первые мгновения клавиши не слушаем.
    at: Instant,
}

const FINGERS: [&str; 9] = [
    "Левый мизинец",
    "Левый безымянный",
    "Левый средний",
    "Левый указательный",
    "Большой палец",
    "Правый указательный",
    "Правый средний",
    "Правый безымянный",
    "Правый мизинец",
];

const LSHIFT: u32 = 0x2A;
const RSHIFT: u32 = 0x36;
const SPACE: u32 = 0x39;

/// Ряды клавиатуры: скан-код, ширина, подпись служебной клавиши.
const ROWS: [&[(u32, f32, &str)]; 5] = [
    &[
        (0x29, 1.0, ""),
        (0x02, 1.0, ""),
        (0x03, 1.0, ""),
        (0x04, 1.0, ""),
        (0x05, 1.0, ""),
        (0x06, 1.0, ""),
        (0x07, 1.0, ""),
        (0x08, 1.0, ""),
        (0x09, 1.0, ""),
        (0x0A, 1.0, ""),
        (0x0B, 1.0, ""),
        (0x0C, 1.0, ""),
        (0x0D, 1.0, ""),
        (0x0E, 2.0, "Backspace"),
    ],
    &[
        (0x0F, 1.5, "Tab"),
        (0x10, 1.0, ""),
        (0x11, 1.0, ""),
        (0x12, 1.0, ""),
        (0x13, 1.0, ""),
        (0x14, 1.0, ""),
        (0x15, 1.0, ""),
        (0x16, 1.0, ""),
        (0x17, 1.0, ""),
        (0x18, 1.0, ""),
        (0x19, 1.0, ""),
        (0x1A, 1.0, ""),
        (0x1B, 1.0, ""),
        (0x2B, 1.5, ""),
    ],
    &[
        (0x3A, 1.75, "Caps Lock"),
        (0x1E, 1.0, ""),
        (0x1F, 1.0, ""),
        (0x20, 1.0, ""),
        (0x21, 1.0, ""),
        (0x22, 1.0, ""),
        (0x23, 1.0, ""),
        (0x24, 1.0, ""),
        (0x25, 1.0, ""),
        (0x26, 1.0, ""),
        (0x27, 1.0, ""),
        (0x28, 1.0, ""),
        (0x1C, 2.25, "Enter"),
    ],
    &[
        (LSHIFT, 2.25, "Shift"),
        (0x2C, 1.0, ""),
        (0x2D, 1.0, ""),
        (0x2E, 1.0, ""),
        (0x2F, 1.0, ""),
        (0x30, 1.0, ""),
        (0x31, 1.0, ""),
        (0x32, 1.0, ""),
        (0x33, 1.0, ""),
        (0x34, 1.0, ""),
        (0x35, 1.0, ""),
        (RSHIFT, 2.75, "Shift"),
    ],
    &[
        (0, 1.5, "Ctrl"),
        (0, 1.25, "Win"),
        (0, 1.25, "Alt"),
        (SPACE, 6.5, ""),
        (0, 1.5, "Alt"),
        (0, 1.25, "Fn"),
        (0, 1.75, "Ctrl"),
    ],
];
const UNITS: f32 = 15.0;

fn speed(s: &Stats) -> String {
    format!("{} зн/мин", s.cpm)
}

impl App {
    /// Первый урок без звёзд - с него и продолжаем.
    fn next_lesson(&self) -> usize {
        trainer::lessons(self.ru).iter().position(|l| self.progress.stars(l.id) == 0).unwrap_or(0)
    }

    pub fn start(&mut self, index: usize) {
        let Some(lesson) = trainer::lessons(self.ru).get(index) else { return };
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let session = Session::new(lesson, seed);
        self.stage = Stage::Run(Box::new(Run { index, lesson: *lesson, session, start: Instant::now(), wrong: None }));
        self.keys_used = false;
        self.focus = None;
        self.fx.push(Effect::Raw(true));
        self.fx.push(Effect::Focus(None));
    }

    pub fn again(&mut self) {
        if let Stage::Done(s) = &self.stage {
            self.start(s.index);
        }
    }

    pub fn leave(&mut self) {
        let index = match &self.stage {
            Stage::Run(r) => r.index,
            Stage::Done(s) => s.index,
            Stage::List => return,
        };
        self.stage = Stage::List;
        self.fx.push(Effect::Raw(false));
        self.set_focus(Action::Lesson(index));
    }

    /// Нажатие во время упражнения.
    pub fn press(&mut self, scan: u32, shift: bool, caps: bool) {
        let Stage::Run(run) = &mut self.stage else { return };
        let c = if scan == SPACE { Some(' ') } else { layout::from_scan(scan, shift, caps, run.lesson.ru) };
        let Some(c) = c else { return };
        let now = run.start.elapsed().as_millis() as u64;
        let outcome = run.session.press(c, now);
        run.wrong = (outcome == Outcome::Wrong).then_some(scan);
        if outcome == Outcome::Done {
            let (index, lesson, stats) = (run.index, run.lesson, run.session.stats(now));
            let mut only = Progress::default();
            only.record(lesson.id, stats);
            let before = self.progress.best(lesson.id);
            let record = self.progress.record(lesson.id, stats);
            self.save_progress();
            let stars = only.stars(lesson.id);
            self.stage = Stage::Done(Summary { index, lesson, stats, stars, record, before, at: Instant::now() });
            self.fx.push(Effect::Raw(false));
            let next = if index + 1 < trainer::lessons(lesson.ru).len() { Action::Lesson(index + 1) } else { Action::Again };
            self.set_focus(next);
            // Enter сработает сразу, пусть будет видно, на чём он сработает
            self.keys_used = true;
        }
        self.kick((Action::Key(scan), 1), 1.0);
    }

    pub fn settling(&self) -> bool {
        matches!(&self.stage, Stage::Done(s) if s.at.elapsed().as_millis() < 700)
    }

    pub fn trainer(&mut self, col: Rect) -> f32 {
        if matches!(self.stage, Stage::Done(_)) { self.result(col) } else { self.lessons(col) }
    }

    // ---- Список ----

    fn lessons(&mut self, col: Rect) -> f32 {
        let t = self.theme;
        self.title("Тренажёр", "Набирайте текст на экране, не глядя на клавиатуру.", col);
        self.languages(col);

        let next = self.next_lesson();
        let list = trainer::lessons(self.ru);
        let gap = 20.0;
        let (w, h, step) = ((col.w - gap) / 2.0, 50.0, 53.0);
        let rows = list.len().div_ceil(2);
        let top = col.y + 92.0;
        for c in 0..2 {
            let x = col.x - 12.0 + c as f32 * (w + gap + 12.0);
            self.card(rect(x, top - 4.0, w + 12.0, rows as f32 * step + 5.0));
        }
        for (i, lesson) in list.iter().enumerate() {
            let r = rect(col.x - 12.0 + (i / rows) as f32 * (w + gap + 12.0) + 4.0, top + (i % rows) as f32 * step, w + 4.0, h);
            let look = self.hit(Action::Lesson(i), r, 9.0, 1 + 4);
            let base = if i == next { mix(t.card, t.side, 0.6) } else { t.card };
            self.g.fill(r, 9.0, mix(base, t.ink, look.hover * 0.05 + look.press * 0.04));
            let text = rect(r.x + 12.0, r.y, r.w - 90.0, h);
            let about = match self.progress.best(lesson.id) {
                Some(b) => format!("{}, точность {} %", speed(&b), b.accuracy),
                None if i == next => if i == 0 { "Начните отсюда" } else { "Следующий урок" }.into(),
                None => String::new(),
            };
            let name = style(14.0, t.ink);
            let name = if i == next { name.semi() } else { name };
            if about.is_empty() {
                self.g.text(lesson.title, text, name);
            } else {
                self.g.text(lesson.title, rect(text.x, r.y + 5.0, text.w, 21.0), name);
                self.g.text(&about, rect(text.x, r.y + 25.0, text.w, 18.0), style(12.0, t.muted));
            }
            let stars = self.progress.stars(lesson.id);
            for s in 0..3 {
                let at = (r.right() - 58.0 + s as f32 * 20.0, r.y + h / 2.0);
                self.g.star(at, 7.0, if s < stars { t.ink } else { t.line });
            }
            // новые клавиши урока; знаков препинания слишком много, они и так в названии
            let n = lesson.keys.chars().count();
            if n <= 4 {
                for (k, c) in lesson.keys.chars().enumerate() {
                    let cap = rect(r.right() - 84.0 - (n - k) as f32 * 32.0, r.y + (h - 30.0) / 2.0, 29.0, 30.0);
                    let top = self.g.cap(cap, 0.0, t.key, t.key_side);
                    let ink = if lesson.ru { t.cyrillic } else { t.latin };
                    self.g.text(&c.to_uppercase().collect::<String>(), top, style(14.0, ink).semi().center());
                }
            }
        }
        top + rows as f32 * step
    }

    fn languages(&mut self, col: Rect) {
        let t = self.theme;
        let names = [(true, "Русский"), (false, "Английский")];
        let width = |app: &Self, name| app.button_width(name) - 12.0;
        let mut x = col.right() - names.iter().map(|n| width(self, n.1) + 8.0).sum::<f32>() + 8.0;
        for (ru, name) in names {
            let w = width(self, name);
            let r = rect(x, col.y + 14.0, w, 38.0);
            let action = Action::Lang(ru);
            let look = self.hit(action, r, 7.0, 0);
            let on = self.anim((action, 2), f32::from(self.ru == ru), 22.0);
            let face = mix(mix(t.key, t.latin, look.hover * 0.08), t.main, on);
            let top = self.g.cap(r, look.press.max(on), face, mix(t.key_side, t.main_side, on));
            self.g.text(name, top, style(14.0, mix(t.latin, t.on_main, on)).semi().center());
            x += w + 8.0;
        }
    }

    // ---- Упражнение ----

    pub fn exercise(&mut self) {
        // на время кадра забираем упражнение: рисованию нужен весь App
        let Stage::Run(run) = std::mem::replace(&mut self.stage, Stage::List) else { return };
        self.exercise_view(&run);
        self.stage = Stage::Run(run);
    }

    fn exercise_view(&mut self, run: &Run) {
        let t = self.theme;
        let (width, height) = self.size;
        let unit = ((width - 96.0) / UNITS).min((height - CAPTION - 290.0) / 5.0).clamp(30.0, 74.0).floor();
        let board = rect((width - unit * UNITS) / 2.0, height - unit * 5.0 - 28.0, unit * UNITS, unit * 5.0);
        let stats = run.session.stats(run.start.elapsed().as_millis() as u64);

        // верхняя строка
        let r = rect(board.x, CAPTION + 6.0, 156.0, 36.0);
        let look = self.hit(Action::Leave, r, 7.0, 0);
        self.g.fill(r.grow(3.0), 8.0, alpha(t.ink, look.hover * 0.06));
        self.small_key("Esc", rect(r.x + 2.0, r.y + 4.0, 42.0, 28.0), look.press);
        self.g.text("Закончить", rect(r.x + 54.0, r.y, 100.0, r.h), style(14.0, t.ink));
        self.g.text(run.lesson.title, rect(board.x + 240.0, r.y, board.w - 480.0, r.h), style(15.0, t.muted).center());
        let live = if stats.cpm == 0 { "Начинайте".into() } else { format!("{}   {} %", speed(&stats), stats.accuracy) };
        self.g.text(&live, rect(board.right() - 230.0, r.y, 230.0, r.h), style(15.0, t.ink).semi().right());

        let text = run.session.text();
        let pos = run.session.pos();
        let bar = rect(board.x, r.bottom() + 12.0, board.w, 3.0);
        self.g.fill(bar, 1.5, alpha(t.line, 0.7));
        let done = self.anim((Action::Key(0), 3), pos as f32 / text.len().max(1) as f32, 14.0);
        self.g.fill(rect(bar.x, bar.y, (bar.w * done).max(3.0), 3.0), 1.5, t.ink);

        // текст: три строки, текущая - вторая
        let hint = run.session.expected().and_then(|c| trainer::key_for(c, run.lesson.ru));
        let hue = hint.map_or(t.ink, |h| if h.finger == 4 { t.ink } else { t.finger(h.finger) });
        let area = rect(board.x, bar.bottom() + 18.0, board.w, board.y - bar.bottom() - 62.0);
        let line = (area.h / 3.0).min(58.0);
        self.passage(run, rect(area.x, area.y + (area.h - line * 3.0) / 2.0, area.w, line * 3.0), line, hue);

        if let Some(h) = hint {
            let name = FINGERS[h.finger.min(8) as usize];
            let shift = if !h.shift {
                ""
            } else if h.finger < 4 {
                " и правый Shift"
            } else {
                " и левый Shift"
            };
            let label = format!("{name}{shift}");
            let s = style(14.0, t.ink);
            let w = self.g.measure(&label, &s, 1e4).0;
            let (cx, y) = (board.center().0, board.y - 26.0);
            self.g.dot((cx - w / 2.0 - 8.0, y), 5.0, hue);
            self.g.text(&label, rect(cx - w / 2.0 + 6.0, y - 11.0, w + 4.0, 22.0), s);
        }
        self.board(board, unit, run.lesson.ru, hint, run.wrong);
    }

    fn passage(&mut self, run: &Run, area: Rect, line: f32, hue: crate::ui::draw::Color) {
        let t = self.theme;
        let text = run.session.text();
        let pos = run.session.pos();
        let string: String = text.iter().collect();
        let base = style((line * 0.6).min(34.0), t.ink).wrap();
        let Ok(l) = self.g.layout(&string, &base, area.w, 1e5) else { return };
        Gfx::spacing(&l, line);
        let places = Gfx::places(&l);
        let at = |i: usize| places.get(i).copied().unwrap_or_default();
        let (row, x, w) = at(pos);
        let last = at(text.len().saturating_sub(1)).0;
        // текущая строка - средняя, а короткий текст целиком стоит по центру
        let target = if last < 3 { last as f32 / 2.0 - 1.0 } else { row.saturating_sub(1).min(last - 2) as f32 };
        let y = area.y - line * self.anim((Action::Key(0), 4), target, 12.0);

        self.g.clip(rect(area.x - 8.0, area.y, area.w + 16.0, area.h));
        self.g.tint(&l, 0, pos, mix(t.page, t.muted, 0.75));
        for i in (0..pos).filter(|&i| run.session.failed(i)) {
            self.g.tint(&l, i, 1, t.error);
            if text[i] == ' ' {
                let (row, x, w) = at(i);
                self.g.fill(rect(area.x + x + 1.0, y + (row as f32 + 0.8) * line, w - 2.0, 2.0), 1.0, t.error);
            }
        }
        // текущий символ - клавиша цвета нужного пальца, после ошибки красная
        let tall = line * 0.84;
        let r = rect(area.x + x - 2.0, y + (row as f32 + 0.5) * line - tall / 2.0 + 1.0, w + 4.0, tall);
        let failed = run.wrong.is_some();
        self.g.fill(r, 6.0, if failed { t.error } else { hue });
        self.g.tint(&l, pos, 1, if t.dark { t.on_finger } else { t.page });
        self.g.draw_layout(&l, area.x, y, base.color);
        self.g.unclip();
    }

    fn board(&mut self, area: Rect, unit: f32, ru: bool, hint: Option<trainer::KeyHint>, wrong: Option<u32>) {
        let t = self.theme;
        self.g.fill(area.grow(10.0), 14.0, t.slab);
        for (n, row) in ROWS.iter().enumerate() {
            let mut x = area.x;
            for &(scan, w, name) in *row {
                let r = rect(x + 1.5, area.y + n as f32 * unit + 1.5, w * unit - 3.0, unit - 3.0);
                x += w * unit;
                self.board_key(r, scan, name, ru, hint, wrong);
            }
        }
    }

    fn board_key(&mut self, r: Rect, scan: u32, name: &str, ru: bool, hint: Option<trainer::KeyHint>, wrong: Option<u32>) {
        let t = self.theme;
        let finger = match scan {
            SPACE => Some(4),
            LSHIFT => Some(0),
            RSHIFT => Some(8),
            _ => trainer::finger(scan),
        };
        // Shift жмёт рука, свободная от самой буквы
        let shift = hint.filter(|h| h.shift).map(|h| if h.finger < 4 { RSHIFT } else { LSHIFT });
        let next = hint.is_some_and(|h| h.scan == scan) || shift == Some(scan);
        let hue = match finger {
            Some(4) | None => t.latin,
            Some(f) => t.finger(f),
        };
        let quiet = if scan == SPACE {
            t.key
        } else if name.is_empty() {
            mix(t.key, hue, if t.dark { 0.24 } else { 0.17 })
        } else {
            mix(t.key, t.slab, 0.22)
        };
        let lit = self.anim((Action::Key(scan), 2), f32::from(next), 30.0);
        let press = self.anim((Action::Key(scan), 1), 0.0, 14.0);
        let mut face = mix(quiet, if scan == SPACE { t.main } else { hue }, lit);
        let mut side = mix(mix(quiet, t.slab, 0.35), mix(hue, t.slab, 0.45), lit);
        let mut ink = mix(t.latin, t.on_finger, lit);
        if wrong == Some(scan) {
            (face, side, ink) = (t.error, mix(t.error, t.slab, 0.45), t.on_finger);
        }
        let top = self.g.cap(r, press, face, side);
        let k = r.h / 52.0;
        if !name.is_empty() {
            let c = mix(face, ink, 0.75);
            self.g.text(name, rect(top.x + 9.0 * k, top.y, top.w - 12.0 * k, top.h), style(12.0 * k, c));
            return;
        }
        let get = |ru| layout::from_scan(scan, false, false, ru);
        let (Some(en), Some(rus)) = (get(false), get(true)) else { return };
        let up = |c: char| c.to_uppercase().collect::<String>();
        let area = |dy: f32| rect(top.x + 7.0 * k, top.y + dy, top.w - 14.0 * k, 24.0 * k);
        let (strong, weak) = (style(17.0 * k, ink).semi(), style(12.5 * k, mix(face, ink, 0.62)));
        if en == rus {
            self.g.text(&up(en), rect(top.x, top.y, top.w, top.h), strong.center());
            return;
        }
        let (a, b) = if ru { (weak, strong) } else { (strong, weak) };
        self.g.text(&up(en), area(1.0 * k), a);
        self.g.text(&up(rus), area(top.h - 27.0 * k), b.right());
        // выступы на А и О: по ним находят место указательные пальцы
        if matches!(scan, 0x21 | 0x24) {
            self.g.fill(rect(top.center().0 - 5.0 * k, top.bottom() - 3.5, 10.0 * k, 2.0), 1.0, mix(face, ink, 0.4));
        }
    }

    // ---- Результат ----

    fn result(&mut self, col: Rect) -> f32 {
        let t = self.theme;
        let Stage::Done(s) = &self.stage else { return col.y };
        let (index, lesson, stats, stars, before) = (s.index, s.lesson, s.stats, s.stars, s.before);
        let head = if s.record && before.is_some() { "Новый рекорд" } else { "Урок пройден" };
        self.title(head, lesson.title, col);
        for i in 0..3 {
            self.g.star((col.x + 24.0 + i as f32 * 58.0, col.y + 128.0), 22.0, if i < stars { t.ink } else { t.line });
        }
        let y = col.y + 178.0;
        let big = plural(stats.cpm, "знак", "знака", "знаков") + " в минуту";
        self.g.text(&big, rect(col.x, y, col.w, 60.0), style(44.0, t.ink).semi());
        let errors = match stats.errors {
            0 => "без ошибок".into(),
            n => plural(n, "ошибка", "ошибки", "ошибок"),
        };
        let time = match (stats.seconds / 60, stats.seconds % 60) {
            (0, s) => format!("{s} с"),
            (m, s) => format!("{m} мин {s} с"),
        };
        let line = format!("Точность {} %, {errors}, время {time}", stats.accuracy);
        self.g.text(&line, rect(col.x, y + 62.0, col.w, 26.0), style(17.0, t.ink));
        let note = match (stars, before) {
            (0 | 1, _) => "Не торопитесь: сначала точность, скорость придёт сама.".to_string(),
            (_, Some(b)) => format!("Прошлый лучший результат: {}, точность {} %.", speed(&b), b.accuracy),
            _ => "Чтобы получить больше звёзд, печатайте быстрее и точнее.".into(),
        };
        let note = if stars == 3 && before.is_none() {
            "Отличный результат, можно идти дальше.".into()
        } else {
            note
        };
        self.g.text(&note, rect(col.x, y + 92.0, col.w, 22.0), style(14.0, t.muted));

        let (mut x, y) = (col.x, y + 142.0);
        let more = index + 1 < trainer::lessons(lesson.ru).len();
        if more {
            let w = self.button_width("Следующий урок");
            self.button("Следующий урок", rect(x, y, w, 44.0), Action::Lesson(index + 1), true);
            x += w + 12.0;
        }
        let w = self.button_width("Ещё раз");
        self.button("Ещё раз", rect(x, y, w, 44.0), Action::Again, !more);
        self.link("Все уроки", x + w + 24.0, y + 10.0, Action::Leave);
        y + 44.0
    }
}
