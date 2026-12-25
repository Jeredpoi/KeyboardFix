//! Показывает, что станет с набранными строками: `cargo run --example type < фразы.txt`
//! В конце каждой строки - пауза, затем двойной пробел.
use keyboardfix::{
    config::Config,
    engine::{Ctx, Edit, Engine},
};

fn main() {
    let cfg = Config::default();
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let mut e = Engine::default();
        e.reset(Ctx::Start, true);
        let mut text = String::new();
        let mut now = 0;
        let apply = |text: &mut String, edit: Option<Edit>, key: &str| match edit {
            Some(x) => {
                for _ in 0..x.back {
                    text.pop();
                }
                *text += &x.text;
                if key == " " {
                    text.push(' ');
                }
            }
            None => *text += key,
        };
        for c in line.chars() {
            now += 1000;
            let ru = !c.is_ascii();
            let edit = if c == ' ' { e.space(now, false, &cfg) } else { e.char(c, ru, false, now, &cfg) };
            apply(&mut text, edit, &c.to_string());
        }
        let edit = e.idle(&cfg);
        apply(&mut text, edit, "");
        print!("{text}   =>   ");
        for _ in 0..2 {
            now += 100;
            let edit = e.space(now, false, &cfg);
            apply(&mut text, edit, " ");
        }
        println!("{}", text.trim_end());
    }
}
