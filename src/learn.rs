//! Чему программа научилась у пользователя: личная поправка к сети пунктуации
//! и слова, раскладку которых он исправил сам. Всё лежит в одном файле рядом
//! с настройками и никуда не отправляется.

use std::path::{Path, PathBuf};

use crate::marks::{self, Answer, END, GAP, MID, RIGHT, softmax};

/// Сколько пар слов и сколько слов помним.
const PAIRS: usize = 3000;
const WORDS: usize = 300;
/// Поправка больше этой уже решает всё, дальше растить незачем.
const LIMIT: f32 = 8.0;

/// Поправка к последнему слою: по строке на знак, в конце строки - сдвиг.
type Delta<const N: usize> = [[f32; MID + 1]; N];

/// Личная поправка для пары соседних слов. Сами слова не хранятся, только хэш.
#[derive(Clone, PartialEq, Debug)]
struct Pair {
    hash: u32,
    add: [f32; GAP],
}

#[derive(Clone, PartialEq, Debug)]
pub struct Learned {
    /// Не менять раскладку.
    pub keep: Vec<String>,
    /// Менять всегда: как набрано, в чужой раскладке.
    pub fix: Vec<String>,
    /// Сколько правок знаков учтено.
    pub marks: u32,
    pairs: Vec<Pair>,
    /// Английский, русский.
    gap: [Delta<GAP>; 2],
    end: [Delta<END>; 2],
}

impl Default for Learned {
    fn default() -> Self {
        Self {
            keep: Vec::new(),
            fix: Vec::new(),
            marks: 0,
            pairs: Vec::new(),
            gap: [[[0.0; MID + 1]; GAP]; 2],
            end: [[[0.0; MID + 1]; END]; 2],
        }
    }
}

fn pair_hash(left: &str, right: &str) -> u32 {
    let h =
        left.bytes().chain([0]).chain(right.bytes()).fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    h ^ h >> 15
}

fn shift<const N: usize>(d: &Delta<N>, a: &Answer<N>) -> [f32; N] {
    std::array::from_fn(|k| a.score[k] + d[k].iter().zip(&a.mid).map(|(w, x)| w * x).sum::<f32>() + d[k][MID])
}

/// Один шаг обучения: сдвигает ответ в похожих местах примерно на `rate`.
fn step<const N: usize>(d: &mut Delta<N>, a: &Answer<N>, slope: [f32; N], rate: f32) {
    let size = a.mid.iter().map(|x| x * x).sum::<f32>() + 1.0;
    for (row, g) in d.iter_mut().zip(slope) {
        for (w, x) in row.iter_mut().zip(a.mid.iter().chain([&1.0])) {
            // старое понемногу забывается
            *w = *w * 0.999 + rate * g * x / size;
        }
    }
}

/// Насколько каждую вероятность надо поднять, чтобы верным стал знак `right`.
fn slope<const N: usize>(p: [f32; N], right: usize) -> [f32; N] {
    std::array::from_fn(|k| f32::from(u8::from(k == right)) - p[k])
}

/// Слово, которое можно запомнить: только буквы. Пароли с цифрами и номера сюда не попадут.
fn storable(w: &str) -> bool {
    (2..=24).contains(&w.chars().count()) && w.chars().all(|c| c.is_alphabetic() || c == '-')
}

fn remember(list: &mut Vec<String>, w: String) {
    list.retain(|x| *x != w);
    if list.len() >= WORDS {
        list.remove(0);
    }
    list.push(w);
}

impl Learned {
    /// Вероятности: ничего, запятая, тире, конец предложения.
    pub fn gap(&self, left: &[&str], commas: &[bool], right: [&str; RIGHT], ru: bool) -> [f32; GAP] {
        let add = self.pair(left[left.len() - 1], right[0]);
        let s = shift(&self.gap[ru as usize], &marks::gap(left, commas, right, ru));
        softmax(std::array::from_fn(|k| s[k] + add[k]))
    }

    /// Вероятности: точка, вопрос, восклицание.
    pub fn end(&self, words: &[&str], ru: bool) -> [f32; END] {
        softmax(shift(&self.end[ru as usize], &marks::end(words, ru)))
    }

    fn pair(&self, left: &str, right: &str) -> [f32; GAP] {
        let h = pair_hash(left, right);
        self.pairs.iter().find(|p| p.hash == h).map_or([0.0; GAP], |p| p.add)
    }

    /// Между этими словами пользователь знак `class` убирал.
    pub fn refused(&self, left: &str, right: &str, class: usize) -> bool {
        let add = self.pair(left, right);
        add[0] - add[class] > 1.5
    }

    /// Пользователь показал, что в этом месте нужен знак `class` (0 - никакого).
    pub fn teach_gap(&mut self, left: &[&str], commas: &[bool], right: [&str; RIGHT], ru: bool, class: usize) {
        let mut g = slope(self.gap(left, commas, right, ru), class);
        if class == 0 {
            // знак могло поставить и правило, с которым сеть не согласна
            g[0] = g[0].max(0.6);
        }
        step(&mut self.gap[ru as usize], &marks::gap(left, commas, right, ru), g, 0.35);
        // лишний знак злит сильнее, чем пропущенный: от него отучаемся сразу
        let rate = if class == 0 { 3.0 } else { 1.8 };
        let hash = pair_hash(left[left.len() - 1], right[0]);
        let i = self.pairs.iter().position(|x| x.hash == hash);
        let mut pair = i.map_or(Pair { hash, add: [0.0; GAP] }, |i| self.pairs.remove(i));
        for (a, g) in pair.add.iter_mut().zip(g) {
            *a = (*a + rate * g).clamp(-LIMIT, LIMIT);
        }
        if self.pairs.len() >= PAIRS {
            self.pairs.remove(0);
        }
        self.pairs.push(pair);
        self.marks += 1;
    }

    /// То же для знака в конце: 0 - точка, 1 - вопрос, 2 - восклицание.
    pub fn teach_end(&mut self, words: &[&str], ru: bool, class: usize) {
        let g = slope(self.end(words, ru), class);
        step(&mut self.end[ru as usize], &marks::end(words, ru), g, 1.5);
        self.marks += 1;
    }

    pub fn is_empty(&self) -> bool {
        self.keep.is_empty() && self.fix.is_empty() && self.marks == 0
    }

    /// Не менять раскладку этого слова.
    pub fn keep_word(&mut self, w: &str) {
        let w = w.to_lowercase();
        self.fix.retain(|x| *x != w);
        if storable(&w) {
            remember(&mut self.keep, w);
        }
    }

    /// Менять раскладку этого слова всегда. `read` - что из него выходит.
    pub fn fix_word(&mut self, w: &str, read: &str) {
        let w = w.to_lowercase();
        self.keep.retain(|x| *x != w);
        if storable(read) {
            remember(&mut self.fix, w);
        }
    }

    /// Файл выученного лежит рядом с настройками.
    pub fn path(config: &Path) -> PathBuf {
        config.with_file_name("learned.txt")
    }

    pub fn load(config: &Path) -> Self {
        std::fs::read_to_string(Self::path(config)).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    pub fn save(&self, config: &Path) {
        let _ = std::fs::write(Self::path(config), self.render());
    }

    pub fn render(&self) -> String {
        let num = |x: &f32| ((x * 1000.0).round() as i32).to_string();
        let row = |r: &[f32]| r.iter().map(num).collect::<Vec<_>>().join(" ");
        let mut out = String::from("# Чему KeyboardFix научился. Можно удалить: программа начнёт заново.\r\n");
        for w in &self.keep {
            out += &format!("keep={w}\r\n");
        }
        for w in &self.fix {
            out += &format!("fix={w}\r\n");
        }
        if self.marks == 0 {
            return out;
        }
        out += &format!("marks={}\r\n", self.marks);
        for i in 0..2 {
            for r in &self.gap[i] {
                out += &format!("gap{i}={}\r\n", row(r));
            }
            for r in &self.end[i] {
                out += &format!("end{i}={}\r\n", row(r));
            }
        }
        for p in &self.pairs {
            out += &format!("pair={} {}\r\n", p.hash, row(&p.add));
        }
        out
    }

    pub fn parse(text: &str) -> Self {
        fn nums(v: &str) -> Vec<f32> {
            v.split(' ').map(|x| x.parse::<i32>().map_or(0.0, |x| x as f32 / 1000.0)).collect()
        }
        let mut me = Self::default();
        let (mut gap, mut end) = ([0; 2], [0; 2]);
        for line in text.lines() {
            let Some((k, v)) = line.trim_end().split_once('=') else { continue };
            let i = usize::from(k.ends_with('1'));
            let full = || nums(v).try_into().unwrap_or([0.0; MID + 1]);
            match k {
                "keep" if me.keep.len() < WORDS => me.keep.push(v.into()),
                "fix" if me.fix.len() < WORDS => me.fix.push(v.into()),
                "marks" => me.marks = v.parse().unwrap_or(0),
                "gap0" | "gap1" if gap[i] < GAP => {
                    me.gap[i][gap[i]] = full();
                    gap[i] += 1;
                }
                "end0" | "end1" if end[i] < END => {
                    me.end[i][end[i]] = full();
                    end[i] += 1;
                }
                "pair" if me.pairs.len() < PAIRS => {
                    let Some((hash, rest)) = v.split_once(' ') else { continue };
                    if let (Ok(hash), Ok(add)) = (hash.parse(), <[f32; GAP]>::try_from(nums(rest))) {
                        me.pairs.push(Pair { hash, add: add.map(|x| x.clamp(-LIMIT, LIMIT)) });
                    }
                }
                _ => {}
            }
        }
        me
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_after_restart() {
        let mut a = Learned::default();
        a.keep_word("Ghbd");
        a.keep_word("пароль1");
        a.fix_word("[jxe", "хочу");
        a.teach_gap(&["я", "купил", "хлеб"], &[false; 3], ["сыр", "и", "масло"], true, 1);
        a.teach_end(&["ну", "вот"], true, 2);
        let b = Learned::parse(&a.render());
        assert_eq!((&b.keep, &b.fix, b.marks), (&vec!["ghbd".to_string()], &vec!["[jxe".to_string()], 2));
        let ask = |l: &Learned| l.gap(&["я", "купил", "хлеб"], &[false; 3], ["сыр", "и", "масло"], true);
        assert!(ask(&a).iter().zip(ask(&b)).all(|(x, y)| (x - y).abs() < 0.01));
        assert_eq!(Learned::parse("мусор\npair=x\ngap0=1 2\nmarks=a"), Learned::default());
    }

    #[test]
    fn learns_marks() {
        let mut l = Learned::default();
        let left = ["он", "молодец"];
        let ask = |l: &Learned| l.gap(&left, &[false; 2], ["хотя", "и", "устал"], true);
        for _ in 0..3 {
            l.teach_gap(&left, &[false; 2], ["хотя", "и", "устал"], true, 0);
        }
        assert!(ask(&l)[1] < 0.3 && l.refused("молодец", "хотя", 1));
        for _ in 0..5 {
            l.teach_gap(&left, &[false; 2], ["хотя", "и", "устал"], true, 1);
        }
        assert!(ask(&l)[1] > 0.7 && !l.refused("молодец", "хотя", 1), "{:?}", ask(&l));
    }
}
