//! Точность детектора: `cargo run --release --example eval -- ru.txt en.txt`
//! Формат файла: "слово частота" в строке.
use keyboardfix::{
    lang::{wrong_layout, wrong_start},
    layout::swap,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    for (path, ru) in [(&args[0], true), (&args[1], false)] {
        let text = std::fs::read_to_string(path).unwrap();
        let (mut miss, mut bad) = (vec![], vec![]);
        let (mut total, mut wm, mut wb, mut n) = (0.0, 0.0, 0.0, 0);
        for line in text.lines() {
            let (w, f) = line.split_once(' ').unwrap();
            let f: f64 = f.parse().unwrap();
            let right: Vec<char> = w.chars().collect();
            let wrong: Vec<char> = right.iter().map(|&c| swap(c, ru)).collect();
            total += f;
            n += 1;
            if !wrong_layout(&wrong, !ru, false) {
                miss.push(w);
                wm += f;
            }
            if wrong_layout(&right, ru, false) {
                bad.push(w);
                wb += f;
            }
        }
        // исправление на лету: сколько слов ловится до пробела, на какой букве, и ложные
        for confirmed in [false, true] {
            let (mut hit, mut at, mut long, mut bad) = (0.0, 0.0, 0.0, vec![]);
            for line in text.lines() {
                let (w, f) = line.split_once(' ').unwrap();
                let f: f64 = f.parse().unwrap();
                let right: Vec<char> = w.chars().collect();
                let wrong: Vec<char> = right.iter().map(|&c| swap(c, ru)).collect();
                if right.len() > 3 {
                    long += f;
                    if let Some(n) = (3..=right.len()).find(|&n| wrong_start(&wrong[..n], !ru, confirmed)) {
                        hit += f;
                        at += f * n as f64;
                    }
                }
                for tail in ["", ".", ",", ";", "'", "\"", ":", "?", "!"] {
                    let t: Vec<char> = right.iter().copied().chain(tail.chars()).collect();
                    if (3..=t.len()).any(|n| wrong_start(&t[..n], ru, confirmed)) {
                        bad.push(t.iter().collect::<String>());
                    }
                }
            }
            println!(
                "{path} на лету ({confirmed}): {:.1}% слов от 4 букв, в среднем на {:.2} букве; ложных {}: {:?}",
                hit / long * 100.0,
                at / hit,
                bad.len(),
                &bad[..bad.len().min(30)]
            );
        }
        println!("{path}: слов {n}");
        println!("  не исправлено {} ({:.2}% по частоте): {:?}", miss.len(), wm / total * 100.0, &miss[..miss.len().min(40)]);
        println!("  ложных {} ({:.3}% по частоте): {:?}", bad.len(), wb / total * 100.0, &bad[..bad.len().min(40)]);
    }
}
