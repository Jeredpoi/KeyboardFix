//! Тренажёр слепой печати: уроки, ход упражнения, прогресс. Без Windows API.
//! ЗАГЛУШКА интерфейса - реализация пишется отдельно, сигнатуры менять нельзя.

/// Урок. `id` стабилен и попадает в файл прогресса.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lesson {
    pub id: &'static str,
    pub title: &'static str,
    /// Новые клавиши урока, например "ао"; пусто - обычный текст.
    pub keys: &'static str,
    pub ru: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Right,
    /// Ошибка: позиция не двигается, символ помечается.
    Wrong,
    Done,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// Знаков в минуту.
    pub cpm: u32,
    /// Точность, 0-100.
    pub accuracy: u32,
    pub errors: u32,
    pub seconds: u32,
}

/// Палец: 0-3 левая рука от мизинца к указательному, 4 - большие, 5-8 правая от указательного к мизинцу.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyHint {
    pub scan: u32,
    pub shift: bool,
    pub finger: u8,
}

pub fn lessons(_ru: bool) -> &'static [Lesson] {
    todo!()
}

/// Какой клавишей и каким пальцем набирается символ.
pub fn key_for(_c: char, _ru: bool) -> Option<KeyHint> {
    todo!()
}

/// Палец для клавиши (для раскраски клавиатуры).
pub fn finger(_scan: u32) -> Option<u8> {
    todo!()
}

pub struct Session {}

impl Session {
    pub fn new(_lesson: &Lesson, _seed: u64) -> Self {
        todo!()
    }
    pub fn text(&self) -> &[char] {
        todo!()
    }
    pub fn pos(&self) -> usize {
        todo!()
    }
    /// Была ли ошибка на этом символе.
    pub fn failed(&self, _i: usize) -> bool {
        todo!()
    }
    pub fn expected(&self) -> Option<char> {
        todo!()
    }
    /// Время идёт с первого нажатия.
    pub fn press(&mut self, _c: char, _now_ms: u64) -> Outcome {
        todo!()
    }
    pub fn stats(&self, _now_ms: u64) -> Stats {
        todo!()
    }
}

/// Лучшие результаты по урокам; хранится строками `id=cpm,accuracy`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {}

impl Progress {
    pub fn parse(_text: &str) -> Self {
        todo!()
    }
    pub fn render(&self) -> String {
        todo!()
    }
    pub fn best(&self, _id: &str) -> Option<Stats> {
        todo!()
    }
    /// Записывает результат; `true` - новый рекорд.
    pub fn record(&mut self, _id: &str, _s: Stats) -> bool {
        todo!()
    }
    /// 0-3 звезды.
    pub fn stars(&self, _id: &str) -> u8 {
        todo!()
    }
}
