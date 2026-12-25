//! Сверка сети фразы с PyTorch и её скорость: `phrase веса < фразы`, в строке `0|1 слова...`
use keyboardfix::phrase::look;

fn main() {
    let net = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    for line in std::io::stdin().lines() {
        let line = line.unwrap();
        let w: Vec<&str> = line.split(' ').collect();
        let t = std::time::Instant::now();
        let r = look(&net, &w[1..], &vec![None; w.len() - 1], w[0] == "1");
        eprintln!("{} слов: {:.2} мс", w.len() - 1, t.elapsed().as_secs_f64() * 1e3);
        for p in r {
            println!("{} {}", p.score.map(|x| format!("{x:.3}")).join(" "), p.capital);
        }
    }
}
