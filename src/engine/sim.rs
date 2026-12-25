//! Проверка движка на настоящих фразах и случайных нажатиях.

use super::tests::Field;
use super::*;

/// Готовый русский текст: таким он и должен остаться.
const RU: &str = "\
Привет, как дела?
Привет, ты сегодня придёшь?
Я уже дома, а ты где?
Я думаю, что ты прав.
Не знаю, что делать дальше.
Не знаю, как это работает.
Я знаю как минимум три способа.
Наверное, завтра будет дождь.
Он, наверное, уже уехал.
Это, конечно, хорошо, но дорого.
Да, конечно, приходи.
Нет, спасибо, я уже поел.
Да я и сам не знаю.
Скинь, пожалуйста, ссылку на документ.
Позвони мне, если что-то случится.
Мы встретимся у метро в семь вечера.
Он сказал, что задержится на работе.
Я опоздал, потому что проспал.
Это потому что ты не выспался.
Дом, в котором мы жили, снесли.
Человек, который звонил, не представился.
Купил две книги, одна из которых уже прочитана.
Причина, из-за которой мы опоздали, уже неважна.
Девушка, имя которой я забыл, помахала рукой.
Ты в котором часу приедешь?
Уже который день идёт снег.
От а до я выучил весь список.
Витамин а полезен для зрения.
Есть одно но в этом плане.
Короче говоря, ничего не вышло.
Стало гораздо короче и понятнее.
Мама когда вернётся домой?
Ты раньше чем занимался?
Приеду не раньше чем через час.
Там было больше чем 10 человек.
Сегодня лучше, чем вчера.
Ну то есть ты не придёшь.
Ну так что идём в кино?
Сделай так, что никто не заметит.
Зашёл просто чтобы сказать спасибо.
Я приехал, чтобы помочь тебе.
Приветствую вас от всей команды.
Всем привет и хорошего дня.
Привет ещё раз всем участникам.
Здравствуйте, Иван Петрович!
Добрый день, коллеги!
Высылаю отчёт за третий квартал во вложении.
Прошу согласовать договор до пятницы.
С уважением, Анна Сергеевна.
Спасибо большое, всё получилось.
Щас приду, подожди пять минут.
Хз вообще, чё там происходит.
Лол, это реально смешно, ахахах.
Норм, погнали завтра гулять.
Мб завтра, пока хз.
Го в доту вечером?
Спс, выручил.
Имхо, фигня полная.
Он приедет в г. Москва в 10:30.
Живу на ул. Ленина, д. 5, кв. 12.
Купи хлеб, молоко, сыр и т. д. по списку.
Это стоит 1500 руб. за штуку.
Скидка 20% до конца недели.
Встреча в 15:00, не опаздывай!
Кто-нибудь видел мои ключи?
Из-за дождя матч перенесли.
Он кое-что забыл в офисе.
Фильм «Брат» я смотрел раз десять.
Почему ты молчишь?
Ой, извини, не заметил.
Угу, понял.
Ты чего такой грустный?
Мы с Дашей едем в Питер на выходные.
Саша, Миша и Коля уже здесь.
Объём работы оказался больше ожидаемого.
Съешь ещё этих мягких французских булок.
Бюджет утверждён, начинаем в июне.
Юля купила новую шубу.
Бабушка печёт пироги по субботам.
Эх, жалко, что лето закончилось.
Жду ответа до вечера.
Путь к счастью лежит через труд.
К сожалению, мест больше нет.
Хотя бы раз в неделю звони маме.
Бог знает что творится на дорогах.
Скажи что-нибудь смешное.
Даже если он придёт, я не открою.
Каждый раз, когда идёт дождь, я грущу.
Ешь, пока горячее.
Хорошо, что ты позвонил.
Я не против, просто устал.
Вряд ли он вспомнит об этом.
Ок, тогда до завтра!
Скажи ему, что мы ждём внизу.
Мне кажется, что он врёт.
Я не уверен, что это сработает.
Напиши, как будешь свободен.
Если что, звони мне в любое время.
Я, если честно, не ожидал такого.
Это не так важно, как ты думаешь.
Он знает толк в хорошем кофе.
Она говорит по-английски лучше меня.
Дай мне знать до обеда.
Я понял тебя, не кричи.
Что ты думаешь об этом?
Как ты себя чувствуешь?
Ты что делаешь вечером?
А что если поехать на поезде?
Да что ты говоришь!
Мне всё равно, что он скажет.
Чем больше я читаю, тем меньше понимаю.
Не то чтобы я был против.
Вместо того чтобы спать, он играет.
Так как завтра выходной, поспим подольше.
Как только освобожусь, сразу наберу.
Я как раз собирался тебе писать.
Он как всегда опоздал.
Мы всё так же ходим туда.
Работаю с 9 до 18, а потом свободен.
В пятницу или в субботу?
Нет времени объяснять.
Нет, не надо.
Мы с тобой оба знаем правду.
То есть как это не придёт?
Не вопрос, сделаю к утру.
Заказ № 125 уже в пути.
Ремонт обойдётся в 2,5 млн рублей.
Тел. +7 912 345-67-89, спросить Олега.
Отправил тебе файлы, глянь потом.
Вот тебе и раз!
Кто последний, тот и платит.
Где тонко, там и рвётся.
Сколько стоит доставка до Казани?
У меня нет ни сил, ни желания.
Осталось только забрать документы и уехать.
Пожалуйста, не опаздывайте завтра.
Он сидел, думал и молчал.
Ничего себе, вот это новость!
Она вроде бы согласилась, но не точно.
Ребята, кто идёт на обед?
Дом стоит на берегу реки.
Мне бы кофе и поспать.
Больше чем уверен в этом.
Он лучше всех знает этот город.
Чёрт знает где он ходит.
Спроси у него, сколько это займёт.
Я вижу, кто пришёл, не слепой.
Всё, что нужно, уже куплено.
Это всё, что у меня есть.
Тот, кто ищет, всегда найдёт.
Он так устал, что сразу уснул.
Мы так и не узнали, кто это был.";

/// "Ofc" и "Tim?" - тоже настоящие слова, а "rock'n'roll" нет в словаре.
const AMBIGUOUS: [&str; 3] = ["Щас", "Ешь,", "Rock'n'roll"];

/// Готовый английский текст.
const EN: &str = "\
Hello, how are you?
I think you are right.
Let's meet at the station at 7 pm.
Thanks for the quick reply!
Please find the report attached.
I don't know what to do.
It's raining, so we stay home.
Can you send me the link?
I'm on my way.
Dear John, thank you for your letter.
Best regards, Anna.
The meeting is at 10:30 on Monday.
Ok, see you tomorrow.
Lol, that was funny.
Idk, maybe later.
Btw, did you see the game?
Omg, this is awesome!
Brb, five minutes.
Tbh I don't care.
Thx, that helped a lot.
Mr. Smith lives in New York.
Use e.g. a hammer or a saw.
We sell apples, pears, etc. in bulk.
The price is $25 per unit.
He said \"hello\" and left.
Why not?
A well-known author wrote this.
It was a state-of-the-art device.
She's got two kids.
You're welcome.
Dr. Brown is not available today.
My Wi-Fi is down again.
Rock'n'roll is not dead.
We should've known better.
Turn left, then right.
The quick brown fox jumps over the lazy dog.
Just do it.
Fix the bug and push the code.
Jump to the next line; press Enter.
Next week I'll be in Berlin.
Good luck with your exam!
Buy milk, bread and jam.
Extra large pizza, please.
Lunch is at noon, isn't it?
Kids love junk food.
Try again in an hour.
Yes, of course.
No, thanks.
The dog's bowl is empty.
Her new job's great, tbh.
Do not touch this.
Have a nice day!
What a day.
Should be fine now.
I'll call you when I get home.
Where did you put my keys?
Two of them left early.
Rust is fast; Go is simple.
He's a vegan (since 2015).
Quick question: is it open on Sunday?
Zoe and Jake went to Prague.
Let me know asap.
Her kids' room is a mess.
As far as I know, he left.
Give us five minutes, ok?
We're out of coffee again...
Yep, got it.
Nope, not yet.";

/// Набрано верно, вперемешку и не словами: трогать здесь нечего.
const MIXED: &str = "\
Ссылка на https://github.com/user/repo.git тут.
Пиши на ivan.petrov@mail.ru или в tg @ivan_p.
Запусти cargo build --release и потом npm install.
Открой C:\\Users\\Admin\\file.txt в Notepad++.
Обнови Python 3.12 до версии 3.13.1.
Файл config.ini лежит в %APPDATA%.
Мой ник в игре xX_Dima_Xx, добавляй.
Скинь PDF или docx на почту.
Посмотри на YouTube или в VK.
Купил iPhone 15 Pro за 100к.
Запустил git push origin main, но упало.
Функция getElementById вернула null.
Мне пришёл код A7-XK9 на вход.
Поставь Windows 11 и Office.
Set x=5; y=x*2 and print it.
Run git commit -m \"fix\" in src/main.rs please.
The function foo_bar(a, b) returns NULL.
Open http://localhost:8080/index.html?id=5 now.
Use ls -la | grep txt to find it.
Send it to john.doe+test@gmail.com today.
See issue #42 and PR #43.
The API returns JSON via HTTP/2.
My SSH key is in ~/.ssh/id_rsa.pub.
Set PATH=$HOME/bin:$PATH in bashrc.
Install kubectl, nginx, psql and ffmpeg.
Call Nguyen or Dmitry about the xlsx.";

fn field(ru: bool, live: bool, trusted: bool) -> Field {
    let mut f = Field::new(ru);
    f.e.reset(Ctx::Start, trusted);
    f.cfg.live = live;
    f
}

fn modes() -> impl Iterator<Item = (bool, bool)> {
    [(true, true), (true, false), (false, true), (false, false)].into_iter()
}

/// Сверяет все фразы и показывает сразу все расхождения.
fn check(lines: &str, mut run: impl FnMut(&str, bool, bool) -> String) {
    let mut bad = vec![];
    for (live, trusted) in modes() {
        for want in lines.lines() {
            let got = run(want, live, trusted);
            if got.trim_end() != want {
                bad.push(format!("live={live} trusted={trusted}\n  ждали {want}\n  вышло {got}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} ошибок:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn right_layout_is_untouched() {
    for (lines, ru) in [(RU, true), (EN, false)] {
        check(lines, |s, live, trusted| {
            let mut f = field(ru, live, trusted);
            f.keys(s).keys(" ");
            assert_eq!(f.ru, ru, "{s}");
            f.text
        });
    }
}

#[test]
fn wrong_layout_is_fixed() {
    for (lines, ru) in [(RU, true), (EN, false)] {
        check(lines, |s, live, trusted| {
            if AMBIGUOUS.iter().any(|a| s.starts_with(a)) {
                return s.into();
            }
            let mut f = field(!ru, live, trusted);
            f.typed(s, ru).typed(" ", ru);
            f.text
        });
    }
}

#[test]
fn mixed_text_is_untouched() {
    check(MIXED, |s, live, trusted| {
        let mut f = field(true, live, trusted);
        for w in s.split_inclusive(' ') {
            // пользователь сам переключает раскладку перед словом
            f.switch(!w.chars().any(|c| c.is_ascii_alphabetic()) && w.chars().any(char::is_alphabetic));
            f.keys(w);
        }
        f.keys(" ").text.clone()
    });
}

/// Сленг, команды, сокращения и фамилии в верной раскладке, каждое само по себе.
#[test]
fn lone_words_are_untouched() {
    let ru = "хз лол кек имхо спс пж плз крч норм го мб тг дз тз пк чё щас ваще ща ага угу хм ого эх бро чел краш кринж рофл жиза \
        вайб хейт юзать гуглить зум чат бот айди ник лс чс ору пон ппц блин ахаха хаха хех азаза мда тьфу ну-ну фыва олололо \
        ооо ип ндс инн снилс мфц жкх егэ огэ вуз гибдд рф сша мгу спбгу фсб мвд ржд втб сбер озон авито \
        гугл яндекс ютуб тикток юра оля уля щукин жуков юхин хрущёв цой ким ли хью джо эми зоя яна вэл дмитрич";
    let en = "idk btw omg lol brb tbh thx nvm pls gg wp ty np gn afk imo fyi asap diy faq rip smh ffs wtf lmao yolo bruh yeet sus \
        npm git ssh src cfg tmp usr cd ls rm mv cp sudo chmod grep awk sed vim tmux zsh ffmpeg systemctl kubectl nginx psql \
        json yaml toml html css js ts py rs cpp sql xml csv pdf docx xlsx png jpg gif svg mp3 usb hdmi ssd gpu cpu ram bios \
        vk ok tv uk usa nato nasa fbi cia bmw kfc ikea nvidia asus xiaomi huawei qwerty asdf wasd zxcv \
        nguyen dmitry yuri zhukov schmidt wójcik jfk khan xi ng ltd gmbh const async impl struct enum println printf malloc";
    let mut bad = vec![];
    for (words, ru) in [(ru, true), (en, false)] {
        for w in words.split_whitespace() {
            let mut f = field(ru, true, true);
            f.keys(w).keys(" ");
            if f.text.to_lowercase().trim_end() != w {
                bad.push(format!("{w} -> {}", f.text));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Набрано без заглавных и запятых: программа ставит только те, что есть в образце.
#[test]
fn never_adds_a_wrong_comma() {
    let (mut bad, mut hit, mut total) = (vec![], 0, 0);
    for want in RU.lines() {
        let mut f = field(true, true, true);
        f.keys(&want.replace(',', "").to_lowercase()).keys(" ");
        let words = |s: &str| s.split_whitespace().map(|w| w.ends_with(',')).collect::<Vec<_>>();
        let (w, g) = (words(want), words(&f.text));
        total += w.iter().filter(|x| **x).count();
        hit += w.iter().zip(&g).filter(|(a, b)| **a && **b).count();
        if w.iter().zip(&g).any(|(a, b)| !a && *b) || !f.text.starts_with(|c: char| c.is_uppercase()) {
            bad.push(format!("ждали {want}\n  вышло {}", f.text));
        }
    }
    println!("поставлено {hit} запятых из {total}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Простой генератор случайных чисел: прогон всегда один и тот же.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
}

const WORDS: &str = "привет что потому который но а наверное хотя бы если я не знаю как это vk.com hello the i'm ghbdtn руддщ \
    don't юля э, [ok] и/или т.д. x=5 ёж ещё? .net это так то есть нет да чем лучше 10 № :) - camelCase ДА из-за е2е \
    как дела где ты почему кто то нибудь из за по русски спасибо можно";

#[test]
fn random_typing_never_desyncs() {
    for seed in 1..=300u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut f = field(r.below(2) == 0, r.below(4) > 0, r.below(2) == 0);
        f.messenger = r.below(2) == 0;
        // начало того, что движок вправе менять
        let mut base = 0;
        let mut log = String::new();
        for _ in 0..200 {
            f.now += [5, 50, 300, 2000][r.below(4)];
            let op = r.below(44);
            let from = f.text.clone();
            let mut next = None;
            match op {
                0..=13 => {
                    let words: Vec<&str> = WORDS.split_whitespace().collect();
                    let w = words[r.below(words.len())];
                    log += w;
                    f.typed(w, r.below(8) > 0);
                }
                14..=17 => {
                    let c = crate::layout::from_scan(0x02 + r.below(0x34) as u32, r.below(5) == 0, r.below(9) == 0, f.ru);
                    let Some(c) = c else { continue };
                    log.push(c);
                    let held = r.below(6) == 0;
                    let ed = f.e.char(c, f.ru, held, f.now, &f.cfg);
                    if ed.is_none() {
                        f.text.push(c);
                    }
                    f.apply(ed);
                }
                18..=28 => {
                    log.push(' ');
                    f.keys(" ");
                }
                29..=32 => {
                    log.push('<');
                    f.keys("\u{8}");
                    base = base.min(f.text.chars().count());
                }
                33..=34 => {
                    log += "{Pause}";
                    let ed = f.e.convert(f.now, &f.cfg);
                    f.apply(ed);
                }
                35 => f.switch(!f.ru),
                36 => f.stuck = !f.stuck,
                37 => f.messenger = !f.messenger,
                40..=43 => {
                    log += "{пауза}";
                    let ed = f.e.idle(&f.cfg);
                    f.apply(ed);
                }
                38 => {
                    log += "{Enter}\n";
                    f.keys("\n");
                    next = Some(f.text.chars().count());
                }
                _ if r.below(2) == 0 => {
                    log += "{ctx}";
                    let line = f.text.rsplit('\n').next().unwrap_or("").to_string();
                    f.e.set_context(f.e.generation, &line, true);
                }
                _ => {
                    log += "{reset}";
                    f.e.reset([Ctx::Start, Ctx::Mid, Ctx::Unknown][r.below(3)], r.below(2) == 0);
                    next = Some(f.text.chars().count());
                }
            }
            let old: Vec<char> = from.chars().collect();
            let new: Vec<char> = f.text.chars().collect();
            let kept = base.min(old.len());
            assert!(
                new.len() >= kept && new[..kept] == old[..kept],
                "seed {seed}: тронут чужой текст\n{log}\n{from}\n{}",
                f.text
            );
            base = next.unwrap_or(base);
            let buf: String = f.e.buf.iter().map(|c| c.c).collect();
            assert!(f.text.ends_with(&buf), "seed {seed}: расхождение\n{log}\nполе  {}\nбуфер {buf}", f.text);
            assert!(f.e.buf.len() <= MAX + 1);
        }
    }
}

/// Повторный Pause возвращает то, что было до ручной смены раскладки.
#[test]
fn pause_twice_is_identity() {
    for w in WORDS.split_whitespace().chain(["Юникод", "хорошо", "'tis"]) {
        let mut f = field(!w.is_ascii(), true, true);
        f.cfg.layout = false;
        f.typed(w, f.ru).keys("");
        f.e.undo = None;
        let (text, ru) = (f.text.clone(), f.ru);
        for _ in 0..2 {
            let ed = f.e.convert(f.now, &f.cfg);
            f.apply(ed);
        }
        assert_eq!((f.text, f.ru), (text, ru));
    }
}
