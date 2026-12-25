//! Списки программ: где не исправлять и где Enter отправляет сообщение.

use crate::ui::app::{Action, App, Effect, Field};
use crate::ui::draw::{Rect, rect, style};
use crate::ui::theme::mix;

const CHIP: f32 = 33.0;

/// Имя файла программы из того, что ввёл человек: путь, кавычки, без «.exe».
fn clean(text: &str) -> Option<String> {
    let name = text.trim().trim_matches('"').rsplit(['\\', '/']).next()?.replace(',', "").trim().to_lowercase();
    if name.is_empty() {
        return None;
    }
    Some(if name.ends_with(".exe") { name } else { name + ".exe" })
}

impl App {
    fn programs_of(&mut self, field: Field) -> &mut Vec<String> {
        if field == Field::Exclude { &mut self.cfg.exclude } else { &mut self.cfg.messengers }
    }

    /// `true` - поле можно очистить.
    pub fn add_program(&mut self, field: Field, text: &str) -> bool {
        self.set_focus(Action::Edit(field));
        let Some(name) = clean(text) else {
            self.complaint = Some(field);
            return false;
        };
        self.complaint = None;
        self.removed = None;
        let list = self.programs_of(field);
        // повтор просто поднимаем наверх, где его видно
        list.retain(|x| *x != name);
        list.insert(0, name);
        self.save();
        true
    }

    pub fn remove(&mut self, field: Field, i: usize) {
        let list = self.programs_of(field);
        if i >= list.len() {
            return;
        }
        let name = list.remove(i);
        let left = list.len();
        self.removed = Some((field, i, name));
        self.complaint = None;
        self.save();
        self.set_focus(if left == 0 { Action::Undo } else { Action::Remove(field, i.min(left - 1)) });
    }

    pub fn undo(&mut self) {
        if let Some((field, i, name)) = self.removed.take() {
            self.programs_of(field).insert(i, name);
            self.save();
            self.set_focus(Action::Remove(field, i));
        }
    }

    pub fn programs(&mut self, col: Rect) -> f32 {
        self.title("Программы", "Впишите имя программы, например game. Окончание .exe добавится само.", col);
        let y = self.list(
            col,
            col.y + 88.0,
            Field::Exclude,
            "Не исправлять",
            "Терминалы, редакторы кода, игры. Pause работает и здесь.",
        );
        self.list(col, y + 30.0, Field::Messengers, "Мессенджеры", "Щелчок начинает новое сообщение, Enter отправляет его.")
    }

    fn list(&mut self, col: Rect, y: f32, field: Field, title: &str, about: &str) -> f32 {
        let t = self.theme;
        let input = rect(col.right() - 318.0, y, 200.0, 38.0);
        self.heading(title, col.x, y - 2.0);
        let line = rect(col.x, y + 20.0, input.x - col.x - 16.0, 22.0);
        let removed = self.removed.as_ref().filter(|r| r.0 == field).map(|r| format!("Удалено: {}.", short(&r.2)));
        if self.complaint == Some(field) {
            self.g.text("Сначала впишите имя программы.", line, style(13.0, t.error));
        } else if let Some(text) = removed {
            let s = style(13.5, t.muted);
            self.g.text(&text, line, s);
            let w = self.g.measure(&text, &s, 1e4).0;
            self.link("Вернуть", col.x + w + 10.0, line.y, Action::Undo);
        } else {
            self.g.text(about, line, style(13.0, t.muted));
        }
        self.field(field, input, 14.0);
        self.button("Добавить", rect(col.right() - 108.0, y, 108.0, 38.0), Action::Add(field), false);

        let names: Vec<(String, Action)> =
            self.programs_of(field).iter().enumerate().map(|(i, n)| (short(n).to_string(), Action::Remove(field, i))).collect();
        let inner = rect(col.x + 4.0, y + 66.0, col.w - 8.0, 0.0);
        let h = self.chips_height(&names, inner.w);
        self.card(rect(col.x - 12.0, y + 52.0, col.w + 24.0, h + 28.0));
        if names.is_empty() {
            self.g.text("Список пуст: исправляю везде.", rect(inner.x, inner.y, inner.w, CHIP), style(14.0, t.muted));
        }
        self.chips(&names, inner, 2 + field as u8);
        inner.y + h + 14.0
    }

    /// Места слов с крестиком: отступ, строка, ширина.
    fn chip_places(&self, names: &[(String, Action)], width: f32) -> Vec<(f32, usize, f32)> {
        let s = style(13.5, self.theme.ink);
        let (mut x, mut row) = (0.0, 0);
        let place = |(name, _): &(String, Action)| {
            let w = self.g.measure(name, &s, 1e4).0.min(width - 46.0) + 46.0;
            if x + w > width {
                (x, row) = (0.0, row + 1);
            }
            let at = (x, row, w);
            x += w + 8.0;
            at
        };
        names.iter().map(place).collect()
    }

    pub fn chips_height(&self, names: &[(String, Action)], width: f32) -> f32 {
        let rows = self.chip_places(names, width).last().map_or(0, |p| p.1);
        rows as f32 * (CHIP + 7.0) + CHIP
    }

    /// Слова с крестиком: щелчок убирает.
    pub fn chips(&mut self, names: &[(String, Action)], area: Rect, group: u8) {
        let t = self.theme;
        for ((name, action), (x, row, w)) in names.iter().zip(self.chip_places(names, area.w)) {
            let r = rect(area.x + x, area.y + row as f32 * (CHIP + 7.0), w, CHIP);
            let look = self.hit(*action, r, 6.0, group);
            self.g.fill(r, 6.0, mix(mix(t.card, t.side, 0.75), t.error, look.hover * 0.1));
            self.g.text(name, rect(r.x + 13.0, r.y, w - 46.0, CHIP), style(13.5, t.ink));
            let (cx, cy) = (r.right() - 17.0, r.y + CHIP / 2.0);
            let c = mix(t.muted, t.error, look.hover);
            self.g.line((cx - 3.5, cy - 3.5), (cx + 3.5, cy + 3.5), c, 1.5);
            self.g.line((cx + 3.5, cy - 3.5), (cx - 3.5, cy + 3.5), c, 1.5);
        }
    }

    pub fn submit(&mut self, field: Field) {
        if field != Field::Try {
            self.fx.push(Effect::Add(field));
        }
    }
}

fn short(name: &str) -> &str {
    name.strip_suffix(".exe").unwrap_or(name)
}
