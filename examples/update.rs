//! Проверка обновления на настоящем релизе: `update.exe путь\к\копии.exe`.
//! Файл должен замениться опубликованной версией.
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use keyboardfix::update::*;
    let exe = std::path::PathBuf::from(std::env::args().nth(1).expect("путь к exe"));
    let release = latest().expect("проверка");
    println!("на GitHub: {release:?}");
    install(&release, &exe).expect("установка");
    assert_eq!(sha256(&std::fs::read(&exe).unwrap()), release.hash);
    cleanup(&exe);
    assert!(!exe.with_extension("old").exists());
    let bad = Release { hash: "0".repeat(64), ..release.clone() };
    println!("подменённый файл: {}", install(&bad, &exe).expect_err("должен быть отклонён"));
    assert_eq!(sha256(&std::fs::read(&exe).unwrap()), release.hash);
    println!("обновление работает");
}
