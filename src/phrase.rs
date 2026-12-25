//! Сеть, которая видит фразу целиком: небольшой трансформер.
//! Обучение - `tools/train_pc.py`, веса для программы готовит `tools/pack.py`.

/// Знаки после слова: ничего, запятая, тире, точка, вопрос, восклицание, двоеточие.
pub const MARKS: usize = 7;
pub const DIM: usize = 256;
/// Больше слов сеть за раз не видит.
pub const WORDS: usize = LEN - 1;
const LEN: usize = 48;
const EMB: usize = 96;
const HEADS: usize = 4;
const HEAD: usize = DIM / HEADS;
const LAYERS: usize = 4;
const FF: usize = 768;
const WORD_BITS: u32 = 16;
const TAIL_BITS: u32 = 13;

/// Что сеть думает о месте после слова.
pub struct Place {
    /// Вход последнего слоя: по нему учится личная поправка.
    pub mid: [f32; DIM],
    pub score: [f32; MARKS],
    /// Больше нуля - слово пишут с заглавной.
    pub capital: f32,
}

fn hash(bytes: impl Iterator<Item = u8>) -> u32 {
    let h = bytes.fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    let h = (h ^ h >> 15).wrapping_mul(0x85EB_CA6B);
    h ^ h >> 13
}

/// Номера слова в таблицах: само слово двумя способами, его начало и окончание.
fn ids(w: &str) -> [usize; 4] {
    let w = if w.starts_with(char::is_alphabetic) { w } else { "0" };
    let n = w.chars().count();
    let cut = |k: usize| w.char_indices().nth(k).map_or(w.len(), |x| x.0);
    let tail = match n {
        0..=4 => w,
        5 | 6 => &w[cut(n - 2)..],
        _ => &w[cut(n - 3)..],
    };
    let h = hash(w.bytes());
    let stem = hash(b"^".iter().copied().chain(w[..cut(5)].bytes())) >> (32 - WORD_BITS);
    [h >> 16, h & 0xFFFF, stem, hash(tail.bytes()) >> (32 - TAIL_BITS)].map(|x| x as usize)
}

/// Непрочитанный остаток весов.
struct Rest<'a>(&'a [u8]);

impl<'a> Rest<'a> {
    fn bytes(&mut self, n: usize) -> &'a [u8] {
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a
    }
    fn floats(&mut self, n: usize) -> &'a [[u8; 4]] {
        self.bytes(n * 4).as_chunks().0
    }
    /// Строки `x` по `from` чисел -> строки по `to`.
    fn matrix(&mut self, x: &[f32], from: usize, to: usize) -> Vec<f32> {
        let (scale, m, bias) = (self.floats(to), self.bytes(from * to), self.floats(to));
        let mut out = Vec::with_capacity(x.len() / from * to);
        let (mut whole, mut sums) = (vec![0i16; from], vec![0i32; to]);
        for x in x.chunks_exact(from) {
            // целые числа процессор умножает вчетверо быстрее
            let top = x.iter().fold(1e-9f32, |a, b| a.max(b.abs()));
            let k = 2047.0 / top;
            whole.iter_mut().zip(x).for_each(|(w, x)| *w = (x * k).round_ties_even() as i16);
            dots(m, &whole, &mut sums);
            out.extend(sums.iter().zip(scale).zip(bias).map(|((d, s), b)| *d as f32 * f(s) / k + f(b)));
        }
        out
    }
    fn norm(&mut self, x: &[f32]) -> Vec<f32> {
        let (scale, bias) = (self.floats(DIM), self.floats(DIM));
        let mut out = x.to_vec();
        for row in out.as_chunks_mut::<DIM>().0 {
            let mean = row.iter().sum::<f32>() / DIM as f32;
            let var = row.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / DIM as f32;
            let k = 1.0 / (var + 1e-5).sqrt();
            for ((x, s), b) in row.iter_mut().zip(scale).zip(bias) {
                *x = (*x - mean) * k * f(s) + f(b);
            }
        }
        out
    }
}

fn f(x: &[u8; 4]) -> f32 {
    f32::from_le_bytes(*x)
}

/// Произведения строк `m` на `x`; длина строки кратна 16.
/// Не переполнится: 768 * 127 * 2047 < 2^31.
fn dots(m: &[u8], x: &[i16], out: &mut [i32]) {
    assert!(x.len().is_multiple_of(16) && m.len() == x.len() * out.len());
    #[cfg(target_arch = "x86_64")]
    // SAFETY: AVX2 проверен, SSE2 есть на любом x86-64; длины проверены выше
    unsafe {
        if std::arch::is_x86_feature_detected!("avx2") { dots_avx2(m, x, out) } else { dots_sse2(m, x, out) }
    }
    #[cfg(not(target_arch = "x86_64"))]
    for (row, out) in m.chunks_exact(x.len()).zip(out) {
        *out = row.iter().zip(x).map(|(a, b)| i32::from(*a as i8) * i32::from(*b)).sum();
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn dots_avx2(m: &[u8], x: &[i16], out: &mut [i32]) {
    use std::arch::x86_64::*;
    for (row, out) in m.chunks_exact(x.len()).zip(out) {
        let mut sum = _mm256_setzero_si256();
        for (a, b) in row.as_chunks::<16>().0.iter().zip(x.as_chunks::<16>().0) {
            // SAFETY: в каждом куске ровно 16 чисел
            let (a, b) = unsafe { (_mm_loadu_si128(a.as_ptr().cast()), _mm256_loadu_si256(b.as_ptr().cast())) };
            sum = _mm256_add_epi32(sum, _mm256_madd_epi16(_mm256_cvtepi8_epi16(a), b));
        }
        let half = _mm_add_epi32(_mm256_castsi256_si128(sum), _mm256_extracti128_si256::<1>(sum));
        let half = _mm_add_epi32(half, _mm_shuffle_epi32::<0b01_00_11_10>(half));
        *out = _mm_cvtsi128_si32(_mm_add_epi32(half, _mm_shuffle_epi32::<0b10_11_00_01>(half)));
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse2")]
unsafe fn dots_sse2(m: &[u8], x: &[i16], out: &mut [i32]) {
    use std::arch::x86_64::*;
    for (row, out) in m.chunks_exact(x.len()).zip(out) {
        let mut sum = _mm_setzero_si128();
        for (a, b) in row.as_chunks::<16>().0.iter().zip(x.as_chunks::<16>().0) {
            // SAFETY: в каждом куске ровно 16 чисел
            let (a, b0, b1) = unsafe {
                (_mm_loadu_si128(a.as_ptr().cast()), _mm_loadu_si128(b.as_ptr().cast()), _mm_loadu_si128(b[8..].as_ptr().cast()))
            };
            // байты со знаком -> 16 бит
            let (a0, a1) = (_mm_srai_epi16::<8>(_mm_unpacklo_epi8(a, a)), _mm_srai_epi16::<8>(_mm_unpackhi_epi8(a, a)));
            sum = _mm_add_epi32(sum, _mm_add_epi32(_mm_madd_epi16(a0, b0), _mm_madd_epi16(a1, b1)));
        }
        let half = _mm_add_epi32(sum, _mm_shuffle_epi32::<0b01_00_11_10>(sum));
        *out = _mm_cvtsi128_si32(_mm_add_epi32(half, _mm_shuffle_epi32::<0b10_11_00_01>(half)));
    }
}

fn attention(qkv: &[f32], n: usize) -> Vec<f32> {
    let mut out = vec![0.0; n * DIM];
    let part = |i: usize, kind: usize, h: usize| &qkv[(i * 3 + kind) * DIM + h * HEAD..][..HEAD];
    let mut w = vec![0.0f32; n];
    for h in 0..HEADS {
        for i in 0..n {
            let q = part(i, 0, h);
            for (j, w) in w.iter_mut().enumerate() {
                let mut sum = [0.0f32; 8];
                for (a, b) in q.as_chunks::<8>().0.iter().zip(part(j, 1, h).as_chunks::<8>().0) {
                    (0..8).for_each(|k| sum[k] += a[k] * b[k]);
                }
                *w = sum.iter().sum::<f32>() / (HEAD as f32).sqrt();
            }
            let top = w.iter().copied().fold(f32::MIN, f32::max);
            w.iter_mut().for_each(|w| *w = (*w - top).exp());
            let all: f32 = w.iter().sum();
            let to = &mut out[i * DIM + h * HEAD..][..HEAD];
            for (j, w) in w.iter().enumerate() {
                to.iter_mut().zip(part(j, 2, h)).for_each(|(o, v)| *o += w / all * v);
            }
        }
    }
    out
}

/// `words` - до [`WORDS`] слов в нижнем регистре, без "ё". `marks` - знак после каждого, если он уже
/// решён: 0..7. `done` - фраза закончена, иначе следующее слово ещё не набрано.
pub fn look(net: &[u8], words: &[&str], marks: &[Option<u8>], done: bool) -> Vec<Place> {
    assert!(words.len() <= WORDS && words.len() == marks.len());
    let mut net = Rest(net);
    let mut table = |bits: u32| (f(&net.floats(1)[0]), net.bytes(EMB << bits));
    let (words_by, word) = table(WORD_BITS);
    let (tails_by, tail) = table(TAIL_BITS);
    let n = words.len() + 1;
    // последняя строка - отметка о конце, слова у неё нет
    let mut x = vec![0.0f32; n * EMB];
    for (row, w) in x.as_chunks_mut::<EMB>().0.iter_mut().zip(words) {
        let [a, b, c, t] = ids(w);
        for (table, i, k) in [(word, a, words_by), (word, b, words_by), (word, c, words_by), (tail, t, tails_by)] {
            row.iter_mut().zip(&table[i * EMB..]).for_each(|(x, v)| *x += f32::from(*v as i8) * k);
        }
    }
    let mut x = net.matrix(&x, EMB, DIM);
    let (mark, pos) = (net.floats(10 * DIM), net.floats(LEN * DIM));
    for (i, row) in x.as_chunks_mut::<DIM>().0.iter_mut().enumerate() {
        let m = marks.get(i).map_or(8 + usize::from(done), |m| m.map_or(0, |m| usize::from(m) + 1));
        row.iter_mut().zip(&mark[m * DIM..]).zip(&pos[i * DIM..]).for_each(|((x, m), p)| *x += f(m) + f(p));
    }
    let add = |x: &mut [f32], y: Vec<f32>| x.iter_mut().zip(y).for_each(|(x, y)| *x += y);
    for _ in 0..LAYERS {
        let y = net.norm(&x);
        let y = net.matrix(&y, DIM, DIM * 3);
        add(&mut x, net.matrix(&attention(&y, n), DIM, DIM));
        let y = net.norm(&x);
        let mut y = net.matrix(&y, DIM, FF);
        y.iter_mut().for_each(|y| *y = y.max(0.0));
        add(&mut x, net.matrix(&y, FF, DIM));
    }
    let x = net.norm(&x[..words.len() * DIM]);
    let (score, capital) = (net.matrix(&x, DIM, MARKS), net.matrix(&x, DIM, 1));
    debug_assert!(net.0.is_empty());
    let (mid, score) = (x.as_chunks().0, score.as_chunks().0);
    mid.iter().zip(score).zip(capital).map(|((&mid, &score), capital)| Place { mid, score, capital }).collect()
}

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::*;

    #[test]
    fn fast_products_are_exact() {
        let m: Vec<u8> = (0..768 * 5).map(|i| (i * 37 % 255) as u8).collect();
        let x: Vec<i16> = (0..768).map(|i| (i * 91 % 4095 - 2047) as i16).collect();
        let plain: Vec<i32> =
            m.chunks(768).map(|r| r.iter().zip(&x).map(|(a, b)| i32::from(*a as i8) * i32::from(*b)).sum()).collect();
        let (mut a, mut b) = (vec![0; 5], vec![0; 5]);
        dots(&m, &x, &mut a);
        // SAFETY: SSE2 есть на любом x86-64
        unsafe { dots_sse2(&m, &x, &mut b) };
        assert_eq!((&a, &b), (&plain, &plain));
    }
}
