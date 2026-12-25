//! Главная: клавиатура, где клавиша-выключатель стоит в одном ряду с буквами,
//! а длинная нижняя клавиша - живое поле для пробы.

use keyboardfix::layout;

use crate::ui::app::{Action, App, Field};
use crate::ui::draw::{Rect, rect, style};
use crate::ui::theme::{alpha, mix};

const CAPS: usize = 6;
const GAP: f32 = 8.0;
/// Сколько длится сценка при открытии окна.
const INTRO: f32 = 1.8;

/// Клавиши последнего слова в поле: видно, что нажаты те же, а язык другой.
#[derive(Default)]
pub struct Strip(Vec<Key>);

#[derive(Clone, Copy, PartialEq)]
struct Key {
    en: char,
    ru: char,
    /// В поле сейчас стоит кириллица.
    is_ru: bool,
}

fn key(c: char) -> Key {
    if matches!(c, 'а'..='я' | 'ё') {
        Key { en: layout::swap(c, true), ru: c, is_ru: true }
    } else {
        Key { en: c, ru: layout::swap(c, false), is_ru: false }
    }
}

/// Ключ из Config::flags, название, пояснение.
type Row = (&'static str, &'static str, &'static str);

const LAYOUT: [Row; 3] = [
    ("layout", "Исправлять раскладку", "ghbdtn превращается в «привет»"),
    ("live", "Исправлять на лету", "По первым буквам, не дожидаясь пробела"),
    ("double_shift", "Двойной Shift", "Переводит последнее слово, как Pause"),
];
const TEXT: [Row; 6] = [
    ("capitals", "Заглавные буквы", "В начале каждого предложения"),
    ("cap_after_click", "Заглавная после щелчка", "Во всех программах, не только в чатах"),
    ("commas", "Знаки препинания", "Запятые, тире, дефисы и концы фраз"),
    ("ask", "Вопросительный знак сам", "Когда вопрос готов и вы остановились"),
    ("double_space", "Точка двумя пробелами", "Или вопросительный знак в вопросе"),
    ("enter_end", "Точка перед отправкой", "По Enter в мессенджерах"),
];

impl App {
    /// Текст в поле для пробы изменился.
    pub fn tried(&mut self, text: &str) {
        let text = text.to_lowercase();
        if text.is_empty() {
            self.strip.0.clear();
            return;
        }
        // после пробела или знака остаётся прошлое слово
        let word: Vec<char> = text.chars().rev().take_while(|c| c.is_alphabetic()).take(CAPS).collect();
        if word.is_empty() {
            return;
        }
        let new: Vec<Key> = word.into_iter().rev().map(key).collect();
        if new.len() >= self.strip.0.len() {
            self.kick((Action::Key(new.len() as u32 - 1), 1), 1.0);
        }
        self.strip.0 = new;
    }

    pub fn home(&mut self, col: Rect) -> f32 {
        let slab = rect(col.x - 12.0, col.y + 8.0, col.w + 24.0, 208.0);
        self.keyboard(slab);

        let mut flags = self.cfg.clone();
        let flags = flags.flags().map(|(k, v)| (k, *v));
        let is_on = |k: &str| flags.iter().any(|f| f.0 == k && f.1);
        let rows = |list: &[Row]| list.iter().map(|&(k, a, b)| (a, b, is_on(k), Action::Flag(k))).collect::<Vec<_>>();
        let gap = 24.0;
        let w = (slab.w - gap) / 2.0;
        let top = slab.bottom() + 18.0;

        let y = self.switches("Раскладка", &rows(&LAYOUT), slab.x, top, w);
        let system = [
            ("Учиться на исправлениях", "Что запомнено, видно на странице «Память»", is_on("learn"), Action::Flag("learn")),
            ("Вместе с Windows", "Сразу после входа, значок в трее", self.autostart, Action::Autostart),
        ];
        let left = self.switches("Программа", &system, slab.x, y + 20.0, w);
        left.max(self.switches("Текст", &rows(&TEXT), slab.x + w + gap, top, w))
    }

    fn keyboard(&mut self, slab: Rect) {
        let t = self.theme;
        self.g.shade(slab, 16.0, mix(t.slab, t.key, 0.07), t.slab);
        let pad = 18.0;
        let (x, y, h) = (slab.x + pad, slab.y + pad, 92.0);
        let on = self.cfg.enabled;
        // в узком окне ужимаются буквы, а не выключатель
        let cap = ((slab.w - pad * 2.0 - 238.0) / CAPS as f32 - GAP).min(80.0);
        let sample: Vec<Key> = "ghbdtn".chars().map(|c| Key { is_ru: on, ..key(c) }).collect();
        let keys = if self.strip.0.is_empty() { sample } else { self.strip.0.clone() };
        let intro = self.animate && self.strip.0.is_empty() && self.clock() < INTRO;
        self.moving |= intro;
        for i in 0..CAPS {
            let r = rect(x + i as f32 * (cap + GAP), y, cap, h);
            let mut press = self.anim((Action::Key(i as u32), 1), 0.0, 9.0);
            let mut found = keys.get(i).copied();
            if intro {
                // при открытии слово набирается латиницей и само становится русским
                let since = self.clock() - 0.35 - i as f32 * 0.13;
                press = press.max((1.0 - (since / 0.09 - 1.0).abs()).max(0.0));
                found = found.map(|k| Key { is_ru: k.is_ru && self.clock() > INTRO - 0.35, ..k });
            }
            // язык перетекает по клавишам слева направо
            let ru_now = found.is_some_and(|k| k.is_ru);
            let lit = self.anim((Action::Key(i as u32), 2), f32::from(ru_now), 18.0 - 2.0 * i as f32);
            let Some(Key { en, ru, .. }) = found else {
                self.g.fill(r.grow(-1.0), 10.0, t.slot);
                continue;
            };
            let top = self.g.cap(r, press, t.key, t.key_side);
            let faint = mix(t.key, t.latin, if t.dark { 0.42 } else { 0.36 });
            let up = |c: char| c.to_uppercase().collect::<String>();
            let half = |dx: f32, dy: f32| rect(top.x + 11.0 + dx, top.y + 6.0 + dy, top.w - 22.0, 36.0);
            self.g.text(&up(en), half(0.0, 0.0), style(24.0, mix(t.latin, faint, lit)).semi());
            self.g.text(&up(ru), half(0.0, top.h - 47.0), style(30.0, mix(faint, t.cyrillic, lit)).semi().right());
        }

        // выключатель - такая же клавиша, только с лампочкой, как Caps Lock
        let mx = x + CAPS as f32 * (cap + GAP);
        let r = rect(mx, y, slab.right() - pad - mx, h);
        let action = Action::Flag("enabled");
        let look = self.hit_on_slab(action, r, 10.0);
        let lit = self.anim((action, 2), f32::from(on), 14.0);
        let top = self.g.cap(r, look.press, mix(t.key, t.latin, look.hover * 0.05), t.key_side);
        self.led((top.x + 24.0, top.y + 32.0), lit);
        let text = rect(top.x + 42.0, top.y + 16.0, top.w - 50.0, 32.0);
        self.g.text(if on { "Включено" } else { "Выключено" }, text, style(21.0, t.latin).semi());
        let about =
            if on { "Нажмите, чтобы выключить" } else { "Нажмите, чтобы включить" };
        self.g.text(about, rect(text.x, top.y + 48.0, text.w, 20.0), style(12.5, mix(t.key, t.latin, 0.7)));

        // пробел: поле, где всё можно попробовать
        let r = rect(x, y + h + GAP, slab.w - pad * 2.0, slab.bottom() - pad - y - h - GAP);
        self.hit_on_slab(Action::Edit(Field::Try), r, 9.0);
        let top = self.g.cap(r, 0.0, t.key, t.key_side);
        // у настоящего поля ввода внутри ровный фон
        self.g.fill(top, 9.0, t.key);
        if self.focus == Some(Action::Edit(Field::Try)) && self.active {
            self.g.stroke(rect(top.x + 14.0, top.bottom() - 7.0, top.w - 28.0, 2.0), 1.0, alpha(t.latin, 0.55), 2.0);
        }
        self.edit_at(Field::Try, rect(top.x, top.y - 1.0, top.w, top.h), 19.0, 16.0);
    }
}
