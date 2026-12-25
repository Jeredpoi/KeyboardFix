//! Готовит примеры для `tools/train.py` и проверяет готовую сеть.
//! `train dump ru выход корпус...` и `train test ru корпус...`
//! Корпус - одно предложение в строке. Каждая 50-я тысяча строк в обучение не идёт; для `test` их вырезают в отдельный файл.
use keyboardfix::marks::*;
use std::io::{BufRead, BufReader, BufWriter, Write};

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// Предложение: слова, знаки после них (0 - ничего, 1 - запятая, 2 - тире, 9 - не учить), концовка (0 . 1 ? 2 ! 9 нет).
pub struct Sent {
    w: Vec<String>,
    m: Vec<u8>,
    end: u8,
}

fn parse(line: &str, ru: bool) -> Option<Sent> {
    let line = line.trim().trim_start_matches(['-', '–', '—', ' ', '"', '«', '…', '.']).trim_end_matches(['"', '»', ' ']);
    if line.contains(['[', ']', '(', ')', '{', '}', '♪', '#', '<', '>', '*', '/', '|', '_', '=', '@']) {
        return None;
    }
    let mut s = Sent { w: vec![], m: vec![], end: 9 };
    for t in line.split_whitespace() {
        let core = t.trim_matches(|c: char| !c.is_alphanumeric());
        if core.is_empty() {
            if let Some(m) = s.m.last_mut() {
                *m = if t.contains(['-', '–', '—']) { 2 } else { 9 };
            }
            continue;
        }
        let i = t.rfind(core)?;
        let after = &t[i + core.len()..];
        let word: String = core.to_lowercase().replace('ё', "е");
        let word = if word.starts_with(|c: char| c.is_numeric()) { "0".into() } else { word };
        let has = |x: &[char]| after.contains(x);
        s.w.push(word);
        s.m.push(match () {
            _ if has(&['?']) => 11,
            _ if has(&['!']) => 12,
            _ if has(&['.', ';', '…']) => 10,
            _ if has(&[',']) => 1,
            _ if has(&['—', '–', '-']) => 2,
            _ if after.is_empty() || after.chars().all(|c| "\"»'".contains(c)) => 0,
            _ => 9,
        });
    }
    if s.w.is_empty() || s.w.len() > 40 {
        return None;
    }
    let letters = |a, b| {
        line.chars()
            .filter(|c| (a..=b).contains(&c.to_ascii_lowercase()) || (a..=b).contains(&c.to_lowercase().next().unwrap()))
            .count()
    };
    let (cyr, lat) = (letters('а', 'я'), letters('a', 'z'));
    let upper = line.chars().filter(|c| c.is_uppercase()).count();
    if (if ru { lat > 0 || cyr < 2 } else { cyr > 0 || lat < 2 }) || upper * 2 > cyr + lat + 2 {
        return None;
    }
    let last = s.m.last_mut().unwrap();
    s.end = if *last >= 10 { *last - 10 } else { 9 };
    *last = 9;
    // знак конца внутри строки ("г. Москва", "Да. Нет.") - неясно, не учим
    s.m.iter_mut().filter(|m| **m >= 10).for_each(|m| *m = 9);
    Some(s)
}

/// Точность и полнота для порогов.
fn report(name: &str, class: usize, r: &[(f32, bool)]) {
    let total = r.iter().filter(|x| x.1).count();
    print!("{name} класс {class} (всего {total}):");
    for t in [0.5, 0.6, 0.7, 0.8, 0.85, 0.9, 0.95, 0.98] {
        let (n, ok) = r.iter().filter(|x| x.0 >= t).fold((0, 0), |a, x| (a.0 + 1, a.1 + x.1 as usize));
        print!("  {t}: {:.1}/{:.1}", 100.0 * ok as f64 / n.max(1) as f64, 100.0 * ok as f64 / total.max(1) as f64);
    }
    println!();
}

fn main() {
    let mut args = std::env::args().skip(1);
    let test = args.next().unwrap() == "test";
    let ru = args.next().unwrap() == "ru";
    let mut files = (!test).then(|| {
        let out = args.next().unwrap();
        ["gap", "end"].map(|x| BufWriter::new(std::fs::File::create(format!("{out}.{x}")).unwrap()))
    });
    let mut rng = Rng(88172645463325252);
    // [ожидание следующего слова, слово известно][класс]
    let mut rg: [[Vec<(f32, bool)>; GAP]; 2] = Default::default();
    let mut re: [Vec<(f32, bool)>; END] = Default::default();
    for path in args {
        let mut prev: Option<Sent> = None;
        for (n, line) in BufReader::new(std::fs::File::open(path).unwrap()).lines().enumerate() {
            let s = if test || n / 1000 % 50 != 0 { line.ok().and_then(|l| parse(&l, ru)) } else { None };
            let (Some(p), Some(s)) = (std::mem::replace(&mut prev, s), &prev) else { continue };
            let w: Vec<&str> = p.w.iter().map(|x| x.as_str()).collect();
            let next = |i: usize| w.get(i).copied().or_else(|| s.w.get(i - w.len()).map(|x| x.as_str())).unwrap_or(LAST);
            // часть предложений - как у тех, кто запятых не ставит
            let bare = rng.below(5) == 0;
            let commas: Vec<bool> = p.m.iter().map(|&m| !bare && matches!(m, 1 | 2)).collect();
            for i in 0..w.len() {
                let y = if i + 1 < w.len() {
                    p.m[i]
                } else if p.end == 9 {
                    9
                } else {
                    3
                };
                if y == 9 {
                    continue;
                }
                // сколько слов справа уже видно: чаще всего программа решает сразу
                let seen = [1, 1, 1, 2, 2, 2, 3, 3, 3, 3][rng.below(10) as usize];
                // фраза могла на этом и закончиться
                let done = rng.below(2) == 0;
                let right: [&str; RIGHT] = std::array::from_fn(|k| match i + 1 + k {
                    _ if k >= 1 && done && i + 1 < w.len() && i + 1 + k >= w.len() => LAST,
                    _ if k >= seen => PENDING,
                    j => next(j),
                });
                let pending = right[1] == PENDING;
                // запятая в самом промежутке - это и есть ответ
                let mut known = commas[..=i].to_vec();
                known[i] = false;
                if let Some([f, _]) = &mut files {
                    let x = gap_input(&w[..=i], &known, right, ru);
                    x.ids.iter().flatten().for_each(|v| f.write_all(&v.to_le_bytes()).unwrap());
                    f.write_all(&x.count).unwrap();
                    f.write_all(&x.flags.to_le_bytes()).unwrap();
                    f.write_all(&[y]).unwrap();
                } else {
                    let q = softmax(gap(&w[..=i], &known, right, ru).score);
                    (1..GAP).for_each(|k| rg[!pending as usize][k].push((q[k], k == y as usize)));
                }
            }
            if p.end == 9 {
                continue;
            }
            if let Some([_, f]) = &mut files {
                let mut row = [[0u16; 2]; END_WORDS + 4];
                w.iter().take(END_WORDS).enumerate().for_each(|(i, x)| row[i] = id(x));
                (0..4).for_each(|i| row[END_WORDS + i] = id(if i < w.len() { w[w.len() - 1 - i] } else { "" }));
                row.iter().flatten().for_each(|v| f.write_all(&v.to_le_bytes()).unwrap());
                f.write_all(&[w.len().min(255) as u8, p.end]).unwrap();
            } else {
                let q = softmax(end(&w, ru).score);
                (0..END).for_each(|k| re[k].push((q[k], k == p.end as usize)));
            }
        }
    }
    if test {
        for (m, name) in ["рано", "после"].iter().enumerate() {
            (1..GAP).for_each(|k| report(name, k, &rg[m][k]));
        }
        (0..END).for_each(|k| report("конец", k, &re[k]));
    }
}
