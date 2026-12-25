//! Определение языка слова: хеш-словарь + триграммы.
//!
//! Данные лежат в секции .rdata: ОС подгружает только тронутые страницы,
//! в куче не хранится ничего.

use crate::layout::swap;

struct Lang {
    dict: &'static [u8],
    pre: &'static [u8],
    tri: &'static [u8],
    size: usize,
}

static EN: Lang = Lang {
    dict: include_bytes!("../data/en.dict"),
    pre: include_bytes!("../data/en.pre"),
    tri: include_bytes!("../data/en.tri"),
    size: 27,
};
static RU: Lang = Lang {
    dict: include_bytes!("../data/ru.dict"),
    pre: include_bytes!("../data/ru.pre"),
    tri: include_bytes!("../data/ru.tri"),
    size: 33,
};

fn lang(ru: bool) -> &'static Lang {
    if ru { &RU } else { &EN }
}

fn norm(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'ё' => 'е',
        c => c,
    }
}

/// FNV-1a; обязан совпадать с tools/gen_data.py.
pub fn hash(word: &[char]) -> u32 {
    word.iter().fold(0x811C_9DC5, |h, &c| {
        let cp = norm(c) as u32;
        [cp & 255, (cp >> 8) & 255].iter().fold(h, |h: u32, b| (h ^ b).wrapping_mul(0x0100_0193))
    })
}

pub fn is_letter(c: char, ru: bool) -> bool {
    if ru { matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё') } else { c.is_ascii_alphabetic() }
}

/// Частотность слова: 0 - неизвестно, 15 - самые частые.
pub fn freq(word: &[char], ru: bool) -> u32 {
    if let [c] = word {
        let known = if ru { "аивкосуя" } else { "ai" };
        return if known.contains(norm(*c)) { 13 } else { 0 };
    }
    if word.contains(&'-') {
        return word.split(|&c| c == '-').map(|p| if p.is_empty() { 0 } else { freq(p, ru) }).min().unwrap_or(0);
    }
    // "it's", "don't", "we'll"
    if !ru && let Some(i) = word.iter().position(|&c| c == '\'') {
        let (head, tail) = (&word[..i], word[i + 1..].iter().flat_map(|c| c.to_lowercase()).collect::<String>());
        let stem = if tail == "t" { head.strip_suffix(&['n']).unwrap_or(head) } else { head };
        let known = ["s", "t", "m", "d", "ll", "re", "ve"].contains(&tail.as_str()) && !stem.is_empty();
        return if known { freq(head, ru).max(freq(stem, ru)) } else { 0 };
    }
    if !word.iter().all(|&c| is_letter(c, ru)) {
        return 0;
    }
    find(lang(ru).dict, word)
}

/// Частотность начала слова (3-5 букв): 0 - так не начинается ни одно слово.
fn prefix_freq(start: &[char], ru: bool) -> u32 {
    find(lang(ru).pre, start)
}

fn find(dict: &[u8], word: &[char]) -> u32 {
    let key = hash(word) >> 4;
    let at = |i: usize| u32::from_le_bytes([dict[i * 4], dict[i * 4 + 1], dict[i * 4 + 2], dict[i * 4 + 3]]);
    let (mut lo, mut hi) = (0, dict.len() / 4);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let v = at(mid);
        match (v >> 4).cmp(&key) {
            std::cmp::Ordering::Equal => return v & 15,
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
        }
    }
    0
}

/// Средняя "странность" слова: чем меньше, тем больше похоже на язык.
fn oddity(word: &[char], ru: bool) -> u32 {
    let l = lang(ru);
    let idx = |c: char| {
        let c = norm(c) as usize;
        if ru { c.wrapping_sub('а' as usize) + 1 } else { c.wrapping_sub('a' as usize) + 1 }
    };
    let (mut a, mut b, mut sum) = (0, idx(word[0]), 0u32);
    for i in 1..=word.len() {
        let c = word.get(i).map_or(0, |&c| idx(c));
        sum += u32::from(l.tri.get((a * l.size + b) * l.size + c).copied().unwrap_or(255));
        (a, b) = (b, c);
    }
    sum / word.len() as u32
}

/// Слово без знаков по краям.
pub fn core(word: &[char], ru: bool) -> &[char] {
    let Some(s) = word.iter().position(|&c| is_letter(c, ru)) else { return &[] };
    let e = word.iter().rposition(|&c| is_letter(c, ru)).unwrap_or(s);
    &word[s..=e]
}

/// Частые русские сокращения, совпадающие с английскими словами.
const KEEP_RU: [&str; 3] = ["вк", "руб", "ща"];

/// Знаки там, где в английском тексте их не бывает: "to`" - это "ещё".
fn odd_shape(raw: &[char]) -> bool {
    raw.iter().any(|c| "`[]~{}".contains(*c)) || raw.len() > 2 && ";,.:<>".contains(raw[0])
}

/// То же по первым буквам, пока слово ещё набирают. Строже, чем для целого
/// слова: в сомнительном случае решение подождёт пробела.
pub fn wrong_start(raw: &[char], ru: bool, confirmed: bool) -> bool {
    if !(3..=5).contains(&raw.len()) || raw[1..].iter().any(|c| c.is_uppercase()) {
        return false;
    }
    // "еру" - это и "the", и начало "ерунды"
    if raw.len() == 3 && raw.iter().flat_map(|c| c.to_lowercase()).eq("еру".chars()) {
        return false;
    }
    let conv: Vec<char> = raw.iter().map(|&c| swap(c, ru)).collect();
    if !conv.iter().all(|&c| is_letter(c, !ru)) {
        return false;
    }
    let orig = core(raw, ru);
    let known = if orig.len() == raw.len() {
        prefix_freq(raw, ru)
    } else if freq(orig, ru) > 0 && !odd_shape(raw) {
        return false; // "it.", "so," - слово со знаком
    } else {
        0
    };
    prefix_freq(conv.as_slice(), !ru) >= (known + 6).max(9) + if confirmed { 2 } else { 0 }
}

/// Набрано ли слово не в той раскладке. `confirmed` - предыдущее слово
/// в этой же раскладке было осмысленным, значит она, скорее всего, верная.
pub fn wrong_layout(raw: &[char], ru: bool, confirmed: bool) -> bool {
    if raw.iter().any(|c| c.is_numeric()) {
        return false;
    }
    let conv: Vec<char> = raw.iter().map(|&c| swap(c, ru)).collect();
    let edges = |c: &&char| !is_letter(**c, !ru);
    let (lead, tail) = (conv.iter().take_while(edges).count(), conv.iter().rev().take_while(edges));
    // "юхин" -> ".[by": так английские слова не начинаются и не кончаются
    let odd_edge = ru && (lead > 1 || lead == 1 && conv.len() < 5 || tail.into_iter().any(|&c| c == '['));
    let (orig, conv) = (core(raw, ru), core(&conv, !ru));
    if odd_edge {
        return false;
    }
    if conv.len() < 2 || !conv.iter().all(|&c| is_letter(c, !ru) || c == '-' || ru && c == '\'') {
        return false;
    }
    // camelCase, iPhone и подобное не трогаем
    let upper = orig.iter().filter(|c| c.is_uppercase()).count();
    let camel = upper > 0 && orig.iter().skip(1).any(|c| c.is_uppercase()) && orig.iter().any(|c| c.is_lowercase());
    if camel {
        return false;
    }
    let (fo, fc) = (freq(orig, ru), freq(conv, !ru));
    if fc > 0 {
        // короткие слова легко совпадают с аббревиатурами - требуем частотности
        // (">kz" - точно не английское, "eue" - нет такого слова)
        let least = match conv.len() {
            3 if !ru && raw.len() == 3 && odd_shape(raw) => 1,
            3 if !ru && fo == 0 && !confirmed => 6,
            0..=3 => 8,
            _ => 1,
        };
        if fc < least {
            return false;
        }
        if ru && KEEP_RU.contains(&orig.iter().collect::<String>().to_lowercase().as_str()) {
            return false;
        }
        if odd_shape(raw) && !ru {
            return true;
        }
        // "шею" -> "it.": русское слово против английского со знаком
        if ru && fo > 0 && conv.len() < raw.len() {
            return false;
        }
        return fo == 0 || fc >= fo + if confirmed { 8 } else { 3 };
    }
    let plain = |w: &[char], ru| w.iter().all(|&c| is_letter(c, ru));
    fo == 0
        && !orig.is_empty()
        && !confirmed
        && conv.len() >= 5
        && upper < 2
        && plain(orig, ru)
        && plain(conv, !ru)
        && oddity(conv, !ru) + 24 < oddity(orig, ru)
        && oddity(conv, !ru) < 40
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong(w: &str, ru: bool) -> bool {
        wrong_layout(&w.chars().collect::<Vec<_>>(), ru, false)
    }

    #[test]
    fn detects() {
        for w in ["ghbdtn", "yt", "rfr", "to`", "dct", ";len", "[jhjij", "k.,jq", "xnj-nj", "ghbdtn?"] {
            assert!(wrong(w, false), "{w}");
        }
        for w in ["руддщ", "еру", "цщкв", "црфе", "зкщпкфь", "шеэы", "вщтэе", "цуэдд", "Шэь"]
        {
            assert!(wrong(w, true), "{w}");
        }
    }

    #[test]
    fn keeps() {
        for w in ["hello", "the", "vk.com", "[ok]", "npm", "myVar", "rust", "github", "a1b2", "C:\\dir", "wasd"] {
            assert!(!wrong(w, false), "{w}");
        }
        // одни знаки, которые в другой раскладке - буквы: раньше здесь была паника
        assert!(!wrong(";',.[]", false));
        for w in ["привет", "вк", "шею", "что-то", "ещё", "руб", "спб", "ахах", "поэт", "поэма", "дуэт", "каноэ", "юхин", "ща"]
        {
            assert!(!wrong(w, true), "{w}");
        }
    }
}
