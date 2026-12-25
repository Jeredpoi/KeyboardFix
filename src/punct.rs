//! Правила пунктуации. Принцип: лучше пропустить запятую, чем поставить лишнюю.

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
const PREP: &str = "в во на с со о об из от к ко по за до у для при через без под над между про после среди";
const PRONOUN: &str = "я ты он она оно мы вы они это";
/// После этих слов начинается придаточное.
const KNOW: &str = "дума подума знаю знаеш знает знаем знал узнал понял поним сказал скажи говор вижу видиш видел кажется казалось надею надеем уверен помню помниш слышал слышу счита верю пишет пишут написал оказал оказыв понятно ясно боюсь чувств странно решил обеща предполаг сообщ ответил объясн заметил доказ призна подтверд напомн забыл выясн";
const KNOW_EXACT: &str = "рад рада рады жаль хорошо плохо здорово круто важно приятно видно";
const INTRO: &str = "кстати наверное наверно конечно например пожалуйста во-первых во-вторых в-третьих по-моему по-твоему итак безусловно разумеется видимо короче впрочем";
const HELLO: &str = "привет здравствуйте здравствуй приветствую";

fn know(w: &str) -> bool {
    starts(KNOW, w) || has(KNOW_EXACT, w)
}

/// Номера слов, после которых нужна запятая. Смотрит только на конец
/// предложения: предыдущие слова уже проверены.
pub fn commas(t: &[Tok]) -> Vec<usize> {
    let mut out = Vec::new();
    let n = t.len();
    if n < 2 {
        return out;
    }
    let w = t[n - 1].text.as_str();
    let p = t[n - 2].text.as_str();
    // слово перед предыдущим
    let pp = if n >= 3 { t[n - 3].text.as_str() } else { "" };
    let mut before = |i: usize| {
        if i > 0 && t[i - 1].open && !out.contains(&(i - 1)) {
            out.push(i - 1);
        }
    };

    // Вводные: ясно, что слово вводное, только когда набрано следующее.
    if has(INTRO, p) && t[n - 2].open && !has("же и а но да нет", w) && !has("а ну не", pp) {
        before(n - 1);
        // "сделай, пожалуйста, чай", но "что, конечно, ..." тоже верно
        before(n - 2);
    }
    if n >= 3 && has("сожалению счастью", p) && pp == "к" {
        before(n - 1);
        before(n - 3);
    }
    if n == 2 && has(HELLO, p) && !has("всем вам тебе от из с и", w) {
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

    match w {
        "но" | "зато" if !has("и а но", p) => before(n - 1),
        "а" if !has("и а но ну буква буквы от да", p) => before(n - 1),
        "что" => match p {
            "потому" | "так" if !has(CONJ, pp) && !has("не вот именно только лишь", pp) => {
                before(n - 2)
            }
            _ if know(p) => before(n - 1),
            _ => {}
        },
        "как" if p == "так" && !has(CONJ, pp) && !has("не вот", pp) => before(n - 2),
        "есть" if p == "то" && !has(CONJ, pp) && !has("что если", pp) => before(n - 2),
        "как" if starts("знаю знаеш знает поним", p) => before(n - 1),
        "чтобы" | "чтоб" if !has(CONJ, p) && !has("того тому лишь только не вот как", p) => {
            before(n - 1)
        }
        "если" if !has(CONJ, p) && !has("что даже только лишь как ну то особенно не вот же чем", p) => {
            before(n - 1)
        }
        "поскольку" | "ибо" if !has(CONJ, p) => before(n - 1),
        "когда"
            if !has(CONJ, p)
                && !has(PREP, p)
                && !has(PRONOUN, p)
                && !has("не ни хоть только лишь даже вот ну аж что как если", p) =>
        {
            before(n - 1);
        }
        "где" | "куда" | "откуда" | "почему" | "зачем" | "кто" | "сколько" if know(p) => {
            before(n - 1)
        }
        "чем"
            if has(
                "больше меньше лучше хуже раньше позже дороже дешевле выше ниже дальше ближе чаще реже старше младше проще легче",
                p,
            ) || p.ends_with("ее") && p.chars().count() > 5 =>
        {
            before(n - 1);
        }
        _ if starts("которы котора которо котору", w) => {
            if has(PREP, p) {
                if !has(CONJ, pp) {
                    before(n - 2);
                }
            } else if !has(CONJ, p) && !has("не", p) {
                before(n - 1);
            }
        }
        _ => {}
    }
    out
}

/// Знак в конце предложения.
pub fn end_mark(t: &[Tok]) -> char {
    let skip = "а и ну но так привет здравствуйте кстати слушай hi hey so and but";
    let Some(first) = t.iter().position(|x| !has(skip, &x.text)) else { return '.' };
    let w = t[first].text.as_str();
    let next = t.get(first + 1).map_or("", |x| x.text.as_str());
    let comma = t[first..t.len() - 1].iter().any(|x| !x.open);
    let ask = has(
        "почему зачем где куда откуда кто сколько неужели разве какой какая какое какие чей чья чье чьи what where why who how which whose",
        w,
    ) || has("как что", w) && !has("только бы угодно", next) && !comma
        || has("когда when", w) && !comma
        || has("do does did is are can could will would should have has am", w) && t.len() > first + 2
        || next == "ли";
    if ask { '?' } else { '.' }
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
        ] {
            assert_eq!(run(s), s);
        }
    }

    #[test]
    fn marks() {
        let m = |s: &str| {
            end_mark(
                &s.split(' ').map(|w| Tok { text: w.trim_end_matches(',').into(), open: !w.ends_with(',') }).collect::<Vec<_>>(),
            )
        };
        assert_eq!(m("как дела"), '?');
        assert_eq!(m("привет, как дела"), '?');
        assert_eq!(m("когда я пришел, он спал"), '.');
        assert_eq!(m("я думаю"), '.');
        assert_eq!(m("знаешь ли ты"), '?');
        assert_eq!(m("where are you"), '?');
    }
}
