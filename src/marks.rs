//! Крошечная нейросеть пунктуации: по словам вокруг решает, какой знак нужен.
//! Слово и его окончание превращаются в векторы, дальше два полносвязных слоя.
//! Веса - `data/*.net`, обучение - `examples/train.rs` и `tools/train.py`.

/// Знаки между словами: ничего, запятая, тире, конец предложения.
pub const GAP: usize = 4;
/// Знаки в конце: точка, вопрос, восклицание.
pub const END: usize = 3;
/// Следующее слово ещё не набрано.
pub const PENDING: &str = "\u{1}";
/// Дальше ничего нет: фраза закончена.
pub const LAST: &str = "\u{2}";

/// Размер вектора слова.
const DIM: usize = 48;
const TAIL_BITS: u32 = 13;
/// Сколько слов слева видит сеть.
const LEFT: usize = 8;
/// И сколько справа.
pub const RIGHT: usize = 3;
const SLOTS: usize = LEFT + RIGHT + 2;
/// Длины и расстояния, по 8 значений, и отдельные признаки.
const EXTRA: usize = 3 * 8 + LEFT + 1;
const HIDDEN: usize = 160;
/// Последний слой: по нему же учится личная поправка (`learn.rs`).
pub const MID: usize = 64;
const END_SLOTS: usize = 8;
pub const END_WORDS: usize = 24;

const NETS: [&[u8]; 2] = [include_bytes!("../data/en.net"), include_bytes!("../data/ru.net")];

const OPENERS: [&str; 2] = [
    " if when while because although though since unless until after before who which that where as what how once whether ",
    " если когда что чтобы как который которая которое которые которого которой которых которому которым котором которую \
     пока хотя где куда откуда потому раз будто словно поскольку ли кто почему зачем чем кого сколько ",
];

/// Номера слова и его окончания в таблицах.
pub type Id = [u16; 2];

fn hash(s: &str) -> u32 {
    let h = s.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    let h = (h ^ h >> 15).wrapping_mul(0x85EB_CA6B);
    h ^ h >> 13
}

pub fn id(w: &str) -> Id {
    let w = if w.starts_with(|c: char| c.is_numeric()) { "0" } else { w };
    [(hash(w) >> 16) as u16, (hash(tail(w)) >> (32 - TAIL_BITS)) as u16]
}

/// Окончание: грамматическая форма без словаря.
fn tail(w: &str) -> &str {
    let n = w.chars().count();
    if n <= 4 {
        return w;
    }
    let keep = if n > 6 { 3 } else { 2 };
    &w[w.char_indices().nth(n - keep).map_or(0, |x| x.0)..]
}

/// Что видит сеть, решая о промежутке между словами.
pub struct GapInput {
    pub ids: [Id; SLOTS],
    /// Слов после запятой, слов в предложении, слов после союза - до 7.
    pub count: [u8; 3],
    /// Биты: после какого из слов слева стоит запятая; старший - союз в текущей части.
    pub flags: u16,
}

/// `left` - слова предложения до промежутка, `commas` - после каких уже стоит знак,
/// `right` - слова после него.
pub fn gap_input(left: &[&str], commas: &[bool], right: [&str; RIGHT], ru: bool) -> GapInput {
    let n = left.len();
    let mut ids = [id(""); SLOTS];
    let mut flags = 0;
    for i in 0..LEFT.min(n) {
        ids[i] = id(left[n - 1 - i]);
        flags |= u16::from(commas[n - 1 - i]) << i;
    }
    let part = commas.iter().rposition(|c| *c).map_or(0, |i| i + 1);
    let opener = left.iter().rposition(|w| OPENERS[ru as usize].contains(&format!(" {w} ")));
    for i in 0..RIGHT {
        ids[LEFT + i] = id(right[i]);
    }
    ids[LEFT + RIGHT] = id(left[0]);
    ids[LEFT + RIGHT + 1] = opener.map_or(id(""), |i| id(left[i]));
    flags |= u16::from(opener.is_some_and(|i| i >= part)) << LEFT;
    let count = [n - part, n, opener.map_or(0, |i| n - i)].map(|x| x.min(7) as u8);
    GapInput { ids, count, flags }
}

/// Ответ сети до перевода в вероятности: личная поправка прибавляется к нему.
pub struct Answer<const N: usize> {
    pub mid: Vec<f32>,
    pub score: [f32; N],
}

/// Веса: таблицы векторов по байту с общим масштабом, затем слои в f32.
struct Net {
    words: &'static [u8],
    tails: &'static [u8],
    scale: f32,
    /// Слои: до промежутка и до конца предложения.
    rest: &'static [u8],
}

impl Net {
    fn new(ru: bool) -> Self {
        let all = NETS[ru as usize];
        let f = |i: usize| u32::from_le_bytes(all[i..i + 4].try_into().unwrap());
        let (scale, words) = (f32::from_bits(f(0)), f(4) as usize * DIM);
        let (words, rest) = all[8..].split_at(words);
        let (tails, rest) = rest.split_at(DIM << TAIL_BITS);
        Self { words, tails, scale, rest }
    }
    fn vector(&self, id: Id) -> [f32; DIM] {
        let row = |t: &[u8], i: usize| -> [f32; DIM] { std::array::from_fn(|k| f32::from(t[i * DIM + k] as i8)) };
        // у английской таблицы строк меньше
        let w = row(self.words, usize::from(id[0]) % (self.words.len() / DIM));
        let t = row(self.tails, id[1].into());
        std::array::from_fn(|k| (w[k] + t[k]) * self.scale)
    }
    /// Следующий слой: матрица `out` x `x.len()`, затем сдвиги.
    fn layer(&mut self, x: &[f32], out: usize) -> Vec<f32> {
        let (m, rest) = self.rest.split_at((x.len() + 1) * out * 4);
        self.rest = rest;
        let (m, bias) = m.as_chunks::<4>().0.split_at(x.len() * out);
        m.chunks_exact(x.len()).zip(bias).map(|(row, b)| dot(row, x) + f32::from_le_bytes(*b)).collect()
    }
    fn run<const N: usize>(&mut self, x: &[f32]) -> Answer<N> {
        let relu = |v: Vec<f32>| v.into_iter().map(|x| x.max(0.0)).collect::<Vec<_>>();
        let h = relu(self.layer(x, HIDDEN));
        let mid = relu(self.layer(&h, MID));
        let score = self.layer(&mid, N).try_into().unwrap();
        Answer { mid, score }
    }
}

/// Скалярное произведение по 8 чисел сразу: так его ускоряет компилятор.
fn dot(row: &[[u8; 4]], x: &[f32]) -> f32 {
    let mut sum = [0.0f32; 8];
    for (a, b) in row.chunks(8).zip(x.chunks(8)) {
        for (s, (a, b)) in sum.iter_mut().zip(a.iter().zip(b)) {
            *s += f32::from_le_bytes(*a) * b;
        }
    }
    sum.iter().sum()
}

fn one_hot(x: &mut Vec<f32>, n: u8) {
    x.extend((0..8).map(|i| f32::from(u8::from(i == n))));
}

/// Промежуток: ничего, запятая, тире, конец предложения.
pub fn gap(left: &[&str], commas: &[bool], right: [&str; RIGHT], ru: bool) -> Answer<GAP> {
    let input = gap_input(left, commas, right, ru);
    let mut net = Net::new(ru);
    let mut x = Vec::with_capacity(SLOTS * DIM + EXTRA);
    input.ids.iter().for_each(|&i| x.extend(net.vector(i)));
    input.count.iter().for_each(|&n| one_hot(&mut x, n));
    x.extend((0..=LEFT).map(|i| f32::from(input.flags >> i & 1)));
    net.run(&x)
}

/// Конец: точка, вопрос, восклицание.
pub fn end(words: &[&str], ru: bool) -> Answer<END> {
    let mut net = Net::new(ru);
    // слои промежутка лежат раньше
    let skip = (SLOTS * DIM + EXTRA + 1) * HIDDEN + (HIDDEN + 1) * MID + (MID + 1) * GAP;
    net.rest = &net.rest[skip * 4..];
    let n = words.len();
    let at = |i: Option<usize>| i.and_then(|i| words.get(i)).copied().unwrap_or("");
    let mut x = Vec::with_capacity((END_SLOTS + 1) * DIM + 8);
    (0..END_SLOTS / 2).for_each(|i| x.extend(net.vector(id(at(Some(i))))));
    (0..END_SLOTS / 2).for_each(|i| x.extend(net.vector(id(at(n.checked_sub(i + 1))))));
    // и все слова вместе
    let seen = &words[..n.min(END_WORDS)];
    let mut mean = [0.0; DIM];
    for w in seen {
        mean.iter_mut().zip(net.vector(id(w))).for_each(|(m, v)| *m += v / seen.len() as f32);
    }
    x.extend(mean);
    one_hot(&mut x, n.min(7) as u8);
    net.run(&x)
}

pub fn softmax<const N: usize>(s: [f32; N]) -> [f32; N] {
    let top = s.iter().copied().fold(f32::MIN, f32::max);
    let e = s.map(|x| (x - top).exp());
    let sum: f32 = e.iter().sum();
    e.map(|x| x / sum)
}
