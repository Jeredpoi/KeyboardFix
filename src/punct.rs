//! Правила пунктуации. Принцип: лучше пропустить запятую, чем поставить лишнюю.

use crate::learn::Learned;
use crate::marks::{LAST, PENDING, RIGHT};

/// Слово предложения.
pub struct Tok {
    /// Без знаков по краям, в нижнем регистре, ё -> е.
    pub text: String,
    /// После слова нет знаков - туда можно поставить запятую.
    pub open: bool,
}

fn has(set: &str, w: &str) -> bool {
    set.split(' ').any(|x| x == w)
}

fn starts(set: &str, w: &str) -> bool {
    set.split(' ').any(|p| w.starts_with(p))
}

const CONJ: &str = "и а но или да либо";
const PREP: &str = "в во на с со о об обо из от к ко по за до у для при через без под над между про после среди \
    из-за из-под вокруг возле около внутри напротив благодаря согласно вопреки";
const PRONOUN: &str = "я ты он она оно мы вы они это";
/// После этих слов начинается придаточное.
const KNOW: &str = "дума подума знаю знаеш знает знаем знал узнал понял поним сказал скажи говор вижу видиш видел кажется казалось надею надеем уверен помню помниш слышал слышу счита верю пишет пишут написал оказал оказыв понятно ясно боюсь чувств странно решил обеща предполаг сообщ ответил объясн заметил доказ призна подтверд напомн забыл выясн спрос спраши интересно посмотр";
const KNOW_EXACT: &str = "рад рада рады жаль жалко хорошо плохо здорово круто важно приятно видно";
/// С этими словами "как" - уже придаточное, а не сравнение.
const KNOW_HOW: &str = "знаю знаеш знает знал поним понял помню помниш";
const INTRO: &str = "кстати наверное наверно конечно например пожалуйста во-первых во-вторых в-третьих по-моему по-твоему безусловно разумеется видимо";
/// Вводные только в начале: "короче, пошли", но "стало короче и проще".
const INTRO_FIRST: &str = "итак короче впрочем ладно ура ого ой";
const HELLO: &str = "привет здравствуйте здравствуй приветствую";
/// "привет маме", "привет ещё раз" - это не обращение.
const NOT_NAME: &str = "всем всех вам вас тебе тебя от из с со в и на по еще снова опять большой огромный пламенный \
    передай передавай передавайте маме папе жене мужу семье родителям сестре брату друзьям";
/// После них "потому что", "так что", "чтобы" не отделяется или запятая стоит в другом месте.
const TIGHT: &str = "не вот именно только лишь просто хотя даже ну это все может возможно наверное наверно видимо типа особенно";
const DO: &str = "сдела делай делат получи вышло случи устро было";
const ASK: &str = "что как где куда откуда почему зачем кто сколько когда какой какая какое какие какую каким";
/// После них "когда" - точно придаточное, а не вопрос: "мама когда придёт".
const WHEN: &str = "позвони звони звоните позвоните напиши напишите пиши пишите скажи скажите сообщи сообщите маякни \
    приходи приходите приезжай приезжайте люблю нравится ненавижу бесит момент времена день тогда раз случаи";
/// "книга, одна из которых": запятая перед числом, а не перед "из".
const PART: &str = "один одна одно одного одной одном одним одну оба обе две два три четыре пять многие многих часть \
    большинство половина несколько некоторые каждый каждая каждое любой любая никто ни кто первый первая второй вторая последний последняя";

fn know(w: &str) -> bool {
    starts(KNOW, w) || has(KNOW_EXACT, w)
}

/// Номера слов, после которых нужна запятая. Смотрит только на конец
/// предложения: предыдущие слова уже проверены.
fn commas(t: &[Tok]) -> Vec<usize> {
    let mut out = Vec::new();
    let n = t.len();
    if n < 2 || t[n - 1].text.is_empty() {
        return out;
    }
    let w = t[n - 1].text.as_str();
    let p = t[n - 2].text.as_str();
    // слово перед предыдущим и ещё одно
    let pp = if n >= 3 { t[n - 3].text.as_str() } else { "" };
    let ppp = if n >= 4 { t[n - 4].text.as_str() } else { "" };
    let mut before = |i: usize| {
        if i > 0 && t[i - 1].open && !out.contains(&(i - 1)) {
            out.push(i - 1);
        }
    };

    // Вводные: ясно, что слово вводное, только когда набрано следующее.
    if (has(INTRO, p) || n == 2 && has(INTRO_FIRST, p))
        && t[n - 2].open
        && !has("же и или а но да нет говоря бы", w)
        && !has("а ну не очень как собой", pp)
        && !(starts("по-", p) && has("будет сделай сделаем вышло", pp))
    {
        before(n - 1);
        // "сделай, пожалуйста, чай", но "что, конечно, ..." тоже верно
        before(n - 2);
    }
    // "путь к счастью лежит" - не вводное
    if n >= 3 && pp == "к" && (p == "сожалению" || has("счастью несчастью", p) && (n == 3 || has(CONJ, ppp))) && !has("и или", w)
    {
        before(n - 1);
        before(n - 3);
    }
    if pp == "если" && p == "честно" && w != "говоря" {
        before(n - 1);
        before(n - 3);
    }
    if n == 2 && has(HELLO, p) && !has(NOT_NAME, w) {
        before(1);
    }
    if n == 2 && p == "нет" && has("я ты мы вы он она они спасибо не", w) || n == 2 && p == "да" && has("конечно спасибо", w)
    {
        before(1);
    }
    // "хотя бы" - частица, поэтому ждём следующее слово
    if n >= 3 && p == "хотя" && w != "бы" && !has(CONJ, pp) {
        before(n - 2);
    }
    // Придаточное из одного слова не отделяется ("не знаю где"), поэтому тоже
    // ждём. "Бог знает что" и "знаю как минимум" - не придаточные.
    if n >= 3 && has(ASK, p) && !has("нибудь либо то ли бы угодно попало", w) && !has("бог черт хрен фиг хер хз", ppp)
    {
        let clause = match p {
            // "знаешь что, пошли"
            "что" => (know(pp) || pp == "том") && !(n == 3 && starts("знаеш знает", pp)),
            "как" => starts(KNOW_HOW, pp) && !has("минимум максимум раз будто всегда обычно правило никто свои и", w),
            "когда" => starts(KNOW, pp) || has(WHEN, pp),
            _ => starts(KNOW, pp),
        };
        if clause {
            before(n - 2);
        }
    }
    // "больше чем 10" и "не раньше чем в пять" - без сравнения, без запятой
    if n >= 3
        && p == "чем"
        && pp != "не"
        && ppp != "не"
        && !w.starts_with(|c: char| c.is_numeric())
        && !has("на в уверен уверена уверены достаточно половина половину", w)
        && (has("больше меньше лучше хуже позже дороже дешевле выше ниже ближе чаще реже старше младше проще легче", pp)
            || pp.ends_with("ее") && pp.chars().count() > 5)
    {
        before(n - 2);
    }
    if n >= 3 && starts("которы котора которо котору", p) && !has("час часу раз день", w) {
        // "имя которого", "с помощью которой": запятая не здесь
        let genitive = has("которого которой которых", p);
        if has(PREP, pp) {
            if !has(CONJ, ppp) && !has(PART, ppp) && !ppp.starts_with(|c: char| c.is_numeric()) {
                before(n - 3);
            }
        } else if !has(CONJ, pp)
            && !has("не уже вот это сейчас помощью", pp)
            && !has(PART, pp)
            && (!genitive || has("человек человека людей люди тот того ту те тех та", pp))
        {
            before(n - 2);
        }
    }

    match w {
        "но" if !has("и а но ну одно никаких", p) => before(n - 1),
        "зато" if !has("и а но", p) => before(n - 1),
        // "витамин а", "от а до я", "5 а класс" - это буква
        "а" if !has("и а но ну не да от", p)
            && !starts("букв витамин групп класс категори вариант пункт точк корпус подъезд", p)
            && !p.starts_with(|c: char| c.is_numeric()) =>
        {
            before(n - 1);
        }
        "что" if p == "потому" && !has(CONJ, pp) && !has(TIGHT, pp) => before(n - 2),
        // "сделай так, что никто не заметит" - а не "сделай, так что"
        "что" | "как" if p == "так" && !has(CONJ, pp) && !has(TIGHT, pp) && !has("точно почти как", pp) && !starts(DO, pp) =>
        {
            before(n - 2);
        }
        "есть" if p == "то" && !has(CONJ, pp) && !has("что если ну не", pp) => before(n - 2),
        "чтобы" | "чтоб" if !has(CONJ, p) && !has(TIGHT, p) && !has("того тому то как бы", p) && !(n == 2 && p == "нет") =>
        {
            before(n - 1);
        }
        "если"
            if !has(CONJ, p)
                && !has(PRONOUN, p)
                && !has(
                    "что чтобы даже только лишь как так ну то особенно просто не вот же чем бы ведь хотя типа кроме разве",
                    p,
                ) =>
        {
            before(n - 1);
        }
        "поскольку" | "ибо" if !has(CONJ, p) && !has("постольку не", p) => before(n - 1),
        _ => {}
    }
    out
}

/// Знак в конце предложения.
pub fn end_mark(t: &[Tok], ru: bool, my: &Learned) -> char {
    let w = plain(t);
    let [_, ask, shout] = my.end(&w, ru);
    match asks(t) {
        true if ask > 0.2 => '?',
        // "кто-то звонил" - чаще рассказ
        _ if ask > if w.first().is_some_and(|w| w.ends_with("-то")) { 0.8 } else { 0.55 } => '?',
        _ if shout > 0.6 || shouts(&w) => '!',
        _ => '.',
    }
}

/// Поздравления и возгласы.
fn shouts(w: &[&str]) -> bool {
    let at = |i: usize| w.get(i).copied().unwrap_or("");
    match at(0) {
        "ура" | "поздравляю" | "поздравляем" | "ого" | "браво" => true,
        "с" => has("днем новым праздником рождеством наступающим наступившим годовщиной юбилеем", at(1)) && w.len() < 6,
        "какой" | "какая" | "какое" | "какие" => {
            has("ужас кошмар бред красота прелесть жесть молодец кайф позор", at(1))
        }
        "congratulations" | "congrats" => true,
        "happy" | "merry" => has("birthday new christmas anniversary holidays", at(1)) && w.len() < 6,
        "удачи" | "спокойной" | "счастливого" => w.len() < 5,
        _ => false,
    }
}

fn plain(t: &[Tok]) -> Vec<&str> {
    t.iter().map(|x| x.text.as_str()).filter(|x| !x.is_empty()).collect()
}

/// Вопрос, в котором нет сомнений: "?" можно поставить без спроса.
pub fn sure_question(t: &[Tok], ru: bool, my: &Learned) -> bool {
    let last = t.last().map_or("", |x| x.text.as_str());
    !has(PREP, last) && !has(CONJ, last) && my.end(&plain(t), ru)[1] > 0.9
}

/// Что стоит на месте слов, которых ещё нет.
fn wait(done: bool) -> &'static str {
    if done { LAST } else { PENDING }
}

/// Начинает ли последнее слово новую фразу.
pub fn new_sentence(t: &[Tok], ru: bool, done: bool, my: &Learned) -> bool {
    let w = plain(t);
    let Some((r1, left)) = w.split_last() else { return true };
    let p = my.gap(left, &vec![false; left.len()], [r1, wait(done), wait(done)], ru);
    p[3] > 0.6 && !has(PREP, r1)
}

/// Слова после промежутка `i`.
pub fn right<'a>(w: &[&'a str], i: usize, done: bool) -> [&'a str; RIGHT] {
    std::array::from_fn(|k| w.get(i + 1 + k).copied().unwrap_or(wait(done)))
}

/// Знаки после слов: (номер слова, знак). '-' - дефис вместо пробела.
/// Смотрит на три последних промежутка: остальные уже проверены.
pub fn punctuation(t: &[Tok], ru: bool, done: bool, my: &Learned) -> Vec<(usize, char)> {
    let mut out: Vec<(usize, char)> = Vec::new();
    if ru {
        out.extend(hyphen(t, done).map(|i| (i, '-')));
        let next = |i: usize| t[i + 1..].iter().find(|x| !x.text.is_empty()).map_or("", |x| &x.text);
        out.extend(commas(t).into_iter().filter(|&i| !my.refused(&t[i].text, next(i), 1)).map(|i| (i, ',')));
    }
    // между словами могло стоять тире
    let word: Vec<usize> = (0..t.len()).filter(|&i| !t[i].text.is_empty()).collect();
    let w = plain(t);
    let n = w.len();
    for i in n.saturating_sub(4)..n.saturating_sub(1) {
        let at = word[i];
        let known = i + 2 < n || done;
        if !t[at].open || word[i + 1] != at + 1 || out.iter().any(|x| x.0 == at) || out.contains(&(at.wrapping_sub(1), '-')) {
            continue;
        }
        let letters = |w: &str| w.chars().all(|c| c.is_alphabetic() || "-'".contains(c));
        // рядом с адресами и командами знаков не ставим
        if [i, i + 1, i + 2].into_iter().filter_map(|k| w.get(k)).any(|x| !letters(x) && !x.chars().all(|c| c.is_numeric())) {
            continue;
        }
        let commas: Vec<bool> = word[..=i].iter().map(|&j| !t[j].open).collect();
        let p = my.gap(&w[..=i], &commas, right(&w, i, done), ru);
        let need = p[1] + p[3];
        if fixed_phrase(&w[..=i], w[i + 1], w.get(i + 2).copied().unwrap_or("")) {
            continue;
        }
        let c = if p[3] > 0.93 && known && letters(w[i]) && letters(w[i + 1]) {
            end_mark(&t[..=at], ru, my)
        } else if p[1] > p[3] && need > if known { 0.68 } else { 0.88 } {
            ','
        } else if p[2] > 0.85 && known {
            '—'
        } else {
            continue;
        };
        out.push((at, c));
    }
    out
}

/// Устойчивые обороты, внутри которых знака нет.
fn fixed_phrase(left: &[&str], r1: &str, r2: &str) -> bool {
    let at = |i: usize| left.len().checked_sub(i + 1).map_or("", |i| left[i]);
    let digit = |w: &str| w.starts_with(|c: char| c.is_numeric());
    // "ну так что идём", "ну то есть ты не придёшь", "путь к счастью лежит"
    if at(2) == "ну" && (at(1) == "так" && at(0) == "что" || at(1) == "то" && at(0) == "есть")
        || left.len() > 2 && at(1) == "к" && has("счастью несчастью", at(0))
        || r1 == "к" && has("счастью несчастью", r2)
        || digit(r1) && !digit(at(0))
        || has("подожди подождите", at(0)) && has("минут минуты минуту секунд секунды секунду", r2)
        || left == ["see"]
        // "is it open"
        || has("is are do does did can will was were", at(1)) && has("i you we they he she it", at(0)) && left.len() < 6
    {
        return true;
    }
    match r1 {
        "etc" => true,
        "где" | "куда" | "кто" | "как" | "когда" | "зачем" | "почему" | "сколько"
            if at(0) == "знает" && has("черт бог хрен фиг хз", at(1)) =>
        {
            true
        }
        // "знаю как минимум три" - ждём следующее слово
        "как" => r2.is_empty() || has("минимум максимум раз будто всегда обычно правило бы", r2),
        "чтобы" => {
            has("того тому", at(0)) && has("вместо для ради помимо кроме", at(1))
                || at(0) == "то" && at(1) == "не"
                || has("просто только лишь", at(0))
        }
        "вообще" => true,
        "чем" => at(1) == "не" || r2.is_empty() || digit(r2) || has("уверен уверена", r2),
        "но" => at(0) == "одно",
        // "да я и сам не знаю"
        "я" | "ты" | "он" | "она" | "мы" | "вы" | "они" => left == ["да"] && (r2.is_empty() || has("и же бы", r2)),
        "что" => has("черт бог хрен фиг хз", at(1)) && at(0) == "знает",
        "то" => r2 == "есть" && has("ну а", at(0)),
        // "мама когда вернётся" - вопрос, а не придаточное
        "когда" => left.len() == 1 && !know(at(0)) && !has(WHEN, at(0)),
        _ => false,
    }
}

/// "кто то", "из за", "по русски": слово, после которого вместо пробела нужен дефис.
fn hyphen(t: &[Tok], done: bool) -> Option<usize> {
    const WHO: &str = "кто кого кому кем ком что чего чему чем какой какая какое какие какого каких какому каким какую какими \
        где куда откуда когда почему зачем как чей чья чье чьи сколько";
    let n = t.len();
    let at = |i: usize| n.checked_sub(i + 1).map_or("", |i| t[i].text.as_str());
    let open = |i: usize| n > i && t[n - i - 1].open;
    let (w, p) = (at(0), at(1));
    let now = match w {
        "нибудь" => has(WHO, p),
        "за" | "под" => p == "из",
        "первых" | "вторых" => p == "во",
        "третьих" | "четвертых" => p == "в",
        "таки" => has("все опять так", p),
        _ => p == "по" && w.chars().count() > 5 && (w.ends_with("ски") || w.ends_with("цки")),
    };
    if now && open(1) {
        return Some(n - 2);
    }
    // "что то, что ты просил" и "по моему мнению" пишутся раздельно - ждём следующее слово
    if done && w == "то" && has(WHO, p) && !has("что как чем чего сколько", p) && open(1) {
        return Some(n - 2);
    }
    let (m, k) = (p, at(2));
    let later = match m {
        "то" => has(WHO, k) && !has("что как где чем кто кого самое же есть место ли", w),
        "моему" | "твоему" => {
            k == "по" && has("я ты он она мы вы они это не уже там тут очень надо нужно лучше все просто так тебе", w)
        }
        _ => false,
    };
    (later && open(2)).then(|| n - 3)
}

/// Похоже ли на вопрос по первым словам.
fn asks(t: &[Tok]) -> bool {
    let skip = "а и ну но так да ок привет здравствуйте кстати слушай hi hey hello ok so and but";
    let Some(first) = t.iter().position(|x| !has(skip, &x.text)) else { return false };
    let mut t = &t[first..];
    // "подскажите, пожалуйста, как пройти"
    if has("подскажите подскажи скажите скажи", &t[0].text) {
        let polite = usize::from(t.get(1).is_some_and(|x| x.text == "пожалуйста"));
        if t.get(1 + polite).is_some_and(|x| has(ASK, &x.text)) && t.len() > 2 + polite {
            t = &t[1 + polite..];
        }
    }
    let w = t[0].text.as_str();
    let next = t.get(1).map_or("", |x| x.text.as_str());
    let comma = t[..t.len() - 1].iter().any(|x| !x.open);
    // "кто не работает, тот не ест"
    let pair = t[1..].iter().any(|x| has("тот та те тому того там туда оттуда то", &x.text));
    // "вряд ли", "то ли ... то ли" - не вопрос
    let li = t.iter().take(3).zip(t.iter().skip(1)).any(|(a, b)| b.text == "ли" && !has("вряд едва чуть мало то", &a.text));
    let ask = match w {
        "неужели" | "разве" | "почему" | "зачем" => true,
        "где" | "куда" | "откуда" | "кто" | "сколько" | "чей" | "чья" | "чье" | "чьи" => {
            !pair && !has("бы угодно попало", next)
        }
        "какой" | "какая" | "какое" | "какие" => {
            !pair && !has("бы же угодно ужас кошмар бред красота прелесть жесть молодец кайф позор ты вы он она", next)
        }
        "что" => !comma && !pair && !has("бы ж касается угодно попало", next),
        // "как я устал", "как всегда", "как скажешь" - не вопрос
        "как" => {
            !comma
                && has(
                    "дела ты вы это там он она они мне нам тебя тебе вас вам его ее их зовут сделать быть думаешь думаете \
                     считаешь можно настроение жизнь успехи прошел прошла прошло прошли называется работает пройти доехать \
                     добраться попасть поживаешь поживаете лучше",
                    next,
                )
        }
        "когда" => !comma && t.len() <= 4 && next != "я",
        "ты" | "вы" => !comma && has("где кто куда что почему зачем откуда", next),
        // "what a day", "how it works" - утверждения
        "what" | "where" | "why" | "who" | "how" | "which" | "whose" => {
            !has("a an i i'm you we they he she it", next) && !(w == "which" && has("is means", next))
        }
        "when" => !comma && has("do does did is are was were will can could should would have has", next),
        "do" | "did" | "have" => !comma && t.len() > 2 && has("i you we they he she anyone", next),
        "does" | "is" | "are" | "am" | "was" | "were" | "can" | "could" | "will" | "would" | "should" | "has" => {
            !comma
                && t.len() > 2
                && has("i you we they he she anyone there it this that the your my his her our these those", next)
        }
        _ => false,
    };
    ask || li
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Прогоняет фразу слово за словом, как при наборе.
    fn run(s: &str) -> String {
        let mut words: Vec<String> = Vec::new();
        for w in s.split(' ') {
            words.push(w.into());
            let toks: Vec<Tok> =
                words.iter().map(|w| Tok { text: w.trim_end_matches(',').to_lowercase(), open: !w.ends_with(',') }).collect();
            for i in commas(&toks) {
                words[i].push(',');
            }
        }
        words.join(" ")
    }

    #[test]
    fn puts_commas() {
        for want in [
            "я думаю, что ты прав",
            "я не пришел, потому что болел",
            "дом, в котором я живу",
            "человек, который смеется",
            "привет, как дела",
            "ты, конечно, прав",
            "кстати, я завтра приду",
            "позвони, если сможешь",
            "я хотел, но не смог",
            "это лучше, чем вчера",
            "сделай, пожалуйста, чай",
            "я приду, чтобы помочь",
            "он пошел, хотя устал",
            "я устал, так что пойду",
            "к сожалению, я занят",
            "не знаю, как это сделать",
            "дело в том, что я занят",
            "напиши, когда будешь дома",
            "причина, из-за которой я ушел",
            "кстати, если хочешь приходи",
            "спроси, где он живет",
        ] {
            assert_eq!(run(&want.replace(',', "")), want);
        }
    }

    #[test]
    fn no_extra_commas() {
        for s in [
            "ты что делаешь",
            "хотя бы один раз",
            "дай хотя бы один",
            "для того чтобы жить",
            "потому что я так хочу",
            "а ты когда придешь",
            "ну и что теперь",
            "даже если он придет",
            "и если он придет",
            "конечно же он придет",
            "ни за что не пойду",
            "привет всем",
            "как только он придет",
            "не знаю где",
            "мама когда придет",
            "имя которого я забыл",
            "я если что позвоню",
            "нет чтобы помочь",
            "скажи что нибудь",
            "две из которых мои",
            "очень кстати пришлось",
            "кстати говоря он прав",
        ] {
            assert_eq!(run(s), s);
        }
    }

    #[test]
    fn marks() {
        let m = |s: &str| {
            asks(&s.split(' ').map(|w| Tok { text: w.trim_end_matches(',').into(), open: !w.ends_with(',') }).collect::<Vec<_>>())
        };
        assert!(m("как дела"));
        assert!(m("привет, как дела"));
        assert!(!m("когда я пришел, он спал"));
        assert!(!m("я думаю"));
        assert!(m("знаешь ли ты"));
        assert!(m("where are you"));
        for s in [
            "вряд ли он придет",
            "как я устал",
            "кто не с нами, тот против",
            "какой ужас",
            "have a nice day",
            "should be fine now",
            "when I was young",
            "what a day",
            "do not touch this",
        ] {
            assert!(!m(s), "{s}");
        }
        for s in ["какой фильм смотрел", "сколько стоит билет", "кто идет", "ты где", "can you help me", "а почему нет"]
        {
            assert!(m(s), "{s}");
        }
    }
}
