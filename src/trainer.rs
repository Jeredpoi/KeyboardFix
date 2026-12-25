//! Тренажёр слепой печати: уроки, ход упражнения, прогресс. Без Windows API.

use crate::layout;
use std::collections::BTreeMap;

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
    /// Набран последний символ (или упражнение уже закончено).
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

const fn ru(id: &'static str, title: &'static str, keys: &'static str) -> Lesson {
    Lesson { id, title, keys, ru: true }
}

const fn en(id: &'static str, title: &'static str, keys: &'static str) -> Lesson {
    Lesson { id, title, keys, ru: false }
}

// Последние четыре урока каждого языка: заглавные, знаки, слова, предложения.
const RU: &[Lesson] = &[
    ru("ru-01", "Клавиши а и о", "ао"),
    ru("ru-02", "Клавиши в и л", "вл"),
    ru("ru-03", "Клавиши ы и д", "ыд"),
    ru("ru-04", "Клавиши ф и ж", "фж"),
    ru("ru-05", "Клавиши п и р", "пр"),
    ru("ru-06", "Клавиши е и н", "ен"),
    ru("ru-07", "Клавиши к и г", "кг"),
    ru("ru-08", "Клавиши м, и, т, ь", "мить"),
    ru("ru-09", "Клавиши у и ш", "уш"),
    ru("ru-10", "Клавиши ц и щ", "цщ"),
    ru("ru-11", "Клавиши й, з, х, ъ", "йзхъ"),
    ru("ru-12", "Клавиши с и б", "сб"),
    ru("ru-13", "Клавиши ч и ю", "чю"),
    ru("ru-14", "Клавиши я, э, ё", "яэё"),
    ru("ru-15", "Заглавные буквы и Shift", ""),
    ru("ru-16", "Знаки препинания", ".,!?-:"),
    ru("ru-17", "Частые слова", ""),
    ru("ru-18", "Предложения", ""),
];

const EN: &[Lesson] = &[
    en("en-01", "Клавиши f и j", "fj"),
    en("en-02", "Клавиши d и k", "dk"),
    en("en-03", "Клавиши s и l", "sl"),
    en("en-04", "Клавиши a и ;", "a;"),
    en("en-05", "Клавиши g и h", "gh"),
    en("en-06", "Клавиши r и u", "ru"),
    en("en-07", "Клавиши e и i", "ei"),
    en("en-08", "Клавиши t и y", "ty"),
    en("en-09", "Клавиши w и o", "wo"),
    en("en-10", "Клавиши q и p", "qp"),
    en("en-11", "Клавиши b и n", "bn"),
    en("en-12", "Клавиши v и m", "vm"),
    en("en-13", "Клавиши c, x, z", "cxz"),
    en("en-14", "Заглавные буквы и Shift", ""),
    en("en-15", "Знаки препинания", ".,!?-:'"),
    en("en-16", "Частые слова", ""),
    en("en-17", "Предложения", ""),
];

/// Материал для текстов.
struct Corpus {
    /// Частые слова.
    words: &'static str,
    /// Слова под конкретные клавиши, только для первых уроков.
    extra: &'static str,
    names: &'static str,
    /// Короткие фразы, густо приправленные знаками.
    phrases: &'static [&'static str],
    sentences: &'static [&'static str],
    vowels: &'static str,
    /// Чего не должно получиться из случайных букв.
    stop: &'static str,
}

const RU_CORPUS: Corpus = Corpus {
    words: "и в не на что он как это она по но они мы так из за вы же от бы для уже или если когда где есть был было быть \
время человек год дело жизнь день рука раз работа слово место друг глаз вопрос дом сторона страна мир случай голова \
ребёнок сила конец вид город часть сказать мочь говорить знать стать хотеть идти стоять думать сделать жить смотреть \
видеть понять новый большой должен последний хороший первый другой каждый самый очень можно надо только ещё теперь \
там тут здесь потом сейчас всегда вместе просто почти снова через между перед после почему книга школа вода дверь \
утро вечер ночь окно стол письмо помощь дорога земля семья народ",
    extra: "вол лов овал лава алло волов вода два довод вывод воды овод выводы дважды жало жадно фото лады давал \
пар пора право дрова правда вправо пожар парад порода жара провод повар двор рада дыра народ дерево пена перо ровно \
рано жена надо она он поле дела нога город дорога окно кофе флаг код порог глава легко гонка когда год \
мир мать путь жить дети лето тема метро пример картина память огонь дом март фонтан портфель \
утро друг душа шум шутка груша подушка мышь лошадь карандаш шарф шляпа наш душ \
цена цвет центр улица птица овощи вещи лицо отец цирк площадь щенок щека плащ роща цапля борщ пицца \
мой зима подъезд въезд объезд район музей хор холод воздух звук зонт хлеб чай завод йогурт поход запах \
собака сад солнце собор обед билет спасибо рыба свет сон суп берег собрать небо дуб \
час люди юг июль ключ мяч юмор чудо печь речь чашка юбка ночь клюква \
это этаж экран поэт эхо эскиз ёлка её моё самолёт пчёлы яблоко язык явный съёмка объём",
    names: "Анна Байкал Вера Волга Гагарин Глеб Дмитрий Дон Елена Енисей Ёжик Жанна Захар Земля Иван Ижевск Казань Кирилл \
Луна Лев Москва Марс Нева Нина Ольга Омск Париж Псков Россия Рим Сочи Сибирь Томск Тверь Урал Уфа Фёдор Франция \
Хабаровск Цюрих Чехов Чита Шишкин Щукин Эльбрус Эдуард Юлия Юпитер Яна Ярославль",
    phrases: &[
        "Привет! Как дела?",
        "Да, конечно!",
        "Нет, спасибо.",
        "Кто там? Это я.",
        "Раз, два, три!",
        "Где ключи? На столе.",
        "Во-первых, это быстро.",
        "Стой! Куда ты?",
        "Купи: хлеб, сыр, чай.",
        "Ну что, поехали?",
        "Мне как-то всё равно.",
        "Скажи, который час?",
        "Ура, получилось!",
        "Ответ прост: нет.",
        "Кто-нибудь дома?",
        "Жаль, но не могу.",
        "Правда? Не может быть!",
        "Заходи, садись, рассказывай.",
        "Цвета: синий, белый, красный.",
        "Подожди, я сейчас!",
        "Сыграем ещё? Давай!",
        "Из-за дождя, увы, не вышло.",
    ],
    sentences: &[
        "Утром мы пили чай и смотрели в окно на первый снег.",
        "Если долго тренироваться, пальцы сами найдут клавиши.",
        "Я думаю, что завтра будет хорошая погода.",
        "Кошка спит на подоконнике и видит сны.",
        "Когда вернёшься домой, позвони мне, пожалуйста.",
        "Поезд пришёл вовремя, хотя всю ночь шёл дождь.",
        "Хорошая книга всегда лучше плохого фильма.",
        "Не смотри на клавиатуру: смотри только на экран.",
        "Где ты был вчера вечером?",
        "За рекой начинался густой лес, полный грибов и ягод.",
        "Съешь ещё этих мягких французских булок да выпей чаю.",
        "Мы долго шли по берегу и слушали шум волн.",
        "В нашем городе открыли новый музей и большой парк.",
        "Сначала думай о точности, а скорость придёт сама.",
        "Дети построили во дворе снежную крепость.",
        "Бабушка испекла пирог с яблоками и корицей.",
        "Какой фильм ты хочешь посмотреть сегодня?",
        "Он закрыл дверь, включил свет и сел за стол.",
        "Дорога была длинной, но очень красивой.",
        "Весной в саду зацвели вишни и прилетели птицы.",
        "Спасибо за помощь, без тебя я бы не справился!",
        "Старый маяк до сих пор светит кораблям.",
        "Каждый день понемногу - и результат тебя удивит.",
        "Объясни, пожалуйста, как работает этот прибор.",
    ],
    vowels: "аоуыэеёиюя",
    stop: "ху уй хер еб ёб бля пиз пезд жоп муд сук говн пид сра сса ссы дроч шлю манд член анал чмо лох гей жид хач шал гнид",
};

const EN_CORPUS: Corpus = Corpus {
    words: "the of and to in is you that it he was for on are as with his they at be this have from or one had by word but \
not what all were we when your can said there use an each which she do how their if will up other about out many then \
them these so some her would make like him into time has look two more write go see number no way could people my than \
first water been call who its now find long down day did get come made may part over new sound take only little work \
know place year live back give most very after thing our just name good sentence man think say great where help much \
before line right too mean old any same tell boy follow want show also around",
    extra: "ask all sad lad dad fall add salad flask falls asks flak \
has had hall half glad gas flag dash glass shall flash hash gala \
rug hard dark guard full fur hush rural shark dull laugh gulf \
life field great juice desire ride like fire silk leaf ideas figure \
city story they try safety style eight thirty easy yesterday \
work slow flower follow yellow window world tower show wood \
quite paper people quiet happy quality equal question quick pepper \
bank begin number bring bean notebook being bright \
move seven never voice moment movie value marvel visit \
box zero next exact lazy size cozy citizen zebra mix fox puzzle ocean music relax",
    names: "Anna Alaska Boston Brian Canada China David Dublin Emma Egypt France Felix George Greece Henry Hawaii India Irene \
James Japan Kate Kenya London Lucy Mary Mexico Nora Norway Oliver Oxford Paris Peter Quebec Quentin Robert Rome Spain \
Sarah Texas Tokyo Utah Ursula Vienna Victor William Warsaw Xavier York Yellowstone Zurich Zoe",
    phrases: &[
        "Hello! How are you?",
        "Yes, of course!",
        "No, thanks.",
        "Who's there? It's me.",
        "One, two, three: go!",
        "Wait, I'm coming!",
        "Well-known, isn't it?",
        "Buy: milk, bread, tea.",
        "Really? That's great!",
        "Sorry, I can't.",
        "What's up, Tom?",
        "Let's go, it's late!",
        "Don't worry, be happy.",
        "Where's my key? Here!",
        "Red, green, blue-grey.",
        "Is it ready? Not yet.",
        "The answer is simple: no.",
        "Look, a ten-year-old car!",
        "Stop! Who are you?",
        "Tea, coffee, or juice?",
    ],
    sentences: &[
        "The quick brown fox jumps over the lazy dog.",
        "We walked along the river and talked about music.",
        "If you practice every day, your fingers will remember.",
        "She opened the window and let the fresh air in.",
        "Where did you put the keys, by the way?",
        "The train was late, but nobody seemed to mind.",
        "Don't look at the keyboard: keep your eyes on the text.",
        "A good book is always better than a bad movie.",
        "My brother is learning to cook, and it smells great!",
        "It rained all night, so the garden is green again.",
        "Can you help me carry this box upstairs?",
        "First comes accuracy, then comes speed.",
        "The museum opens at nine and closes at six.",
        "He made a cup of tea and sat down by the fire.",
        "The children built a huge castle out of snow.",
        "Please call me when you get home.",
        "Birds were singing in the old apple tree.",
        "Nobody knew the answer, not even the teacher.",
        "What a beautiful morning for a long walk!",
        "The road was long, but the view was worth it.",
        "I'd like a window seat, if that's possible.",
        "Just relax: every expert was once a beginner.",
    ],
    vowels: "aeiouy",
    stop: "fuc fuk fuq shi cun cum fag gay ass tit dic dik sex nig pis coc cok jew slu rap whor hoe anal anus poo hui kik \
dyk hel die kil suk wog goo coo spi pak",
};

pub fn lessons(ru: bool) -> &'static [Lesson] {
    if ru { RU } else { EN }
}

const SPACE: u32 = 0x39;

/// Какой клавишей и каким пальцем набирается символ.
pub fn key_for(c: char, ru: bool) -> Option<KeyHint> {
    if c == ' ' {
        return Some(KeyHint { scan: SPACE, shift: false, finger: 4 });
    }
    [false, true].into_iter().find_map(|shift| {
        let scan = (0x02..=0x35).find(|&s| layout::from_scan(s, shift, false, ru) == Some(c))?;
        Some(KeyHint { scan, shift, finger: finger(scan)? })
    })
}

/// Палец для клавиши (для раскраски клавиатуры).
pub fn finger(scan: u32) -> Option<u8> {
    // номер колонки: от клавиши 1/Q/A/Z вправо
    let col = match scan {
        SPACE => return Some(4),
        0x29 => 0,
        0x2B => return Some(8),
        0x02..=0x0D => scan - 0x02,
        0x10..=0x1B => scan - 0x10,
        0x1E..=0x28 => scan - 0x1E,
        0x2C..=0x35 => scan - 0x2C,
        _ => return None,
    };
    Some([0, 1, 2, 3, 3, 5, 5, 6, 7].get(col as usize).copied().unwrap_or(8))
}

/// splitmix64: для тренажёра случайности хватает.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % n as u64) as usize
    }

    fn shuffled<'a>(&mut self, items: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
        let mut v: Vec<&str> = items.collect();
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
        v
    }
}

/// Набирает куски через пробел, пока текст не станет достаточно длинным.
fn fill<'a>(items: impl Iterator<Item = &'a str>, min: usize) -> String {
    let mut out = String::new();
    for s in items {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(s);
        if out.chars().count() >= min {
            break;
        }
    }
    out
}

/// Годится ли случайная группа букв.
fn good(g: &[char], known: &[char], c: &Corpus) -> bool {
    let vowel = |x: &char| c.vowels.contains(*x);
    if known.len() == 2 {
        // из двух букв без повторов не обойтись, но не три подряд
        return g.contains(&known[0]) && g.contains(&known[1]) && !g.windows(3).any(|w| w[0] == w[1] && w[1] == w[2]);
    }
    // ь после согласной, ъ между согласной и гласной, й после гласной
    let odd = |a: char, b: char| match b {
        'ь' | 'ъ' => vowel(&a) || "ьъй".contains(a),
        'й' => !vowel(&a),
        _ => a == b || a == 'ъ' && !vowel(&b),
    };
    let text: String = g.iter().collect();
    !g.windows(2).any(|w| odd(w[0], w[1]))
        && !"ьъый".contains(g[0])
        && !g.ends_with(&['ъ'])
        // когда гласных хватает, группа должна читаться
        && (known.iter().filter(|x| vowel(x)).count() < 2
            || !g.windows(3).any(|w| w.iter().all(vowel) || !w.iter().any(vowel)))
        && !c.stop.split(' ').any(|s| text.contains(s))
}

/// Группа из 3-5 выученных букв, среди которых обязательно есть `must`.
fn group(rng: &mut Rng, must: char, new: &[char], known: &[char], used: &[String], c: &Corpus) -> String {
    let mut last = String::new();
    let mut tries = 0;
    // повтор допустим, только если новых групп долго не находится
    while tries < 1000 || last.is_empty() {
        tries += 1;
        let len = 3 + rng.below(3);
        let at = rng.below(len);
        let g: Vec<char> = (0..len)
            .map(|i| {
                let from = if rng.below(5) < 2 { new } else { known };
                if i == at { must } else { from[rng.below(from.len())] }
            })
            .collect();
        if good(&g, known, c) {
            last = g.into_iter().collect();
            if !used.contains(&last) {
                break;
            }
        }
    }
    last
}

/// Урок на новые клавиши: группы букв, а когда букв хватает - вперемешку со словами.
fn drill(rng: &mut Rng, all: &[Lesson], n: usize, c: &Corpus) -> String {
    let new: Vec<char> = all[n].keys.chars().collect();
    // ";" нужна только в своём уроке
    let known: Vec<char> =
        all[..=n].iter().flat_map(|l| l.keys.chars()).filter(|x| x.is_alphabetic() || new.contains(x)).collect();
    let ready = |w: &&str| w.chars().count() > 1 && w.chars().all(|x| known.contains(&x));
    let all_words = || c.words.split(' ').chain(c.extra.split(' ')).filter(ready);
    let fresh = |w: &&str| w.chars().any(|x| new.contains(&x));
    // сначала слова с новыми клавишами, потом остальные
    let mut words = rng.shuffled(all_words().filter(fresh));
    words.extend(rng.shuffled(all_words().filter(|w| !fresh(w))));
    if words.len() < 5 {
        words.clear();
    }
    let mut words = words.into_iter();

    let mut out: Vec<String> = Vec::new();
    let mut len = 0;
    while len < 90 {
        // ближе к концу курса слов две трети
        let turn = if n < 8 { !out.len().is_multiple_of(2) } else { !out.len().is_multiple_of(3) };
        let item = match if turn { words.find(|w| !out.iter().any(|x| x == w)) } else { None } {
            Some(w) => w.to_string(),
            None => {
                // очередь той новой клавиши, которой пока меньше всего
                let count = |k: &char| out.iter().map(|w| w.matches(*k).count()).sum::<usize>();
                let must = new.iter().copied().min_by_key(count).unwrap_or(known[0]);
                group(rng, must, &new, &known, &out, c)
            }
        };
        len += item.chars().count() + 1;
        out.push(item);
    }
    out.join(" ")
}

fn build(lesson: &Lesson, seed: u64) -> String {
    let all = lessons(lesson.ru);
    let c = if lesson.ru { &RU_CORPUS } else { &EN_CORPUS };
    let n = all.iter().position(|l| l.id == lesson.id).unwrap_or(all.len() - 1);
    let mut rng = Rng(seed);
    match all.len() - n {
        1 => fill(rng.shuffled(c.sentences.iter().copied()).into_iter(), 80),
        2 => fill(rng.shuffled(c.words.split(' ')).into_iter(), 100),
        3 => fill(rng.shuffled(c.phrases.iter().copied()).into_iter(), 85),
        4 => {
            // два имени, одно обычное слово
            let names = rng.shuffled(c.names.split(' '));
            let words = rng.shuffled(c.words.split(' ').filter(|w| w.chars().count() > 2));
            fill(names.chunks(2).zip(&words).flat_map(|(n, w)| n.iter().chain([w])).copied(), 90)
        }
        _ => drill(&mut rng, all, n, c),
    }
}

pub struct Session {
    text: Vec<char>,
    failed: Vec<bool>,
    pos: usize,
    errors: u32,
    start: Option<u64>,
    end: Option<u64>,
}

impl Session {
    pub fn new(lesson: &Lesson, seed: u64) -> Self {
        let text: Vec<char> = build(lesson, seed).chars().collect();
        Session { failed: vec![false; text.len()], text, pos: 0, errors: 0, start: None, end: None }
    }
    pub fn text(&self) -> &[char] {
        &self.text
    }
    pub fn pos(&self) -> usize {
        self.pos
    }
    /// Была ли ошибка на этом символе.
    pub fn failed(&self, i: usize) -> bool {
        self.failed.get(i).copied().unwrap_or(false)
    }
    pub fn expected(&self) -> Option<char> {
        self.text.get(self.pos).copied()
    }
    /// Время идёт с первого нажатия.
    pub fn press(&mut self, c: char, now_ms: u64) -> Outcome {
        let Some(want) = self.expected() else { return Outcome::Done };
        self.start.get_or_insert(now_ms);
        if c != want {
            self.failed[self.pos] = true;
            self.errors += 1;
            return Outcome::Wrong;
        }
        self.pos += 1;
        if self.pos < self.text.len() {
            return Outcome::Right;
        }
        self.end = Some(now_ms);
        Outcome::Done
    }
    /// До первого нажатия точность 100.
    pub fn stats(&self, now_ms: u64) -> Stats {
        let ms = self.start.map_or(0, |s| self.end.unwrap_or(now_ms).saturating_sub(s));
        let right = self.pos as u64;
        let all = right + u64::from(self.errors);
        Stats {
            // первую секунду считаем целой, иначе скорость взлетает до небес
            cpm: (right * 60_000 / ms.max(1000)) as u32,
            accuracy: (right * 100 + all / 2).checked_div(all).unwrap_or(100) as u32,
            errors: self.errors,
            seconds: (ms / 1000).min(u64::from(u32::MAX)) as u32,
        }
    }
}

/// Лучшие результаты по урокам; хранится строками `id=cpm,accuracy`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    best: BTreeMap<String, (u32, u32)>,
}

impl Progress {
    /// Непонятные строки пропускаются, из повторов остаётся лучший.
    pub fn parse(text: &str) -> Self {
        let mut p = Progress::default();
        for line in text.lines() {
            let Some((id, v)) = line.split_once('=') else { continue };
            let Some((cpm, acc)) = v.split_once(',') else { continue };
            if let (Ok(cpm), Ok(accuracy @ 0..=100)) = (cpm.trim().parse(), acc.trim().parse()) {
                p.record(id.trim(), Stats { cpm, accuracy, ..Stats::default() });
            }
        }
        p
    }
    pub fn render(&self) -> String {
        self.best.iter().map(|(id, (cpm, acc))| format!("{id}={cpm},{acc}\n")).collect()
    }
    pub fn best(&self, id: &str) -> Option<Stats> {
        self.best.get(id).map(|&(cpm, accuracy)| Stats { cpm, accuracy, ..Stats::default() })
    }
    /// Записывает результат; `true` - новый рекорд.
    pub fn record(&mut self, id: &str, s: Stats) -> bool {
        // такой id сломал бы файл
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return false;
        }
        // небрежный набор не побеждает аккуратный, дальше решает скорость
        // звёзды важнее: рекорд не должен их отнимать
        let score = |r: (u32, u32)| (rating(r), r.1 >= 90, r.0, r.1);
        let new = (s.cpm, s.accuracy.min(100));
        if self.best.get(id).is_some_and(|&old| score(new) <= score(old)) {
            return false;
        }
        self.best.insert(id.into(), new);
        true
    }
    /// 0-3 звезды.
    pub fn stars(&self, id: &str) -> u8 {
        self.best.get(id).map_or(0, |&r| rating(r))
    }
}

/// Звёзды за результат (знаков в минуту, точность).
fn rating(r: (u32, u32)) -> u8 {
    match r {
        (180.., 97..) => 3,
        (100.., 94..) => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDS: u64 = 200;

    fn each(mut f: impl FnMut(&'static [Lesson], usize, String)) {
        for all in [RU, EN] {
            for n in 0..all.len() {
                for seed in 0..SEEDS {
                    f(all, n, Session::new(&all[n], seed).text().iter().collect());
                }
            }
        }
    }

    fn st(cpm: u32, accuracy: u32) -> Stats {
        Stats { cpm, accuracy, ..Stats::default() }
    }

    #[test]
    fn lesson_list() {
        for (ru, abc) in [(true, "абвгдеёжзийклмнопрстуфхцчшщъыьэюя"), (false, "abcdefghijklmnopqrstuvwxyz")]
        {
            let all = lessons(ru);
            assert!((14..=18).contains(&all.len()));
            let keys: String = all.iter().map(|l| l.keys).collect();
            assert!(abc.chars().all(|c| keys.contains(c)));
            for (i, l) in all.iter().enumerate() {
                assert_eq!(l.id, format!("{}-{:02}", if ru { "ru" } else { "en" }, i + 1));
                assert_eq!(l.ru, ru);
                // каждая клавиша новая ровно один раз
                assert!(l.keys.chars().all(|c| keys.matches(c).count() == 1), "{}", l.id);
                if i < all.len() - 4 {
                    assert!(l.keys.chars().all(|c| l.title.contains(c)), "{}", l.id);
                }
            }
        }
    }

    #[test]
    fn texts_use_only_learned() {
        let mut used = std::collections::BTreeSet::new();
        each(|all, n, t| {
            let mut known: String = all[..=n].iter().map(|l| l.keys).collect();
            if n + 4 >= all.len() {
                known += &known.to_uppercase();
            }
            for c in t.chars() {
                assert!(c == ' ' || known.contains(c), "{}: {c} в {t}", all[n].id);
                used.insert((c, all[n].ru));
            }
        });
        for (c, ru) in used {
            assert!(key_for(c, ru).is_some(), "{c}");
        }
    }

    #[test]
    fn corpus() {
        for c in [&RU_CORPUS, &EN_CORPUS] {
            for list in [c.words, c.extra, c.names] {
                let mut w: Vec<&str> = list.split(' ').collect();
                w.sort_unstable();
                let twice: Vec<_> = w.windows(2).filter(|w| w[0] == w[1]).collect();
                assert!(twice.is_empty() && !w.contains(&""), "{twice:?}");
            }
            // иначе текст может выйти длиннее 140
            assert!(c.sentences.iter().all(|s| s.chars().count() <= 60));
            assert!(c.phrases.iter().all(|s| s.chars().count() <= 40));
        }
    }

    #[test]
    fn texts_shape() {
        each(|all, n, t| {
            let id = all[n].id;
            assert!((80..=140).contains(&t.chars().count()), "{id}: {t}");
            assert!(!t.contains("  ") && t.trim() == t, "{id}: {t}");
            let c: Vec<char> = t.chars().collect();
            assert!(!c.windows(3).any(|w| w[0] == w[1] && w[1] == w[2]), "{id}: {t}");
            // в уроке на буквы куски не повторяются, каждая новая клавиша встречается много раз
            if n + 4 < all.len() {
                let mut w: Vec<&str> = t.split(' ').collect();
                let total = w.len();
                assert!(w.iter().all(|w| (2..=12).contains(&w.chars().count())), "{id}: {t}");
                w.sort_unstable();
                w.dedup();
                assert_eq!(w.len(), total, "{id}: {t}");
                assert!(all[n].keys.chars().all(|k| t.matches(k).count() >= 2), "{id}: {t}");
                assert!(t.chars().filter(|x| all[n].keys.contains(*x)).count() >= 12, "{id}: {t}");
            }
        });
    }

    #[test]
    fn seeds() {
        for l in RU.iter().chain(EN) {
            assert_eq!(Session::new(l, 7).text(), Session::new(l, 7).text());
            assert_ne!(Session::new(l, 7).text(), Session::new(l, 8).text());
        }
        // любое зерно, включая крайние
        Session::new(&RU[0], u64::MAX);
    }

    #[test]
    fn hints_match_layout() {
        for ru in [true, false] {
            for scan in 0x02..=0x35 {
                for shift in [false, true] {
                    let Some(c) = layout::from_scan(scan, shift, false, ru) else { continue };
                    let h = key_for(c, ru).unwrap();
                    assert_eq!(layout::from_scan(h.scan, h.shift, false, ru), Some(c));
                    assert_eq!(Some(h.finger), finger(h.scan));
                }
            }
        }
        assert_eq!(key_for(' ', true), Some(KeyHint { scan: 0x39, shift: false, finger: 4 }));
        assert_eq!(key_for('ё', true), Some(KeyHint { scan: 0x29, shift: false, finger: 0 }));
        assert_eq!(key_for('О', true), Some(KeyHint { scan: 0x24, shift: true, finger: 5 }));
        assert_eq!(key_for(',', true), Some(KeyHint { scan: 0x35, shift: true, finger: 8 }));
        assert_eq!(key_for(',', false), Some(KeyHint { scan: 0x33, shift: false, finger: 6 }));
        assert_eq!(key_for('я', false), None);
        assert_eq!(key_for('\n', true), None);
    }

    #[test]
    fn finger_zones() {
        for (keys, f) in ["`1qaz", "2wsx", "3edc", "45rtfgvb", "", "67yuhjnm", "8ik,", "9ol.", "0-=p[];'\\/"].iter().zip(0..) {
            for c in keys.chars() {
                assert_eq!(key_for(c, false).unwrap().finger, f, "{c}");
            }
        }
        for scan in [0, 0x01, 0x0E, 0x0F, 0x1C, 0x1D, 0x2A, 0x36, 0x38, 0x3A] {
            assert_eq!(finger(scan), None);
        }
    }

    #[test]
    fn session_run() {
        let mut s = Session::new(&RU[0], 1);
        let text = s.text().to_vec();
        assert_eq!(s.stats(500), Stats { cpm: 0, accuracy: 100, errors: 0, seconds: 0 });
        // ошибка не двигает позицию, но запускает часы
        assert_eq!(s.press('x', 1000), Outcome::Wrong);
        assert_eq!(s.press('x', 1000), Outcome::Wrong);
        assert_eq!((s.pos(), s.failed(0), s.failed(1), s.expected()), (0, true, false, Some(text[0])));
        assert_eq!(s.stats(1000), Stats { cpm: 0, accuracy: 0, errors: 2, seconds: 0 });
        assert_eq!(s.press(text[0], 1001), Outcome::Right);
        assert_eq!(s.stats(1001), Stats { cpm: 60, accuracy: 33, errors: 2, seconds: 0 });
        // часы назад не ломают счёт
        assert_eq!(s.stats(0).cpm, 60);
        for &c in &text[1..text.len() - 1] {
            assert_eq!(s.press(c, 30_000), Outcome::Right);
        }
        assert_eq!(s.press(text[text.len() - 1], 61_000), Outcome::Done);
        let n = text.len() as u32;
        let done = s.stats(61_000);
        assert_eq!((done.cpm, done.errors, done.seconds), (n, 2, 60));
        assert_eq!(done.accuracy, (f64::from(n) * 100.0 / f64::from(n + 2)).round() as u32);
        // после конца ничего не меняется
        assert_eq!(s.press('x', 90_000), Outcome::Done);
        assert_eq!(s.stats(900_000), done);
        assert_eq!((s.pos(), s.expected(), s.failed(text.len())), (text.len(), None, false));
    }

    #[test]
    fn progress_text() {
        let p = Progress::parse(
            "мусор\n\nru-02=150,95\r\n =1,2\nru-01=90,99\nen-01=x,5\nen-02=5\nen-03=5,101\nen-04=-1,50\nru-01=80,99\n",
        );
        assert_eq!(p.render(), "ru-01=90,99\nru-02=150,95\n");
        assert_eq!(Progress::parse(&p.render()), p);
        assert_eq!(p.best("ru-02"), Some(st(150, 95)));
        assert_eq!(p.best("en-01"), None);
        assert_eq!(Progress::parse(""), Progress::default());
    }

    #[test]
    fn records() {
        let mut p = Progress::default();
        assert!(p.record("ru-01", st(0, 0)));
        assert!(p.record("ru-01", st(300, 89)));
        assert!(p.record("ru-01", st(50, 90)));
        assert!(!p.record("ru-01", st(400, 89)));
        assert!(!p.record("ru-01", st(50, 90)));
        assert!(p.record("ru-01", st(50, 91)));
        assert!(!p.record("ru-01", st(49, 100)));
        assert!(p.record("ru-01", st(51, 90)));
        assert!(p.record("ru-02", st(180, 98)));
        assert!(!p.record("ru-02", st(250, 91)));
        assert_eq!(p.stars("ru-02"), 3);
        assert!(!p.record("a=b\n", st(51, 90)));
        assert_eq!(p.render(), "ru-01=51,90\nru-02=180,98\n");
    }

    #[test]
    fn star_levels() {
        let stars = |cpm, acc| {
            let mut p = Progress::default();
            p.record("ru-01", st(cpm, acc));
            p.stars("ru-01")
        };
        assert_eq!(Progress::default().stars("ru-01"), 0);
        assert_eq!([stars(0, 0), stars(99, 100), stars(500, 93)], [1; 3]);
        assert_eq!([stars(100, 94), stars(179, 100), stars(500, 96)], [2; 3]);
        assert_eq!(stars(180, 97), 3);
    }
}
