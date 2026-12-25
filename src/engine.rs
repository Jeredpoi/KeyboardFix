//! Движок: получает нажатия, возвращает правку текста перед курсором.

use crate::config::Config;
use crate::lang::{core, freq, hash, is_letter, wrong_layout};
use crate::layout::swap;
use crate::punct::{Tok, commas, end_mark};

/// Что находится перед курсором до начала буфера.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ctx {
    /// Начало текста или предложения.
    Start,
    /// Середина предложения.
    Mid,
    /// Неизвестно (клик, стрелки, Tab) - заглавную не ставим.
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Ch {
    c: char,
    ru: bool,
    /// Автоповтор: удержание клавиши (игры, "дааа") - слово не трогаем.
    held: bool,
}

/// Правка: стереть `back` символов, напечатать `text`, сменить раскладку.
#[derive(Debug, PartialEq, Default)]
pub struct Edit {
    pub back: usize,
    pub text: String,
    pub to_ru: Option<bool>,
}

struct Undo {
    before: Vec<Ch>,
    word: u32,
    to_ru: Option<bool>,
}

const MAX: usize = 400;
const DOUBLE_SPACE_MS: u32 = 500;
const ABBR: &str = "т.д т.п т.е т.к т г ул д руб стр тыс млн млрд им др пр напр см mr mrs ms dr vs etc e.g i.e";

pub struct Engine {
    buf: Vec<Ch>,
    ctx: Ctx,
    undo: Option<Undo>,
    ignored: Vec<u32>,
    /// Исправленное слово, которое сейчас стирают: (хеш, начало в буфере).
    erasing: Option<(u32, usize)>,
    last_space: Option<u32>,
    /// Меняется при каждом сбросе: отсекает опоздавшие ответы от окон.
    pub generation: u32,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            buf: Vec::new(),
            ctx: Ctx::Unknown,
            undo: None,
            ignored: Vec::new(),
            erasing: None,
            last_space: None,
            generation: 0,
        }
    }
}

fn is_space(c: &Ch) -> bool {
    c.c == ' '
}

/// Границы слов в буфере.
fn words(buf: &[Ch]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in buf.iter().enumerate() {
        match (is_space(c), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                out.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    out.extend(start.map(|s| (s, buf.len())));
    out
}

fn chars(w: &[Ch]) -> Vec<char> {
    w.iter().map(|c| c.c).collect()
}

/// Раскладка слова, если оно набрано целиком в одной.
fn layout_of(w: &[Ch]) -> Option<bool> {
    let ru = w.first()?.ru;
    w.iter().all(|c| c.ru == ru && !c.held).then_some(ru)
}

fn flip(w: &mut [Ch]) {
    for c in w {
        *c = Ch { c: swap(c.c, c.ru), ru: !c.ru, held: c.held };
    }
}

fn tok(w: &[Ch]) -> Tok {
    let s: Vec<char> = chars(w);
    let text = match (s.iter().position(|c| c.is_alphanumeric()), s.iter().rposition(|c| c.is_alphanumeric())) {
        (Some(a), Some(b)) => s[a..=b].iter().flat_map(|c| c.to_lowercase()).map(|c| if c == 'ё' { 'е' } else { c }).collect(),
        _ => String::new(),
    };
    Tok { text, open: s.last().is_some_and(|c| c.is_alphanumeric()) }
}

/// Заканчивает ли слово предложение.
fn ends_sentence(w: &[Ch]) -> bool {
    let s: String = w.iter().map(|c| c.c).collect();
    let s = s.trim_end_matches([')', '"', '»', '\'']);
    if s.ends_with(['!', '?']) {
        return true;
    }
    if !s.ends_with('.') || s.ends_with("..") {
        return false;
    }
    let body = s.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    body.chars().count() > 1 && !ABBR.split(' ').any(|a| a == body)
}

impl Engine {
    pub fn reset(&mut self, ctx: Ctx) {
        self.buf.clear();
        self.ctx = ctx;
        self.undo = None;
        self.erasing = None;
        self.last_space = None;
        self.generation = self.generation.wrapping_add(1);
    }

    /// Есть ли что сбрасывать кликом мыши.
    pub fn is_idle(&self) -> bool {
        self.buf.is_empty()
    }

    /// Нужно ли уточнить контекст у текстового поля.
    pub fn wants_context(&self) -> bool {
        self.ctx == Ctx::Unknown && self.buf.len() == 1
    }

    /// Текст строки до курсора, полученный от поля ввода (может уже
    /// содержать то, что лежит в буфере).
    pub fn set_context(&mut self, generation: u32, before: &str, at_start: bool) {
        if generation != self.generation || self.ctx != Ctx::Unknown {
            return;
        }
        let typed: String = self.buf.iter().map(|c| c.c).collect();
        let cut = typed.char_indices().map(|(i, c)| i + c.len_utf8()).rev().find(|&i| before.ends_with(&typed[..i])).unwrap_or(0);
        let before = &before[..before.len() - cut];
        let text: Vec<Ch> = before.trim_end().chars().map(|c| Ch { c, ru: false, held: false }).collect();
        self.ctx = if text.is_empty() {
            if at_start { Ctx::Start } else { Ctx::Unknown }
        } else {
            let last = words(&text).last().map(|&(a, b)| ends_sentence(&text[a..b]));
            if last == Some(true) && before.ends_with(char::is_whitespace) { Ctx::Start } else { Ctx::Mid }
        };
    }

    pub fn char(&mut self, c: char, ru: bool, held: bool) {
        self.undo = None;
        self.erasing = None;
        self.last_space = None;
        if self.buf.len() >= MAX {
            self.buf.drain(..MAX / 2);
            self.ctx = Ctx::Mid;
        }
        self.buf.push(Ch { c, ru, held });
    }

    pub fn backspace(&mut self) {
        self.last_space = None;
        if let Some(u) = self.undo.take().filter(|u| u.to_ru.is_some()) {
            self.erasing = words(&self.buf).last().map(|w| (u.word, w.0));
        }
        if self.buf.pop().is_none() {
            self.reset(Ctx::Unknown);
        }
        // Стёр исправленное слово целиком - значит, исправление было не нужно.
        if let Some((word, start)) = self.erasing
            && self.buf.len() <= start
        {
            self.erasing = None;
            self.ignore(word);
        }
    }

    fn ignore(&mut self, word: u32) {
        if self.ignored.len() >= 64 {
            self.ignored.remove(0);
        }
        self.ignored.push(word);
    }

    /// Пробел. `Some` - вместо него надо выполнить правку и затем послать пробел.
    pub fn space(&mut self, now: u32, held: bool, cfg: &Config) -> Option<Edit> {
        let prev = self.last_space.take();
        if cfg.double_space && !held && prev.is_some_and(|t| now.wrapping_sub(t) < DOUBLE_SPACE_MS) {
            let n = self.buf.len();
            if n >= 2 && is_space(&self.buf[n - 1]) && self.buf[n - 2].c.is_alphanumeric() {
                let before = self.buf.clone();
                let (mark, ru) = (self.mark(), self.buf[n - 2].ru);
                self.buf.pop();
                self.buf.push(Ch { c: mark, ru, held: false });
                return self.finish(before, 0, None);
            }
        }
        let edit = if self.buf.last().is_some_and(|c| !is_space(c)) { self.fix_word(cfg) } else { None };
        if edit.is_none() {
            self.buf.push(Ch { c: ' ', ru: false, held });
        }
        if !held {
            self.last_space = Some(now);
        }
        edit
    }

    /// Enter. `messenger` - точно поле сообщения, а не пароль или поиск.
    pub fn enter(&mut self, shift: bool, messenger: bool, cfg: &Config) -> Option<Edit> {
        let before = self.buf.clone();
        let count = words(&self.buf).len();
        let mut edit = None;
        // Одиночное слово вне мессенджера может быть паролем или логином.
        if (messenger || count >= 2) && before.last().is_some_and(|c| !is_space(c)) {
            let fixed = self.fix_word(cfg);
            if fixed.is_some() {
                self.buf.pop(); // пробел, добавленный finish
            }
            let to_ru = fixed.as_ref().and_then(|e| e.to_ru);
            let plain =
                words(&self.buf).last().is_some_and(|&(a, b)| self.buf[a..b].iter().all(|c| c.c.is_alphabetic() && !c.held));
            let in_sentence = self.sentence().len();
            if cfg.enter_end && messenger && !shift && plain && in_sentence >= 2 {
                let mark = self.mark();
                self.buf.push(Ch { c: mark, ru: false, held: false });
                edit = Some(diff(&before, &self.buf, to_ru));
            } else {
                edit = fixed;
            }
        }
        self.reset(Ctx::Start);
        edit
    }

    /// Клавиша отмены: вернуть как было либо сменить раскладку последнего слова.
    pub fn convert(&mut self) -> Option<Edit> {
        self.last_space = None;
        if let Some(u) = self.undo.take() {
            self.ignore(u.word);
            let mut before = u.before;
            before.push(Ch { c: ' ', ru: false, held: false });
            let edit = diff(&self.buf, &before, u.to_ru.map(|r| !r));
            self.buf = before;
            return Some(edit);
        }
        let &(a, b) = words(&self.buf).last()?;
        let before = self.buf.clone();
        flip(&mut self.buf[a..b]);
        let to_ru = self.buf[b - 1].ru;
        self.ignore(hash(&chars(&self.buf[a..b])));
        Some(diff(&before, &self.buf, Some(to_ru)))
    }

    /// Слова текущего предложения.
    fn sentence(&self) -> Vec<(usize, usize)> {
        let w = words(&self.buf);
        let n = w.len();
        let from = w.iter().take(n.saturating_sub(1)).rposition(|&(a, b)| ends_sentence(&self.buf[a..b])).map_or(0, |i| i + 1);
        w[from..].to_vec()
    }

    fn mark(&self) -> char {
        let toks: Vec<Tok> = self.sentence().iter().map(|&(a, b)| tok(&self.buf[a..b])).collect();
        end_mark(&toks)
    }

    /// Исправляет только что законченное слово (и то, что от него зависит).
    fn fix_word(&mut self, cfg: &Config) -> Option<Edit> {
        let before = self.buf.clone();
        let all = words(&self.buf);
        let &(a, b) = all.last()?;
        let raw = chars(&self.buf[a..b]);
        let id = hash(&raw);
        let layout = layout_of(&self.buf[a..b])?;
        if self.ignored.contains(&id) {
            return None;
        }

        let mut first = all.len() - 1; // первое изменённое слово
        let mut to_ru = None;
        if cfg.layout {
            let prev = all.len().checked_sub(2).map(|i| all[i]);
            let confirmed = prev.is_some_and(|(pa, pb)| {
                let w = &self.buf[pa..pb];
                let s = chars(w);
                let c = core(&s, layout);
                layout_of(w) == Some(layout) && c.len() > 1 && freq(c, layout) > 6
            });
            if wrong_layout(&raw, layout, confirmed) {
                flip(&mut self.buf[a..b]);
                to_ru = Some(!layout);
                // Короткие слова перед ним, по которым нельзя было решить сразу: "z gjitk".
                while first > 0 {
                    let (pa, pb) = all[first - 1];
                    if pb - pa > 2 || layout_of(&self.buf[pa..pb]) != Some(layout) {
                        break;
                    }
                    let w = chars(&self.buf[pa..pb]);
                    let conv: Vec<char> = w.iter().map(|&c| swap(c, layout)).collect();
                    if self.ignored.contains(&hash(&w)) || freq(&conv, !layout) <= freq(&w, layout).max(8) {
                        break;
                    }
                    flip(&mut self.buf[pa..pb]);
                    first -= 1;
                }
            }
        }
        if cfg.capitals {
            for i in first..all.len() {
                self.capitalize(&all, i);
            }
        }
        if cfg.commas && self.buf[b - 1].ru {
            let sent = self.sentence();
            let toks: Vec<Tok> = sent.iter().map(|&(a, b)| tok(&self.buf[a..b])).collect();
            let mut at = commas(&toks);
            at.sort_unstable();
            for i in at.into_iter().rev() {
                self.buf.insert(sent[i].1, Ch { c: ',', ru: true, held: false });
            }
        }
        if self.buf == before {
            return None;
        }
        self.finish(before, id, to_ru)
    }

    fn capitalize(&mut self, all: &[(usize, usize)], i: usize) {
        let (a, b) = all[i];
        let w = chars(&self.buf[a..b]);
        let ru = self.buf[a].ru;
        let first = w[0];
        if !first.is_lowercase() {
            return;
        }
        let start = match i.checked_sub(1) {
            None => self.ctx == Ctx::Start,
            Some(p) => ends_sentence(&self.buf[all[p].0..all[p].1]),
        };
        let c = core(&w, ru);
        // адреса, логины, iPhone, одиночные буквы - не начало фразы
        let wordlike =
            c.iter().all(|&c| is_letter(c, ru) && c.is_lowercase() || c == '-' || c == '\'') && (c.len() > 1 || freq(c, ru) > 0);
        let i_am = !ru && matches!(w.iter().collect::<String>().as_str(), "i" | "i'm" | "i'll" | "i've" | "i'd");
        if start && wordlike || i_am {
            self.buf[a].c = first.to_uppercase().next().unwrap_or(first);
        }
    }

    fn finish(&mut self, before: Vec<Ch>, word: u32, to_ru: Option<bool>) -> Option<Edit> {
        let edit = diff(&before, &self.buf, to_ru);
        self.buf.push(Ch { c: ' ', ru: false, held: false });
        self.undo = Some(Undo { before, word, to_ru });
        Some(edit)
    }
}

fn diff(old: &[Ch], new: &[Ch], to_ru: Option<bool>) -> Edit {
    let same = old.iter().zip(new).take_while(|(a, b)| a.c == b.c).count();
    Edit { back: old.len() - same, text: new[same..].iter().map(|c| c.c).collect(), to_ru }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Поле ввода: применяет правки так же, как это сделает Windows.
    struct Field {
        e: Engine,
        cfg: Config,
        text: String,
        ru: bool,
        now: u32,
        messenger: bool,
    }

    impl Field {
        fn new(ru: bool) -> Self {
            let mut e = Engine::default();
            e.reset(Ctx::Start);
            Self { e, cfg: Config::default(), text: String::new(), ru, now: 0, messenger: false }
        }
        fn apply(&mut self, edit: Option<Edit>) {
            if let Some(ed) = edit {
                for _ in 0..ed.back {
                    self.text.pop().expect("стёрли лишнее");
                }
                self.text += &ed.text;
                self.ru = ed.to_ru.unwrap_or(self.ru);
            }
        }
        /// Набор клавиш, заданных символами текущей раскладки.
        fn keys(&mut self, s: &str) -> &mut Self {
            for c in s.chars() {
                self.now += 100;
                match c {
                    ' ' => {
                        let ed = self.e.space(self.now, false, &self.cfg);
                        self.apply(ed);
                        self.text.push(' ');
                    }
                    '\n' => {
                        let ed = self.e.enter(false, self.messenger, &self.cfg);
                        self.apply(ed);
                        self.text.push('\n');
                    }
                    '\u{8}' => {
                        self.e.backspace();
                        self.text.pop();
                    }
                    c => {
                        self.e.char(c, self.ru, false);
                        self.text.push(c);
                    }
                }
            }
            self
        }
        /// Набор фразы физическими клавишами: пользователь думает, что раскладка `want_ru`.
        fn typed(&mut self, s: &str, want_ru: bool) -> &mut Self {
            for c in s.chars() {
                let c = if self.ru == want_ru { c } else { swap(c, want_ru) };
                self.keys(&c.to_string());
            }
            self
        }
    }

    #[test]
    fn fixes_layout_and_switches() {
        let mut f = Field::new(false);
        f.typed("привет как дела  ", true);
        assert_eq!(f.text, "Привет, как дела? ");
        assert!(f.ru);
        let mut f = Field::new(true);
        f.typed("hello my friend  ", false);
        assert_eq!(f.text, "Hello my friend. ");
        assert!(!f.ru);
    }

    #[test]
    fn fixes_short_words_retroactively() {
        let mut f = Field::new(false);
        f.typed("я пошел домой ", true);
        assert_eq!(f.text, "Я пошел домой ");
    }

    #[test]
    fn letters_on_punctuation_keys() {
        let mut f = Field::new(false);
        f.typed("хорошо, будет объезд. это всё ", true);
        assert_eq!(f.text, "Хорошо, будет объезд. Это всё ");
    }

    #[test]
    fn sentences_and_commas() {
        let mut f = Field::new(true);
        f.keys("я думаю что ты прав  но я не приду потому что болею  ");
        assert_eq!(f.text, "Я думаю, что ты прав. Но я не приду, потому что болею. ");
    }

    #[test]
    fn leaves_correct_text_alone() {
        let mut f = Field::new(false);
        f.keys("See github.com and vk.com or i.e. foo@bar.com in myVar etc. now ");
        assert_eq!(f.text, "See github.com and vk.com or i.e. foo@bar.com in myVar etc. now ");
        assert!(!f.ru);
    }

    #[test]
    fn unknown_context_is_not_capitalized() {
        let mut f = Field::new(true);
        f.e.reset(Ctx::Unknown);
        f.keys("слово ещё. новое ");
        assert_eq!(f.text, "слово ещё. Новое ");
    }

    #[test]
    fn undo_and_manual_convert() {
        let mut f = Field::new(false);
        f.typed("привет ", true);
        assert_eq!(f.text, "Привет ");
        let ed = f.e.convert();
        f.apply(ed);
        assert_eq!((f.text.as_str(), f.ru), ("ghbdtn ", false));
        // повторно то же слово уже не трогаем
        f.keys("ghbdtn ");
        assert_eq!(f.text, "ghbdtn ghbdtn ");
        let ed = f.e.convert();
        f.apply(ed);
        assert_eq!((f.text.as_str(), f.ru), ("ghbdtn привет ", true));
        let ed = f.e.convert();
        f.apply(ed);
        assert_eq!(f.text, "ghbdtn ghbdtn ");
    }

    #[test]
    fn backspace_rejects_fix() {
        let mut f = Field::new(false);
        f.keys("ghbdtn ").keys(&"\u{8}".repeat(7));
        assert_eq!(f.text, "");
        f.ru = false;
        f.keys("ghbdtn ");
        assert_eq!(f.text, "ghbdtn ");
    }

    #[test]
    fn erasing_only_the_space_keeps_fixing() {
        let mut f = Field::new(false);
        f.keys("ghbdtn \u{8}");
        assert_eq!(f.text, "Привет");
        f.ru = false;
        f.keys("? ghbdtn ");
        assert_eq!(f.text, "Привет? Привет ");
    }

    #[test]
    fn enter_rules() {
        // пароль/логин вне мессенджера
        let mut f = Field::new(false);
        f.keys("ghbdtn\n");
        assert_eq!(f.text, "ghbdtn\n");
        let mut f = Field::new(false);
        f.messenger = true;
        f.typed("привет\nкак дела\nок\n", true);
        assert_eq!(f.text, "Привет\nКак дела?\nОк\n");
    }

    #[test]
    fn held_keys_are_ignored() {
        let mut e = Engine::default();
        e.reset(Ctx::Start);
        for c in "ghbdtn".chars() {
            e.char(c, false, true);
        }
        assert_eq!(e.space(0, false, &Config::default()), None);
    }

    #[test]
    fn context_from_edit_control() {
        let ctx = |typed: &str, before: &str, start| {
            let mut e = Engine::default();
            for c in typed.chars() {
                e.char(c, true, false);
            }
            e.set_context(0, before, start);
            e.ctx
        };
        assert_eq!(ctx("п", "", true), Ctx::Start);
        assert_eq!(ctx("п", "п", true), Ctx::Start);
        assert_eq!(ctx("п", "Привет. п", false), Ctx::Start);
        assert_eq!(ctx("п", "Привет ", false), Ctx::Mid);
        assert_eq!(ctx("п", "и т.д. ", false), Ctx::Mid);
        assert_eq!(ctx("п", "", false), Ctx::Unknown);
    }

    #[test]
    fn long_text_keeps_buffer_bounded() {
        let mut f = Field::new(true);
        for _ in 0..200 {
            f.keys("слово дело ");
        }
        assert!(f.e.buf.len() <= MAX + 1);
    }
}
