//! Память: чему программа научилась и как это забыть.

use keyboardfix::layout;
use keyboardfix::learn::Learned;

use crate::ui::app::{Action, App, Effect, plural};
use crate::ui::draw::{Rect, rect, style};

const HOW: [(&str, f32, &str); 3] = [
    ("Backspace", 82.0, "Сотрите лишний знак, и в похожих местах он больше не появится."),
    (",", 34.0, "Поставьте пропущенный знак сами: в следующий раз программа поставит его за вас."),
    ("Pause", 58.0, "Отмените правку или переведите слово: программа запомнит, как вам нужно."),
];

/// Что получается из слова, набранного в чужой раскладке.
fn read(w: &str) -> String {
    let ru = w.chars().any(|c| matches!(c, 'а'..='я' | 'ё'));
    w.chars().map(|c| layout::swap(c, ru)).collect()
}

impl App {
    fn change_memory(&mut self, change: impl FnOnce(&mut Learned)) {
        // фоновая часть могла успеть выучить новое
        let mut now = Learned::load(&self.path);
        self.forgotten = Some(now.clone());
        change(&mut now);
        self.store_memory(now);
    }

    fn store_memory(&mut self, now: Learned) {
        now.save(&self.path);
        self.learned = now;
        self.fx.push(Effect::Learned);
    }

    pub fn forget(&mut self, keep: bool, i: usize) {
        let list = if keep { &self.learned.keep } else { &self.learned.fix };
        let Some(word) = list.get(i).cloned() else { return };
        self.change_memory(|m| if keep { &mut m.keep } else { &mut m.fix }.retain(|w| *w != word));
        self.set_focus(Action::Recall);
    }

    pub fn forget_all(&mut self) {
        self.change_memory(|m| *m = Learned::default());
        self.set_focus(Action::Recall);
    }

    pub fn recall(&mut self) {
        if let Some(old) = self.forgotten.take() {
            self.store_memory(old);
            self.set_focus(Action::ForgetAll);
        }
    }

    pub fn memory(&mut self, col: Rect) -> f32 {
        let t = self.theme;
        self.title("Память", "Программа учится на ваших исправлениях. Всё хранится только на этом компьютере.", col);
        let (x, w) = (col.x - 12.0, col.w + 24.0);

        let r = rect(x, col.y + 92.0, w, 132.0);
        self.card(r);
        for (i, (key, wide, text)) in HOW.into_iter().enumerate() {
            let y = r.y + 12.0 + i as f32 * 36.0;
            self.small_key(key, rect(r.x + 16.0, y + 3.0, wide, 30.0), 0.0);
            self.g.text(text, rect(r.x + 114.0, y, r.w - 130.0, 36.0), style(14.0, t.ink));
        }

        let y = r.bottom() + 24.0;
        let head = match self.learned.marks {
            0 => "Знаки препинания: правок пока не было".into(),
            n => format!("Знаки препинания: {}", plural(n, "правка учтена", "правки учтены", "правок учтено")),
        };
        self.heading(&head, x + 12.0, y);
        if self.forgotten.is_some() {
            let text = "Забыто.";
            let at = r.right() - 140.0;
            self.g.text(text, rect(at, y, 60.0, 24.0), style(13.5, t.muted));
            self.link("Вернуть", at + 62.0, y + 1.0, Action::Recall);
        } else if !self.learned.is_empty() {
            let wide = self.button_width("Забыть всё");
            self.button("Забыть всё", rect(r.right() - wide, y - 8.0, wide, 38.0), Action::ForgetAll, false);
        }

        let keep = self.learned.keep.clone();
        let fix: Vec<String> = self.learned.fix.iter().map(|w| format!("{w} = {}", read(w))).collect();
        let y = self.words("Не меняю раскладку", "Пока нет таких слов.", &keep, true, rect(x, y + 48.0, w, 0.0));
        self.words("Всегда перевожу", "Пока нет таких слов.", &fix, false, rect(x, y + 24.0, w, 0.0))
    }

    fn words(&mut self, title: &str, empty: &str, list: &[String], keep: bool, r: Rect) -> f32 {
        let t = self.theme;
        self.heading(title, r.x + 12.0, r.y);
        let inner = rect(r.x + 16.0, r.y + 46.0, r.w - 32.0, 0.0);
        let names: Vec<(String, Action)> =
            list.iter().enumerate().map(|(i, w)| (w.clone(), Action::Forget(keep, i))).rev().collect();
        // карточка лежит под словами, а её высоту заранее знает только раскладка слов
        let h = self.chips_height(&names, inner.w);
        self.card(rect(r.x, r.y + 32.0, r.w, h + 28.0));
        if names.is_empty() {
            self.g.text(empty, rect(inner.x, inner.y, inner.w, h), style(14.0, t.muted));
        }
        self.chips(&names, inner, 5 + u8::from(keep));
        r.y + 32.0 + h + 28.0
    }
}
