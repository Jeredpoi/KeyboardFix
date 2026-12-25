//! Состояние окна и общие элементы. Каждый кадр раскладывается и рисуется заново,
//! попутно собирая список того, на что можно нажать.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use keyboardfix::config::Config;
use keyboardfix::learn::Learned;
use keyboardfix::trainer::Progress;

use super::draw::{Color, Gfx, Rect, rect, style};
use super::pages::home::Strip;
use super::pages::trainer::Stage;
use super::pages::updates::{News, State};
use super::theme::{Theme, alpha, mix};

pub const SIDE: f32 = 212.0;
pub const CAPTION: f32 = 40.0;
/// Ширина кнопки в заголовке.
const CAPTION_BUTTON: f32 = 46.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    Trainer,
    Programs,
    Memory,
    Updates,
}

pub const PAGES: [(Page, &str); 5] = [
    (Page::Home, "Главная"),
    (Page::Trainer, "Тренажёр"),
    (Page::Programs, "Программы"),
    (Page::Memory, "Память"),
    (Page::Updates, "Обновления"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Try,
    Exclude,
    Messengers,
}

pub const FIELDS: [Field; 3] = [Field::Try, Field::Exclude, Field::Messengers];

/// Что происходит по нажатию; заодно имя элемента.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Minimize,
    Zoom,
    Close,
    Go(Page),
    /// Ключ из Config::flags.
    Flag(&'static str),
    Autostart,
    Edit(Field),
    Add(Field),
    Remove(Field, usize),
    Undo,
    /// Забыть слово: `true` - из списка "не трогать".
    Forget(bool, usize),
    ForgetAll,
    Recall,
    Lang(bool),
    Lesson(usize),
    Again,
    Leave,
    Check,
    Install,
    Web,
    Scroll,
    /// Не нажимается: имя для анимации клавиши.
    Key(u32),
}

/// То, что шлёт сообщения синхронно: выполняется, когда состояние уже отпущено.
pub enum Effect {
    /// Фокус в поле или (None) в само окно.
    Focus(Option<Field>),
    /// Забрать текст поля и добавить программу.
    Add(Field),
    Raw(bool),
    Web,
    Reload,
    /// Выученное изменили здесь.
    Learned,
    Restart,
    Minimize,
    Zoom,
    Close,
}

pub struct Item {
    pub action: Action,
    pub rect: Rect,
    clip: Rect,
    radius: f32,
    ring: Color,
    /// Внутри группы ходят стрелками, Tab её перепрыгивает.
    pub group: u8,
}

/// Состояние элемента для рисования, 0-1.
#[derive(Clone, Copy)]
pub struct Look {
    pub hover: f32,
    pub press: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct EditSpot {
    pub rect: Rect,
    pub back: Color,
    pub ink: Color,
    pub hint: Color,
}

pub struct App {
    pub g: Gfx,
    pub theme: Theme,
    pub cfg: Config,
    pub path: PathBuf,
    pub autostart: bool,
    pub page: Page,
    pub size: (f32, f32),
    pub zoomed: bool,
    pub active: bool,

    pub items: Vec<Item>,
    pub edits: [Option<EditSpot>; 3],
    clip: Rect,
    pub hover: Option<Action>,
    pub down: Option<Action>,
    pub focus: Option<Action>,
    /// Рамка фокуса видна только после клавиатуры.
    pub keys_used: bool,
    pub scroll: f32,
    pub content: f32,
    /// Мышь и прокрутка в момент, когда взялись за ползунок.
    pub grab: (f32, f32),
    pub fx: Vec<Effect>,

    anims: HashMap<(Action, u8), f32>,
    pub animate: bool,
    pub moving: bool,
    last: Instant,
    born: Instant,
    dt: f32,

    pub strip: Strip,
    pub ru: bool,
    pub stage: Stage,
    pub progress: Progress,
    pub learned: Learned,
    /// Что было до последнего "забыть".
    pub forgotten: Option<Learned>,
    pub removed: Option<(Field, usize, String)>,
    pub complaint: Option<Field>,
    pub update: State,
    pub news: Receiver<News>,
    pub hwnd: isize,
}

impl App {
    pub fn new(g: Gfx, path: PathBuf, hwnd: isize) -> Self {
        let progress = std::fs::read_to_string(progress_path(&path)).map(|t| Progress::parse(&t)).unwrap_or_default();
        Self {
            g,
            theme: Theme::system(),
            cfg: load(&path),
            learned: Learned::load(&path),
            forgotten: None,
            path,
            autostart: keyboardfix::autostart::enabled(),
            page: Page::Home,
            size: (0.0, 0.0),
            zoomed: false,
            active: true,
            items: Vec::new(),
            edits: [None; 3],
            clip: Rect::default(),
            hover: None,
            down: None,
            focus: Some(Action::Edit(Field::Try)),
            keys_used: false,
            scroll: 0.0,
            content: 0.0,
            grab: (0.0, 0.0),
            fx: Vec::new(),
            anims: HashMap::new(),
            animate: true,
            moving: false,
            last: Instant::now(),
            born: Instant::now(),
            dt: 0.0,
            strip: Strip::default(),
            ru: true,
            stage: Stage::List,
            progress,
            removed: None,
            complaint: None,
            update: State::Idle,
            news: std::sync::mpsc::channel().1,
            hwnd,
        }
    }

    pub fn reload(&mut self) {
        self.cfg = load(&self.path);
        self.learned = Learned::load(&self.path);
        self.autostart = keyboardfix::autostart::enabled();
    }

    pub fn save(&mut self) {
        write(&self.path, &self.cfg.render());
        self.fx.push(Effect::Reload);
    }

    pub fn save_progress(&self) {
        write(&progress_path(&self.path), &self.progress.render());
    }

    /// Упражнение занимает всё окно и забирает клавиатуру.
    pub fn exercising(&self) -> bool {
        self.page == Page::Trainer && matches!(self.stage, Stage::Run(_))
    }

    pub fn go(&mut self, page: Page) {
        if self.exercising() {
            self.leave();
        }
        if self.page == page {
            return;
        }
        self.page = page;
        self.scroll = 0.0;
        self.removed = None;
        self.forgotten = None;
        self.complaint = None;
        self.anims.retain(|(a, _), _| matches!(a, Action::Go(_)));
        if page == Page::Trainer {
            self.stage = Stage::List;
        }
        let start = if page == Page::Home { Action::Edit(Field::Try) } else { Action::Go(page) };
        self.set_focus(start);
    }

    pub fn set_focus(&mut self, action: Action) {
        self.focus = Some(action);
        self.fx.push(Effect::Focus(match action {
            Action::Edit(f) => Some(f),
            _ => None,
        }));
    }

    // ---- Анимация ----

    /// Плавно ведёт значение к цели; новое сразу встаёт на место.
    pub fn anim(&mut self, key: (Action, u8), target: f32, speed: f32) -> f32 {
        let v = self.anims.entry(key).or_insert(target);
        if !self.animate {
            *v = target;
        } else if *v != target {
            *v += (target - *v) * (1.0 - (-self.dt * speed).exp());
            if (target - *v).abs() < 0.004 * target.abs().max(1.0) {
                *v = target;
            } else {
                self.moving = true;
            }
        }
        *v
    }

    /// Секунды с открытия окна: для непрерывного движения.
    pub fn clock(&self) -> f32 {
        self.born.elapsed().as_secs_f32()
    }

    pub fn kick(&mut self, key: (Action, u8), value: f32) {
        self.anims.insert(key, value);
    }

    // ---- Кадр ----

    pub fn paint(&mut self) {
        let now = Instant::now();
        self.dt = if self.moving { (now - self.last).as_secs_f32().min(0.05) } else { 0.016 };
        self.last = now;
        self.moving = false;
        self.items.clear();
        self.edits = [None; 3];
        self.clip = rect(0.0, 0.0, self.size.0, self.size.1);
        self.content = 0.0;

        self.g.clear(self.theme.page);
        if self.exercising() {
            self.exercise();
        } else {
            self.sidebar();
            let view = rect(SIDE, CAPTION, self.size.0 - SIDE, self.size.1 - CAPTION);
            self.g.clip(view);
            self.clip = view;
            let w = (view.w - 88.0).min(900.0);
            let col = rect(view.x + (view.w - w) / 2.0, view.y - self.scroll, w, view.h);
            let bottom = match self.page {
                Page::Home => self.home(col),
                Page::Trainer => self.trainer(col),
                Page::Programs => self.programs(col),
                Page::Memory => self.memory(col),
                Page::Updates => self.updates(col),
            };
            self.content = bottom - col.y + 28.0;
            self.g.unclip();
            self.scrollbar(view);
            self.clip = rect(0.0, 0.0, self.size.0, self.size.1);
        }
        self.caption();
        self.focus_ring();
    }

    pub fn max_scroll(&self) -> f32 {
        (self.content - (self.size.1 - CAPTION)).max(0.0)
    }

    fn scrollbar(&mut self, view: Rect) {
        let max = self.max_scroll();
        if max <= 0.0 {
            return;
        }
        let thumb = (view.h * view.h / self.content).max(40.0);
        let y = view.y + (view.h - thumb) * (self.scroll / max).min(1.0);
        let r = rect(view.right() - 14.0, y, 14.0, thumb);
        let look = self.hit(Action::Scroll, r, 0.0, 0);
        let wide = 4.0 + 4.0 * look.hover.max(look.press);
        let bar = rect(view.right() - 4.0 - wide, y + 4.0, wide, thumb - 8.0);
        self.g.fill(bar, wide / 2.0, mix(self.theme.line, self.theme.muted, look.hover));
    }

    /// Прокрутка по высоте ползунка: `y` - где сейчас мышь.
    pub fn drag_scroll(&mut self, y: f32) {
        let view = self.size.1 - CAPTION;
        let track = view - (view * view / self.content).max(40.0);
        self.scroll = self.grab.1 + (y - self.grab.0) * self.max_scroll() / track.max(1.0);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    fn sidebar(&mut self) {
        let t = self.theme;
        self.g.fill(rect(0.0, 0.0, SIDE, self.size.1), 0.0, t.side);
        self.g.text("KeyboardFix", rect(24.0, 14.0, SIDE - 40.0, 28.0), style(15.0, t.ink).semi());
        for (i, (page, name)) in PAGES.into_iter().enumerate() {
            let r = rect(12.0, 60.0 + i as f32 * 46.0, SIDE - 24.0, 42.0);
            let here = self.page == page;
            let look = self.hit(Action::Go(page), r, 8.0, 1);
            let on = self.anim((Action::Go(page), 9), f32::from(here), 22.0);
            self.g.fill(r, 8.0, mix(alpha(t.ink, look.hover * 0.06), t.page, on));
            self.small_key(&format!("F{}", i + 1), rect(r.x + 8.0, r.y + 7.0, 34.0, 28.0), look.press.max(on));
            let s = style(14.0, if here { t.ink } else { mix(t.muted, t.ink, 0.45) });
            self.g.text(name, rect(r.x + 54.0, r.y, r.w - 58.0, r.h), if here { s.semi() } else { s });
        }
        let y = self.size.1 - 62.0;
        self.small_key("Pause", rect(20.0, y + 4.0, 54.0, 30.0), 0.0);
        self.g.text("отменяет исправление", rect(86.0, y + 1.0, SIDE - 98.0, 40.0), style(12.0, t.muted).wrap());
    }

    pub fn small_key(&self, label: &str, r: Rect, press: f32) {
        let t = &self.theme;
        let top = self.g.cap(r, press, t.key, t.key_side);
        self.g.text(label, top, style(12.0, t.latin).center());
    }

    fn caption(&mut self) {
        let t = self.theme;
        let ink = if self.active { t.ink } else { t.muted };
        for (i, action) in [Action::Close, Action::Zoom, Action::Minimize].into_iter().enumerate() {
            let r = rect(self.size.0 - CAPTION_BUTTON * (i + 1) as f32, 0.0, CAPTION_BUTTON, 32.0);
            let look = self.look(action);
            let close = i == 0;
            let back = if close { super::theme::hex(0xC42B1C) } else { alpha(t.ink, 0.09) };
            self.g.fill(r, 0.0, alpha(back, look.hover.max(look.press)));
            let c = if close { mix(ink, super::theme::hex(0xFFFFFF), look.hover) } else { ink };
            let (x, y) = r.center();
            let (x, y) = (x.round() + 0.5, y.round() + 0.5);
            match action {
                Action::Close => {
                    self.g.line((x - 4.5, y - 4.5), (x + 4.5, y + 4.5), c, 1.0);
                    self.g.line((x + 4.5, y - 4.5), (x - 4.5, y + 4.5), c, 1.0);
                }
                Action::Zoom if self.zoomed => {
                    self.g.stroke(rect(x - 5.0, y - 3.0, 8.0, 8.0), 1.5, c, 1.0);
                    self.g.line((x - 2.5, y - 5.0), (x + 4.5, y - 5.0), c, 1.0);
                    self.g.line((x + 5.0, y - 4.5), (x + 5.0, y + 2.5), c, 1.0);
                }
                Action::Zoom => self.g.stroke(rect(x - 5.0, y - 5.0, 10.0, 10.0), 1.5, c, 1.0),
                _ => self.g.line((x - 5.0, y), (x + 5.0, y), c, 1.0),
            }
        }
    }

    /// Кнопка заголовка под точкой: ими ведает неклиентская часть окна.
    pub fn caption_at(&self, x: f32, y: f32) -> Option<Action> {
        let i = ((self.size.0 - x) / CAPTION_BUTTON).floor();
        (y < 32.0).then_some(())?;
        [Action::Close, Action::Zoom, Action::Minimize].get(i as usize).copied()
    }

    fn focus_ring(&mut self) {
        if !self.keys_used || !self.active {
            return;
        }
        if let Some(i) = self.items.iter().find(|i| Some(i.action) == self.focus) {
            self.g.clip(i.clip);
            self.g.stroke(i.rect.grow(4.0), i.radius + 4.0, i.ring, 2.0);
            self.g.unclip();
        }
    }

    // ---- Элементы ----

    fn look(&mut self, action: Action) -> Look {
        let over = self.hover == Some(action);
        let hover = self.anim((action, 0), f32::from(over && self.down.is_none_or(|d| d == action)), 24.0);
        let press = self.anim((action, 1), f32::from(self.down == Some(action) && over), 40.0);
        Look { hover, press }
    }

    /// Делает прямоугольник нажимаемым и доступным с клавиатуры.
    pub fn hit(&mut self, action: Action, r: Rect, radius: f32, group: u8) -> Look {
        self.items.push(Item { action, rect: r, clip: self.clip, radius, ring: self.theme.ink, group });
        self.look(action)
    }

    /// То же на тёмном корпусе: рамка фокуса светлая.
    pub fn hit_on_slab(&mut self, action: Action, r: Rect, radius: f32) -> Look {
        let look = self.hit(action, r, radius, 0);
        self.items.last_mut().expect("только что добавлен").ring = super::theme::hex(0xFFFFFF);
        look
    }

    /// Кнопка-клавиша. `main` - главное действие экрана.
    pub fn button(&mut self, label: &str, r: Rect, action: Action, main: bool) {
        let t = self.theme;
        let look = self.hit(action, r, 7.0, 0);
        let (face, side, ink) = if main { (t.main, t.main_side, t.on_main) } else { (t.key, t.key_side, t.latin) };
        let top = self.g.cap(r, look.press, mix(face, ink, look.hover * 0.08), side);
        self.g.text(label, top, style(14.0, ink).semi().center());
    }

    pub fn button_width(&self, label: &str) -> f32 {
        self.g.measure(label, &style(14.0, self.theme.ink).semi(), 1e4).0 + 44.0
    }

    pub fn link(&mut self, label: &str, x: f32, y: f32, action: Action) -> f32 {
        let s = style(13.5, self.theme.ink);
        let w = self.g.measure(label, &s, 1e4).0 + 2.0;
        let look = self.hit(action, rect(x, y, w, 22.0), 3.0, 0);
        self.g.text(label, rect(x, y, w, 22.0), s);
        let c = mix(alpha(self.theme.ink, 0.35), self.theme.ink, look.hover);
        self.g.line((x, y + 20.5), (x + w - 2.0, y + 20.5), c, 1.0);
        w
    }

    /// Карточка: светлее страницы, с тонкой кромкой.
    pub fn card(&self, r: Rect) {
        let t = &self.theme;
        self.g.fill(rect(r.x, r.y + 1.5, r.w, r.h), 12.0, alpha(t.slab, 0.06));
        self.g.fill(r, 12.0, t.card);
        self.g.stroke(r, 12.0, alpha(t.line, 0.6), 1.0);
    }

    /// Карточка с переключателями под общим заголовком. Возвращает нижний край.
    pub fn switches(&mut self, title: &str, rows: &[(&str, &str, bool, Action)], x: f32, y: f32, w: f32) -> f32 {
        const ROW: f32 = 52.0;
        self.heading(title, x + 12.0, y);
        let r = rect(x, y + 32.0, w, ROW * rows.len() as f32);
        self.card(r);
        for (i, &(title, about, on, action)) in rows.iter().enumerate() {
            let row = rect(x + 16.0, r.y + ROW * i as f32, w - 32.0, ROW);
            if i > 0 {
                self.g.fill(rect(row.x, row.y, row.w, 1.0), 0.0, alpha(self.theme.line, 0.45));
            }
            self.toggle(title, about, on, row, action);
        }
        r.bottom()
    }

    /// Строка с переключателем.
    pub fn toggle(&mut self, title: &str, about: &str, on: bool, r: Rect, action: Action) {
        let t = self.theme;
        // рамка фокуса ложится ровно по подсветке
        let back = rect(r.x - 12.0, r.y + 4.0, r.w + 24.0, r.h - 8.0);
        let look = self.hit(action, back.grow(-4.0), 4.0, 0);
        self.g.fill(back, 8.0, alpha(t.ink, look.hover * 0.045));
        let v = self.anim((action, 2), f32::from(on), 20.0);
        let text = r.w - 56.0;
        self.g.text(title, rect(r.x, r.y + 6.0, text, 21.0), style(14.5, t.ink));
        self.g.text(about, rect(r.x, r.y + 27.0, text, 18.0), style(12.5, t.muted));
        let track = rect(r.right() - 42.0, r.y + (r.h - 22.0) / 2.0, 42.0, 22.0);
        self.g.fill(track, 11.0, alpha(t.ink, v));
        self.g.stroke(track, 10.0, alpha(t.muted, 1.0 - v), 1.5);
        let x = track.x + 11.0 + 20.0 * v;
        self.g.dot((x, track.y + 11.0), 6.0 + 2.0 * v + look.press, mix(t.muted, t.card, v));
    }

    pub fn heading(&self, text: &str, x: f32, y: f32) {
        self.g.text(text, rect(x, y, 600.0, 24.0), style(16.0, self.theme.ink).semi());
    }

    pub fn title(&self, text: &str, about: &str, col: Rect) {
        self.g.text(text, rect(col.x, col.y + 8.0, col.w, 40.0), style(30.0, self.theme.ink).semi());
        self.g.text(about, rect(col.x, col.y + 50.0, col.w, 22.0), style(14.0, self.theme.muted));
    }

    /// Поле ввода: рамку рисуем сами, внутри лежит настоящий EDIT.
    pub fn field(&mut self, field: Field, r: Rect, size: f32) {
        let t = self.theme;
        self.hit(Action::Edit(field), r, 7.0, 0);
        let focused = self.focus == Some(Action::Edit(field)) && self.active;
        self.g.fill(r, 7.0, t.key);
        self.g.stroke(r, 7.0, if focused { t.ink } else { t.line }, if focused { 1.5 } else { 1.0 });
        self.edit_at(field, r, size, 12.0);
    }

    pub fn edit_at(&mut self, field: Field, r: Rect, size: f32, pad: f32) {
        let t = self.theme;
        let h = (size * 1.4).ceil();
        let inner = rect(r.x + pad, r.y + (r.h - h) / 2.0, r.w - pad * 2.0, h);
        let c = self.clip;
        // EDIT не умеет обрезаться прокруткой: показываем только целиком видимый
        if inner.y >= c.y && inner.bottom() <= c.bottom() {
            let hint = mix(t.key, t.muted, if t.dark { 0.9 } else { 0.95 });
            self.edits[field as usize] = Some(EditSpot { rect: inner, back: t.key, ink: t.latin, hint });
        }
    }

    // ---- Мышь и клавиатура ----

    pub fn item_at(&self, x: f32, y: f32) -> Option<&Item> {
        self.items.iter().rev().find(|i| i.rect.contains(x, y) && i.clip.contains(x, y))
    }

    /// Tab: следующий элемент, группа считается одним.
    pub fn tab(&mut self, back: bool) {
        let list: Vec<_> = self.items.iter().filter(|i| i.action != Action::Scroll).map(|i| (i.action, i.group)).collect();
        if list.is_empty() {
            return;
        }
        let n = list.len();
        let now = list.iter().position(|i| Some(i.0) == self.focus);
        let group = now.map_or(0, |i| list[i].1);
        let step = |i: usize| if back { (i + n - 1) % n } else { (i + 1) % n };
        let mut i = now.map_or(if back { n - 1 } else { 0 }, step);
        for _ in 0..n {
            if group == 0 || list[i].1 != group {
                break;
            }
            i = step(i);
        }
        // в группу входим через выбранный или первый элемент
        if list[i].1 != 0 {
            let same = |x: &&(Action, u8)| x.1 == list[i].1;
            let first = list.iter().filter(same).find(|x| x.0 == Action::Go(self.page));
            let target = first.or_else(|| list.iter().find(same)).map_or(list[i].0, |x| x.0);
            return self.focus_to(target);
        }
        self.focus_to(list[i].0);
    }

    pub fn arrow(&mut self, dx: f32, dy: f32) {
        let Some(from) = self.items.iter().find(|i| Some(i.action) == self.focus) else { return };
        let (x, y) = from.rect.center();
        let near = self
            .items
            .iter()
            .filter(|i| i.group == from.group && i.action != from.action && i.action != Action::Scroll)
            .filter_map(|i| {
                let (cx, cy) = i.rect.center();
                let along = (cx - x) * dx + (cy - y) * dy;
                let across = ((cx - x) * dy).abs() + ((cy - y) * dx).abs();
                (along > 4.0).then_some((along + across * 3.0, i.action))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, action)) = near {
            self.focus_to(action);
        }
    }

    fn focus_to(&mut self, action: Action) {
        self.keys_used = true;
        self.set_focus(action);
        if let Some(i) = self.items.iter().find(|i| i.action == action && i.clip.y >= CAPTION) {
            let (top, bottom) = (i.clip.y + 12.0, i.clip.bottom() - 12.0);
            if i.rect.y < top {
                self.scroll -= top - i.rect.y;
            } else if i.rect.bottom() > bottom {
                self.scroll += i.rect.bottom() - bottom;
            }
            self.scroll = self.scroll.clamp(0.0, self.max_scroll());
        }
    }

    pub fn act(&mut self, action: Action) {
        match action {
            Action::Minimize => self.fx.push(Effect::Minimize),
            Action::Zoom => self.fx.push(Effect::Zoom),
            Action::Close => self.fx.push(Effect::Close),
            Action::Go(page) => {
                let trainer = page == Page::Trainer && self.page == page;
                self.go(page);
                // повторный щелчок по «Тренажёр» с результата возвращает к урокам
                if trainer {
                    self.leave();
                }
                self.set_focus(Action::Go(page));
            }
            Action::Flag(name) => {
                for (key, value) in self.cfg.flags() {
                    if key == name {
                        *value = !*value;
                    }
                }
                self.save();
            }
            Action::Autostart => {
                keyboardfix::autostart::set(!self.autostart);
                self.autostart = keyboardfix::autostart::enabled();
            }
            Action::Edit(f) => self.fx.push(Effect::Focus(Some(f))),
            Action::Add(f) => self.fx.push(Effect::Add(f)),
            Action::Remove(f, i) => self.remove(f, i),
            Action::Undo => self.undo(),
            Action::Forget(keep, i) => self.forget(keep, i),
            Action::ForgetAll => self.forget_all(),
            Action::Recall => self.recall(),
            Action::Lang(ru) => {
                self.ru = ru;
                self.scroll = 0.0;
            }
            Action::Lesson(i) => self.start(i),
            Action::Again => self.again(),
            Action::Leave => self.leave(),
            Action::Check => self.check(),
            Action::Install => self.install(),
            Action::Web => self.fx.push(Effect::Web),
            Action::Scroll | Action::Key(_) => {}
        }
    }

    /// Подпись с точкой-индикатором нужного цвета.
    pub fn led(&self, at: (f32, f32), on: f32) {
        let t = &self.theme;
        self.g.dot(at, 9.0, alpha(t.led, 0.22 * on));
        self.g.dot(at, 5.5, mix(mix(t.key, t.muted, 0.5), t.led, on));
    }
}

fn load(path: &Path) -> Config {
    std::fs::read(path).map(|b| Config::parse(&String::from_utf8_lossy(&b))).unwrap_or_default()
}

fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, text);
}

fn progress_path(config: &Path) -> PathBuf {
    config.with_file_name("progress.ini")
}

/// «1 ошибка, 2 ошибки, 5 ошибок».
pub fn plural(n: u32, one: &str, few: &str, many: &str) -> String {
    let word = match (n % 100, n % 10) {
        (11..=14, _) => many,
        (_, 1) => one,
        (_, 2..=4) => few,
        _ => many,
    };
    format!("{n} {word}")
}
