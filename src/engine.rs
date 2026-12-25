//! Движок: получает нажатия, возвращает правку текста перед курсором.

use crate::config::Config;
use crate::lang::{core, freq, is_letter, wrong_layout, wrong_start};
use crate::layout::swap;
use crate::punct::{Tok, end_mark, new_sentence, punctuation, sure_question};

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
    /// Заглавной её сделали мы.
    auto_cap: bool,
    /// Знак препинания поставили мы.
    auto_mark: bool,
}

impl Ch {
    fn new(c: char, ru: bool) -> Self {
        Self { c, ru, held: false, auto_cap: false, auto_mark: false }
    }
    fn mark(c: char, ru: bool) -> Self {
        Self { auto_mark: true, ..Self::new(c, ru) }
    }
}

/// Правка: стереть `back` символов, напечатать `text`, сменить раскладку.
#[derive(Debug, PartialEq, Default)]
pub struct Edit {
    pub back: usize,
    pub text: String,
    pub to_ru: Option<bool>,
}

/// Как выглядел бы текст без последней правки.
struct Undo {
    before: Vec<Ch>,
    to_ru: Option<bool>,
}

/// Последнее исправленное по раскладке слово. Если его стёрли и набрали
/// заново в прежней раскладке - исправление было не нужно.
struct Fixed {
    raw: Vec<char>,
    ru: bool,
    start: usize,
    erased: bool,
}

const MAX: usize = 400;
const DOUBLE_SPACE_MS: u32 = 500;
/// Сколько ждать, пока окно переключит раскладку по нашей просьбе.
const SWITCH_MS: u32 = 1500;
const ABBR: &str = "т.д т.п т.е т.к т.н т.о т г ул д кв корп обл пер просп пл тел доб руб коп шт экз стр рис табл гл тыс млн млрд \
    им др пр напр см англ рус лат нем франц проф акад гр соц ред изд прим мин макс сек ч прибл mr mrs ms dr prof sr jr st vs etc \
    e.g i.e inc ltd approx dept vol fig";

pub struct Engine {
    buf: Vec<Ch>,
    ctx: Ctx,
    /// Точно поле для текста, а не пароль: можно править первое же слово на лету.
    trusted: bool,
    undo: Option<Undo>,
    fixed: Option<Fixed>,
    ignored: Vec<Vec<char>>,
    /// Начало слова, исправление которого отменили, не дописав.
    hold: Option<usize>,
    /// Окно переключает раскладку не мгновенно: до этого момента буквы,
    /// пришедшие в старой, переводим сами.
    switching: Option<(bool, u32)>,
    /// Нашу заглавную стёрли: (место, буква). Та же буква там останется строчной.
    keep_lower: Option<(usize, char)>,
    /// Знаки до этого места пользователь отменил или стёр - не ставим их снова.
    settled: usize,
    /// Место "?", поставленного за паузу: дальнейший набор может его снять.
    guess: Option<usize>,
    last_space: Option<u32>,
    /// Предыдущая клавиша - Backspace.
    erasing: bool,
    /// Меняется при каждом сбросе: отсекает опоздавшие ответы от окон.
    pub generation: u32,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            buf: Vec::new(),
            ctx: Ctx::Unknown,
            trusted: false,
            undo: None,
            fixed: None,
            ignored: Vec::new(),
            hold: None,
            switching: None,
            keep_lower: None,
            settled: 0,
            guess: None,
            last_space: None,
            erasing: false,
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
        // клавишу нажали без Shift: "Ю" от нас - это "ю", то есть точка
        let s = if c.auto_cap { upper(swap(lower(c.c), c.ru)) } else { swap(c.c, c.ru) };
        *c = Ch { c: s, ru: !c.ru, ..*c };
    }
}

/// Убирает заглавные, которые поставили мы.
fn uncap(w: &mut [Ch]) {
    for c in w.iter_mut().filter(|c| c.auto_cap) {
        (c.c, c.auto_cap) = (lower(c.c), false);
    }
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn upper(c: char) -> char {
    c.to_uppercase().next().unwrap_or(c)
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

/// Набрано заведомо не в той раскладке: такого слова нет, а перевод есть в словаре.
fn obvious(raw: &[char], ru: bool) -> bool {
    let conv: Vec<char> = raw.iter().map(|&c| swap(c, ru)).collect();
    let conv = core(&conv, !ru);
    // короткие слова похожи на логины и сокращения
    let least = if conv.len() > 3 { 1 } else { 9 };
    conv.len() > 2 && freq(core(raw, ru), ru) == 0 && freq(conv, !ru) >= least
}

impl Engine {
    /// Курсор переместился. `trusted` - известно, что это поле для текста.
    pub fn reset(&mut self, ctx: Ctx, trusted: bool) {
        self.buf.clear();
        self.ctx = ctx;
        self.trusted = trusted;
        self.undo = None;
        self.fixed = None;
        self.hold = None;
        self.switching = None;
        self.keep_lower = None;
        self.settled = 0;
        self.guess = None;
        self.last_space = None;
        self.generation = self.generation.wrapping_add(1);
    }

    /// Нажат Ctrl/Alt/Win - возможно, раскладку сейчас сменят вручную.
    pub fn layout_may_change(&mut self) {
        self.switching = None;
    }

    /// Набранного нет.
    pub fn is_idle(&self) -> bool {
        self.buf.is_empty()
    }

    /// Изменит ли что-нибудь клик мыши, после которого контекст станет `ctx`.
    pub fn cares_about_click(&self, ctx: Ctx) -> bool {
        !self.buf.is_empty() || self.ctx != ctx
    }

    /// Не даёт буферу расти бесконечно.
    fn trim(&mut self) {
        if self.buf.len() >= MAX {
            self.buf.drain(..MAX / 2);
            self.ctx = Ctx::Mid;
            self.fixed = None;
            self.hold = None;
            self.keep_lower = None;
            self.settled = 0;
            self.guess = None;
        }
    }

    /// Нужно ли уточнить контекст у текстового поля.
    pub fn wants_context(&self) -> bool {
        self.ctx == Ctx::Unknown && self.buf.len() == 1
    }

    /// Текст строки до курсора, полученный от поля ввода (может уже
    /// содержать то, что лежит в буфере). Поле - точно не для пароля.
    pub fn set_context(&mut self, generation: u32, before: &str, at_start: bool) {
        if generation != self.generation || self.ctx != Ctx::Unknown {
            return;
        }
        self.trusted = true;
        let typed: String = self.buf.iter().map(|c| c.c).collect();
        let cut = typed.char_indices().map(|(i, c)| i + c.len_utf8()).rev().find(|&i| before.ends_with(&typed[..i])).unwrap_or(0);
        let before = &before[..before.len() - cut];
        let text: Vec<Ch> = before.trim_end().chars().map(|c| Ch::new(c, false)).collect();
        self.ctx = if text.is_empty() {
            if at_start { Ctx::Start } else { Ctx::Unknown }
        } else {
            let last = words(&text).last().map(|&(a, b)| ends_sentence(&text[a..b]));
            if last == Some(true) && before.ends_with(char::is_whitespace) { Ctx::Start } else { Ctx::Mid }
        };
    }

    /// Буква или знак. `Some` - вместо клавиши надо выполнить правку: в ней уже есть этот символ.
    pub fn char(&mut self, c: char, ru: bool, held: bool, now: u32, cfg: &Config) -> Option<Edit> {
        self.undo = None;
        self.last_space = None;
        self.erasing = false;
        self.trim();
        let before = self.buf.clone();
        // "как дела?" - и дописали "ть" или поставили знак сами
        let guessed = self.guess.is_some_and(|g| g + 1 == self.buf.len());
        if guessed {
            self.buf.pop();
            self.guess = None;
        }
        self.buf.push(Ch { held, ..Ch::new(c, ru) });
        let raw = self.buf.clone();

        // Раскладка ещё не успела переключиться - переводим сами.
        if let Some((want, since)) = self.switching {
            if ru == want || now.wrapping_sub(since) > SWITCH_MS {
                self.switching = None;
            } else {
                let n = self.buf.len();
                flip(&mut self.buf[n - 1..]);
            }
        }
        // перевод запоздавших букв - не исправление, отменять его нечего
        let settled = self.buf.clone();
        let all = words(&self.buf);
        let &(a, b) = all.last()?;
        if self.fixed.as_ref().is_some_and(|f| f.start < a) {
            self.fixed = None;
        }
        let mut to_ru = None;
        // Первое слово в незнакомом поле может быть паролем - оно ждёт пробела.
        if cfg.live && (self.trusted || all.len() > 1) {
            let first = if cfg.layout { self.fix_layout(&all, false) } else { None };
            to_ru = first.map(|_| self.buf[a].ru);
            // после "?", поставленного за паузу, ещё неясно, новая ли это фраза
            if cfg.capitals && b - a <= 5 && self.guess.is_none() {
                for i in first.unwrap_or(all.len() - 1)..all.len() {
                    self.capitalize(&all, i, false);
                }
            }
        }
        if self.buf == raw && !guessed {
            return None;
        }
        let edit = diff(&before, &self.buf, to_ru);
        if let Some(ru) = to_ru {
            self.switching = Some((ru, now));
        }
        if self.buf != settled {
            self.undo = Some(Undo { before: settled, to_ru });
        }
        Some(edit)
    }

    pub fn backspace(&mut self) {
        self.last_space = None;
        self.undo = None;
        let erasing = std::mem::replace(&mut self.erasing, true);
        match self.buf.pop() {
            // поле то же самое: если оно было для текста, таким и осталось
            None => self.reset(Ctx::Unknown, self.trusted),
            Some(c) => {
                let n = self.buf.len();
                if c.auto_cap && !erasing {
                    // стёрли именно заглавную, а не слово целиком
                    self.keep_lower = Some((n, lower(c.c)));
                }
                self.hold = self.hold.filter(|&h| n > h);
                self.guess = self.guess.filter(|&g| n > g);
                self.settled = if c.auto_mark { n + 1 } else { self.settled.min(n + 1) };
                if let Some(f) = &mut self.fixed {
                    f.erased |= n <= f.start;
                }
            }
        }
    }

    /// Запоминает слово, которое не надо исправлять. "ghbdtn" не запоминается:
    /// это всегда "привет", и отмена относится только к этому месту.
    fn ignore(&mut self, word: Vec<char>, ru: bool) {
        if obvious(&word, ru) {
            return;
        }
        if self.ignored.len() >= 64 {
            self.ignored.remove(0);
        }
        self.ignored.push(word.into_iter().flat_map(char::to_lowercase).collect());
    }

    fn is_ignored(&self, word: &[char]) -> bool {
        let w: Vec<char> = word.iter().flat_map(|c| c.to_lowercase()).collect();
        self.ignored.contains(&w)
    }

    /// Последнее слово больше не исправлять.
    fn reject_last(&mut self) {
        let Some(&(a, b)) = words(&self.buf).last() else { return };
        self.hold = Some(a);
        if b < self.buf.len() {
            self.ignore(chars(&self.buf[a..b]), self.buf[a].ru);
        }
    }

    /// Пробел. `Some` - вместо него надо выполнить правку и затем послать пробел.
    pub fn space(&mut self, now: u32, held: bool, cfg: &Config) -> Option<Edit> {
        let prev = self.last_space.take();
        self.trim();
        self.undo = None;
        self.erasing = false;
        if cfg.double_space && !held && prev.is_some_and(|t| now.wrapping_sub(t) < DOUBLE_SPACE_MS) {
            let n = self.buf.len();
            if n >= 2 && is_space(&self.buf[n - 1]) && self.buf[n - 2].c.is_alphanumeric() {
                let before = self.buf.clone();
                self.buf.pop();
                if cfg.commas {
                    self.punctuate(true, cfg);
                }
                let (mark, ru) = (self.mark(), self.buf.last()?.ru);
                self.buf.push(Ch::mark(mark, ru));
                return self.finish(before, None);
            }
        }
        let edit = if self.buf.last().is_some_and(|c| !is_space(c)) { self.fix_word(now, false, cfg) } else { None };
        if edit.is_none() {
            self.buf.push(Ch { held, ..Ch::new(' ', false) });
        }
        if !held {
            self.last_space = Some(now);
        }
        edit
    }

    /// Enter. `messenger` - точно поле сообщения, а не пароль или поиск.
    pub fn enter(&mut self, shift: bool, messenger: bool, now: u32, cfg: &Config) -> Option<Edit> {
        let before = self.buf.clone();
        let count = words(&self.buf).len();
        let mut edit = None;
        // Одиночное слово вне мессенджера может быть паролем или логином.
        if (messenger || count >= 2) && before.last().is_some_and(|c| !is_space(c)) {
            let fixed = self.fix_word(now, true, cfg);
            if fixed.is_some() {
                self.buf.pop(); // пробел, добавленный finish
            }
            let to_ru = fixed.as_ref().and_then(|e| e.to_ru);
            let plain =
                words(&self.buf).last().is_some_and(|&(a, b)| self.buf[a..b].iter().all(|c| c.c.is_alphabetic() && !c.held));
            let in_sentence = self.sentence().len();
            let mark = if cfg.enter_end && !shift && plain { self.mark() } else { ' ' };
            // вне мессенджера Enter - это и заголовок, и поиск: там только явный вопрос
            if if messenger { mark != ' ' && (in_sentence >= 2 || mark == '?') } else { mark == '?' && in_sentence >= 2 } {
                self.buf.push(Ch::mark(mark, false));
                edit = Some(diff(&before, &self.buf, to_ru));
            } else {
                edit = fixed;
            }
        }
        let switching = self.switching;
        self.reset(Ctx::Start, self.trusted);
        self.switching = switching;
        edit
    }

    /// Клавиша отмены: вернуть как было либо сменить раскладку последнего слова.
    pub fn convert(&mut self, now: u32) -> Option<Edit> {
        self.last_space = None;
        self.fixed = None;
        if let Some(u) = self.undo.take() {
            let to_ru = u.to_ru.map(|r| !r);
            self.switching = to_ru.map(|r| (r, now));
            let edit = diff(&self.buf, &u.before, to_ru);
            self.buf = u.before;
            self.settled = self.buf.len() + 1;
            self.guess = None;
            if to_ru.is_some() {
                self.reject_last();
            }
            // не ставить заглавную снова на следующей же букве
            self.keep_lower = words(&self.buf).last().map(|w| (w.0, self.buf[w.0].c)).filter(|k| k.1.is_lowercase());
            return Some(edit);
        }
        let &(a, b) = words(&self.buf).last()?;
        let before = self.buf.clone();
        flip(&mut self.buf[a..b]);
        let to_ru = self.buf[b - 1].ru;
        self.switching = Some((to_ru, now));
        self.reject_last();
        Some(diff(&before, &self.buf, Some(to_ru)))
    }

    /// Слова текущего предложения.
    fn sentence(&self) -> Vec<(usize, usize)> {
        let w = words(&self.buf);
        let n = w.len();
        let from = w.iter().take(n.saturating_sub(1)).rposition(|&(a, b)| ends_sentence(&self.buf[a..b])).map_or(0, |i| i + 1);
        w[from..].to_vec()
    }

    /// Знак в конце последнего предложения.
    fn mark(&self) -> char {
        let toks: Vec<Tok> = self.sentence().iter().map(|&(a, b)| tok(&self.buf[a..b])).collect();
        end_mark(&toks, self.buf.iter().rev().any(|c| c.ru))
    }

    /// Расставляет знаки в последнем предложении. `done` - оно закончено.
    fn punctuate(&mut self, done: bool, cfg: &Config) {
        let sent = self.sentence();
        let Some(&(a, b)) = sent.last() else { return };
        let ru = self.buf[b - 1].ru;
        if sent.iter().any(|&(a, b)| layout_of(&self.buf[a..b]).is_none()) || !self.buf[a..b].iter().any(|c| c.c.is_alphabetic())
        {
            return;
        }
        let toks: Vec<Tok> = sent.iter().map(|&(a, b)| tok(&self.buf[a..b])).collect();
        let mut marks = punctuation(&toks, ru, done);
        if let Some(g) = self.guess.take_if(|g| *g < a) {
            // "как дела?" - и продолжили: новая это фраза или та же
            let ended = sent.len() == 1 && {
                let all = words(&self.buf[..g]);
                let from =
                    all.iter().take(all.len() - 1).rposition(|&(a, b)| ends_sentence(&self.buf[a..b])).map_or(0, |i| i + 1);
                let mut t: Vec<Tok> = all[from..].iter().map(|&(a, b)| tok(&self.buf[a..b])).collect();
                t.push(tok(&self.buf[a..b]));
                new_sentence(&t, ru, done)
            };
            if !ended && self.buf.get(g).is_some_and(|c| c.auto_mark) {
                self.buf.remove(g);
                return;
            }
        }
        marks.retain(|m| sent[m.0].1 >= self.settled);
        marks.sort_unstable_by_key(|m| m.0);
        for (i, m) in marks.into_iter().rev() {
            let at = sent[i].1;
            match m {
                // "кто то" -> "кто-то"
                '-' => {
                    if self.buf.get(at).is_some_and(is_space) {
                        self.buf[at] = Ch::mark('-', ru);
                    }
                }
                '—' => {
                    self.buf.insert(at, Ch::mark('—', ru));
                    self.buf.insert(at, Ch::mark(' ', ru));
                }
                _ => self.buf.insert(at, Ch::mark(m, ru)),
            }
        }
        if cfg.capitals {
            let all = words(&self.buf);
            for i in all.len().saturating_sub(3)..all.len() {
                self.capitalize(&all, i, true);
            }
        }
    }

    /// Можно ли за паузу решить, что вопрос закончен.
    pub fn may_ask(&self, cfg: &Config) -> bool {
        cfg.ask && self.guess.is_none() && self.buf.iter().filter(|c| is_space(c)).count() >= 1
    }

    /// Печатать перестали. Если набран законченный вопрос - ставит "?".
    pub fn idle(&mut self, cfg: &Config) -> Option<Edit> {
        let before = self.buf.clone();
        let trail = self.buf.iter().rev().take_while(|c| is_space(c)).count();
        let sent = self.sentence();
        let &(a, b) = sent.last()?;
        if !self.may_ask(cfg)
            || sent.len() < 2
            || trail > 1
            || b < self.settled
            || !self.buf[a..b].iter().all(|c| c.c.is_alphabetic() || c.c == '-')
            || sent.iter().any(|&(a, b)| layout_of(&self.buf[a..b]).is_none())
        {
            return None;
        }
        let ru = self.buf[b - 1].ru;
        // недописанное слово
        if freq(&chars(&self.buf[a..b]), ru) == 0 {
            return None;
        }
        let toks: Vec<Tok> = sent.iter().map(|&(a, b)| tok(&self.buf[a..b])).collect();
        if !sure_question(&toks, ru) {
            return None;
        }
        self.buf.insert(b, Ch::mark('?', ru));
        self.guess = Some(b);
        self.last_space = None;
        let edit = diff(&before, &self.buf, None);
        self.undo = Some(Undo { before, to_ru: None });
        Some(edit)
    }

    /// Меняет раскладку последнего слова, если она неверна.
    /// Возвращает номер первого изменённого слова.
    fn fix_layout(&mut self, all: &[(usize, usize)], complete: bool) -> Option<usize> {
        let mut first = all.len() - 1;
        let (a, b) = all[first];
        let raw = chars(&self.buf[a..b]);
        let layout = layout_of(&self.buf[a..b])?;
        let confirmed = first.checked_sub(1).is_some_and(|i| {
            let w = &self.buf[all[i].0..all[i].1];
            let s = chars(w);
            let c = core(&s, layout);
            layout_of(w) == Some(layout) && c.len() > 1 && freq(c, layout) > 6
        });
        if self.hold == Some(a) {
            if complete {
                self.ignore(raw, layout);
            }
            return None;
        }
        let lower: Vec<char> = raw.iter().flat_map(|c| c.to_lowercase()).collect();
        // начало отменённого слова: ждём, пока станет ясно, оно ли это
        let maybe_ignored = !complete && self.ignored.iter().any(|i| i.starts_with(&lower));
        let wrong = if complete { wrong_layout } else { wrong_start };
        if maybe_ignored || self.is_ignored(&raw) || !wrong(&raw, layout, confirmed) {
            return None;
        }
        if let Some(f) = self.fixed.take_if(|f| f.erased && f.ru == layout && f.start == a)
            && (raw.starts_with(&f.raw) || f.raw.starts_with(&raw))
            && !obvious(&raw, layout)
        {
            self.hold = Some(a);
            if complete {
                self.ignore(raw, layout);
            }
            return None;
        }
        flip(&mut self.buf[a..b]);
        // Короткие слова перед ним, по которым нельзя было решить сразу: "z gjitk", "cgc? gjrf".
        while first > 0 {
            let (pa, pb) = all[first - 1];
            if layout_of(&self.buf[pa..pb]) != Some(layout) {
                break;
            }
            let w = chars(&self.buf[pa..pb]);
            let conv: Vec<char> = w.iter().map(|&c| swap(c, layout)).collect();
            let c = core(&conv, !layout);
            let least = match (c.len(), freq(core(&w, layout), layout)) {
                (1..=3, 0) => 5,
                (1..=2, f) => f.max(8) + 1,
                (3, f @ ..6) => f + 1,
                _ => break,
            };
            if self.hold == Some(pa) || self.is_ignored(&w) || freq(c, !layout) < least {
                break;
            }
            flip(&mut self.buf[pa..pb]);
            first -= 1;
        }
        // "Kjk? 'nj" - это "лол, это": где начало фразы, теперь решается заново
        uncap(&mut self.buf[all[first].0..b]);
        self.fixed = Some(Fixed { raw, ru: layout, start: a, erased: false });
        Some(first)
    }

    /// Исправляет только что законченное слово (и то, что от него зависит).
    fn fix_word(&mut self, now: u32, done: bool, cfg: &Config) -> Option<Edit> {
        let before = self.buf.clone();
        let all = words(&self.buf);
        let &(a, b) = all.last()?;
        layout_of(&self.buf[a..b])?;

        let first = if cfg.layout { self.fix_layout(&all, true) } else { None };
        let to_ru = first.map(|_| self.buf[a].ru);
        if let Some(ru) = to_ru {
            self.switching = Some((ru, now));
        }
        // после нашего "?" это решит punctuate
        if cfg.capitals && (self.guess.is_none() || !cfg.commas) {
            for i in first.unwrap_or(all.len() - 1)..all.len() {
                self.capitalize(&all, i, true);
            }
        }
        if cfg.commas {
            self.punctuate(done, cfg);
        }
        if self.buf == before {
            return None;
        }
        self.finish(before, to_ru)
    }

    /// `complete` - слово дописано; иначе видны только первые буквы.
    fn capitalize(&mut self, all: &[(usize, usize)], i: usize, complete: bool) {
        let (a, b) = all[i];
        let w = chars(&self.buf[a..b]);
        let ru = self.buf[a].ru;
        let c = core(&w, ru);
        // адреса, логины, iPhone, одиночные буквы - не начало фразы
        let wordlike = c.iter().skip(1).all(|&c| is_letter(c, ru) && c.is_lowercase() || c == '-' || c == '\'')
            && (c.len() > 1 || !complete || freq(c, ru) > 0);
        if self.buf[a].auto_cap && complete && !wordlike {
            // по первой букве было не видно, что это "vk.com"
            uncap(&mut self.buf[a..=a]);
            return;
        }
        if !w[0].is_lowercase() || self.keep_lower == Some((a, w[0])) {
            return;
        }
        let start = match i.checked_sub(1) {
            None => self.ctx == Ctx::Start,
            Some(p) => ends_sentence(&self.buf[all[p].0..all[p].1]),
        };
        let i_am = complete && !ru && matches!(w.iter().collect::<String>().as_str(), "i" | "i'm" | "i'll" | "i've" | "i'd");
        if start && wordlike || i_am {
            self.buf[a].c = upper(w[0]);
            self.buf[a].auto_cap = true;
        }
    }

    /// `before` - текст без правки и без пробела.
    fn finish(&mut self, mut before: Vec<Ch>, to_ru: Option<bool>) -> Option<Edit> {
        let edit = diff(&before, &self.buf, to_ru);
        self.buf.push(Ch::new(' ', false));
        before.push(Ch::new(' ', false));
        self.undo = Some(Undo { before, to_ru });
        Some(edit)
    }
}

fn diff(old: &[Ch], new: &[Ch], to_ru: Option<bool>) -> Edit {
    let same = old.iter().zip(new).take_while(|(a, b)| a.c == b.c).count();
    Edit { back: old.len() - same, text: new[same..].iter().map(|c| c.c).collect(), to_ru }
}

#[cfg(test)]
mod sim;

#[cfg(test)]
mod tests {
    use super::*;

    /// Поле ввода: применяет правки так же, как это сделает Windows.
    pub(super) struct Field {
        pub e: Engine,
        pub cfg: Config,
        pub text: String,
        pub ru: bool,
        pub now: u32,
        pub messenger: bool,
        /// Окно не успевает переключить раскладку.
        pub stuck: bool,
    }

    impl Field {
        pub fn new(ru: bool) -> Self {
            let mut e = Engine::default();
            e.reset(Ctx::Start, false);
            Self { e, cfg: Config::default(), text: String::new(), ru, now: 0, messenger: false, stuck: false }
        }
        /// Пользователь сам нажал Alt+Shift.
        pub fn switch(&mut self, ru: bool) {
            self.e.layout_may_change();
            self.ru = ru;
        }
        pub fn apply(&mut self, edit: Option<Edit>) {
            if let Some(ed) = edit {
                for _ in 0..ed.back {
                    self.text.pop().expect("стёрли лишнее");
                }
                self.text += &ed.text;
                if !self.stuck {
                    self.ru = ed.to_ru.unwrap_or(self.ru);
                }
            }
        }
        /// Набор клавиш, заданных символами текущей раскладки.
        pub fn keys(&mut self, s: &str) -> &mut Self {
            for c in s.chars() {
                self.now += 100;
                match c {
                    ' ' => {
                        let ed = self.e.space(self.now, false, &self.cfg);
                        self.apply(ed);
                        self.text.push(' ');
                    }
                    '\n' => {
                        let ed = self.e.enter(false, self.messenger, self.now, &self.cfg);
                        self.apply(ed);
                        self.text.push('\n');
                    }
                    '\u{8}' => {
                        self.e.backspace();
                        self.text.pop();
                    }
                    c => {
                        let ed = self.e.char(c, self.ru, false, self.now, &self.cfg);
                        if ed.is_none() {
                            self.text.push(c);
                        }
                        self.apply(ed);
                    }
                }
            }
            self
        }
        /// Набор фразы физическими клавишами: пользователь думает, что раскладка `want_ru`.
        pub fn typed(&mut self, s: &str, want_ru: bool) -> &mut Self {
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
        assert_eq!(f.text, "Hello, my friend. ");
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
        f.e.reset(Ctx::Unknown, false);
        f.keys("слово ещё. новое ");
        assert_eq!(f.text, "слово ещё. Новое ");
    }

    #[test]
    fn undo_and_manual_convert() {
        let mut f = Field::new(false);
        f.typed("привет ", true);
        assert_eq!(f.text, "Привет ");
        for want in [("ghbdtn ", false), ("привет ", true), ("ghbdtn ", false)] {
            let ed = f.e.convert(f.now);
            f.apply(ed);
            assert_eq!((f.text.as_str(), f.ru), want);
        }
        // отмена касается только этого места
        f.typed("привет ", true);
        assert_eq!(f.text, "ghbdtn привет ");
    }

    fn pause(f: &mut Field) -> String {
        let ed = f.e.idle(&f.cfg.clone());
        f.apply(ed);
        f.text.clone()
    }

    #[test]
    fn question_mark_after_a_pause() {
        let mut f = live(true);
        f.keys("привет как дела");
        assert_eq!(pause(&mut f), "Привет, как дела?");
        // второй раз не ставит
        assert_eq!(pause(&mut f), "Привет, как дела?");
        // новая фраза
        f.keys(" что делаешь ");
        assert_eq!(f.text, "Привет, как дела? Что делаешь ");
        // свой знак вместо нашего
        for (key, want) in [("?", "Как дела?"), ("!", "Как дела!"), (",", "Как дела,")] {
            let mut f = live(true);
            f.keys("как дела");
            assert_eq!(pause(&mut f), "Как дела?");
            assert_eq!(f.keys(key).text, want);
        }
        // стёрли - больше не навязываем
        let mut f = live(true);
        f.keys("как дела");
        pause(&mut f);
        f.keys("\u{8}");
        assert_eq!(pause(&mut f), "Как дела");
        // после пробела знак встаёт перед ним
        let mut f = live(true);
        f.keys("как дела ");
        assert_eq!(pause(&mut f), "Как дела? ");
        // одно слово, утверждение, недописанное слово
        for s in ["почему", "я думаю", "где мой телефо", "как дела у"] {
            let mut f = live(true);
            f.keys(s);
            let got = pause(&mut f);
            assert!(!got.contains('?'), "{got}");
        }
    }

    #[test]
    fn question_mark_goes_away_if_phrase_continues() {
        let mut f = live(true);
        f.keys("как дела");
        pause(&mut f);
        f.keys(" у ");
        assert_eq!(f.text, "Как дела у ");
        f.keys("тебя");
        assert_eq!(pause(&mut f), "Как дела у тебя?");
        let mut f = live(true);
        f.keys("ты где");
        pause(&mut f);
        assert_eq!(f.keys("то").text, "Ты гдето");
    }

    #[test]
    fn hyphens() {
        let mut f = live(true);
        f.keys("кто то звонил из за тебя ");
        assert_eq!(f.text, "Кто-то звонил из-за тебя ");
        let mut f = live(true);
        f.keys("что нибудь по русски ");
        assert_eq!(f.text, "Что-нибудь по-русски ");
        let mut f = live(true);
        f.keys("по моему мнению ");
        assert_eq!(f.text, "По моему мнению ");
    }

    #[test]
    fn erased_comma_stays_erased() {
        let mut f = live(true);
        f.keys("я думаю что ты ");
        assert_eq!(f.text, "Я думаю, что ты ");
        f.keys(&"\u{8}".repeat(9)).keys(" что ты прав ");
        assert_eq!(f.text, "Я думаю что ты прав ");
    }

    #[test]
    fn undo_teaches_unusual_words() {
        let mut f = Field::new(false);
        f.typed("автозамена ", true);
        assert_eq!(f.text, "Автозамена ");
        let ed = f.e.convert(f.now);
        f.apply(ed);
        f.typed("автозамена ", true);
        assert_eq!(f.text, "fdnjpfvtyf fdnjpfvtyf ");
    }

    #[test]
    fn backspace_rejects_fix() {
        let mut f = Field::new(false);
        f.typed("автозамена ", true).keys(&"\u{8}".repeat(11));
        assert_eq!(f.text, "");
        f.switch(false);
        f.typed("автозамена ", true);
        assert_eq!(f.text, "Fdnjpfvtyf ");
    }

    /// Человек пробует программу: стирает и набирает то же самое ещё раз.
    #[test]
    fn plain_words_are_fixed_every_time() {
        for trusted in [true, false] {
            let mut f = if trusted { live(false) } else { Field::new(false) };
            for _ in 0..4 {
                f.switch(false);
                f.typed("привет как дела", true).keys(" ");
                assert_eq!(f.text, "Привет, как дела ");
                f.keys(&"\u{8}".repeat(17));
                assert_eq!(f.text, "");
            }
            // то же после отмены
            f.switch(false);
            f.typed("привет ", true);
            let ed = f.e.convert(f.now);
            f.apply(ed);
            f.keys(&"\u{8}".repeat(7));
            f.typed("привет ", true);
            assert_eq!(f.text, "Привет ");
        }
    }

    #[test]
    fn erasing_only_the_space_keeps_fixing() {
        let mut f = Field::new(false);
        f.keys("ghbdtn \u{8}");
        assert_eq!(f.text, "Привет");
        f.switch(false);
        f.keys("? ").typed("привет ", true);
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
        e.reset(Ctx::Start, false);
        for c in "ghbdtn".chars() {
            assert_eq!(e.char(c, false, true, 0, &Config::default()), None);
        }
        assert_eq!(e.space(0, false, &Config::default()), None);
    }

    #[test]
    fn context_from_edit_control() {
        let ctx = |typed: &str, before: &str, start| {
            let mut e = Engine::default();
            for c in typed.chars() {
                e.char(c, true, false, 0, &Config::default());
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

    fn live(ru: bool) -> Field {
        let mut f = Field::new(ru);
        f.e.reset(Ctx::Start, true);
        f
    }

    #[test]
    fn live_fix_inside_word() {
        let mut f = live(false);
        f.typed("при", true);
        assert_eq!((f.text.as_str(), f.ru), ("При", true));
        f.typed("вет, как дела", true);
        assert_eq!(f.text, "Привет, как дела");
        let mut f = live(true);
        f.typed("hell", false);
        assert_eq!((f.text.as_str(), f.ru), ("Hell", false));
        let mut f = live(false);
        f.typed("я поше", true);
        assert_eq!(f.text, "Я поше");
    }

    #[test]
    fn live_capital_on_first_letter() {
        let mut f = live(true);
        f.keys("привет. к");
        assert_eq!(f.text, "Привет. К");
        // стёр заглавную и набрал ту же строчную - уважаем
        f.keys("\u{8}как так ");
        assert_eq!(f.text, "Привет. как так ");
        // а опечатку в первой букве - нет
        let mut f = live(true);
        f.keys("р\u{8}привет");
        assert_eq!(f.text, "Привет");
        let mut f = live(false);
        f.keys("vk.com ");
        assert_eq!(f.text, "vk.com ");
    }

    #[test]
    fn first_word_in_unknown_field_waits_for_space() {
        let mut f = Field::new(false);
        f.keys("ghbdtn");
        assert_eq!(f.text, "ghbdtn");
        f.typed(" мир как", true);
        assert_eq!(f.text, "Привет, мир как");
    }

    #[test]
    fn late_layout_switch_loses_nothing() {
        let mut f = live(false);
        f.stuck = true;
        f.now = 1000;
        for c in "ghbdtn? rfr ltkf".chars() {
            f.now -= 50;
            f.keys(&c.to_string());
        }
        assert_eq!(f.text, "Привет, как дела");
    }

    #[test]
    fn undo_live_fix() {
        let mut f = live(false);
        f.keys("ghb");
        assert_eq!(f.text, "При");
        let ed = f.e.convert(f.now);
        f.apply(ed);
        assert_eq!((f.text.as_str(), f.ru), ("Ghb", false));
        f.keys("dtn ");
        assert_eq!(f.text, "Ghbdtn ");
        // другие слова на те же буквы по-прежнему исправляются
        f.typed("просто", true);
        assert_eq!(f.text, "Ghbdtn просто");
        // отмена, когда слово уже дописано
        let mut f = live(false);
        f.typed("привет", true);
        let ed = f.e.convert(f.now);
        f.apply(ed);
        assert_eq!((f.text.as_str(), f.ru), ("Ghbdtn", false));
        f.keys("s ");
        assert_eq!(f.text, "Ghbdtns ");
    }

    #[test]
    fn undo_whole_word_while_layout_is_late() {
        let mut f = live(false);
        f.stuck = true;
        f.keys("ghbdtn ");
        assert_eq!(f.text, "Привет ");
        let ed = f.e.convert(f.now);
        f.apply(ed);
        assert_eq!(f.text, "Ghbdtn ");
    }

    #[test]
    fn undo_live_capital() {
        let mut f = live(true);
        f.keys("п");
        let ed = f.e.convert(f.now);
        f.apply(ed);
        f.keys("ривет ");
        assert_eq!(f.text, "привет ");
    }

    #[test]
    fn erased_word_is_still_fixed_later() {
        let mut f = live(false);
        f.typed("привет", true).keys(&"\u{8}".repeat(6)).typed("пока ", true);
        f.switch(false);
        f.typed("привет ", true);
        assert_eq!(f.text, "Пока привет ");
    }

    #[test]
    fn our_capital_does_not_change_the_key() {
        // "ю" в начале фразы мы сделали "Ю", но нажата была точка, а не ">"
        let mut f = live(true);
        f.keys("ю");
        assert_eq!(f.text, "Ю");
        f.e.undo = None;
        let ed = f.e.convert(f.now);
        f.apply(ed);
        assert_eq!(f.text, ".");
    }

    #[test]
    fn sentence_start_is_recomputed_after_fix() {
        // "?" оказался запятой - заглавная после него не нужна
        let mut f = live(false);
        f.typed("спс, дошло ", true);
        assert_eq!(f.text, "Спс, дошло ");
    }

    #[test]
    fn of_and_its_russian_twin() {
        // "ща" - частое слово, поэтому само не меняется, а "of" узнаём по следующему
        let mut f = live(true);
        f.keys("ладно ща приду ");
        assert_eq!(f.text, "Ладно, ща приду ");
        for s in ["Of course ", "Two of them "] {
            let mut f = live(true);
            f.typed(s, false);
            assert_eq!(f.text, s);
        }
    }

    #[test]
    fn contractions_in_wrong_layout() {
        let mut f = live(true);
        f.typed("i don't think it's true ", false);
        assert_eq!(f.text, "I don't think it's true ");
    }

    #[test]
    fn click_matters_after_enter() {
        let mut f = Field::new(true);
        f.keys("два слова\n");
        assert!(f.e.is_idle() && f.e.cares_about_click(Ctx::Unknown));
        f.e.reset(Ctx::Unknown, false);
        assert!(!f.e.cares_about_click(Ctx::Unknown));
    }

    #[test]
    fn erasing_old_text_keeps_the_field_trusted() {
        let mut f = live(false);
        f.keys("\u{8}").typed("при", true);
        assert_eq!(f.text, "при");
    }

    #[test]
    fn long_text_keeps_buffer_bounded() {
        let mut f = Field::new(true);
        for _ in 0..200 {
            f.keys("слово дело ");
        }
        assert!(f.e.buf.len() <= MAX + 1);
        f.keys(&" ".repeat(MAX * 2));
        assert!(f.e.buf.len() <= MAX + 1);
    }
}
