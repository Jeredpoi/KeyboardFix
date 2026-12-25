//! Договорённости между фоновой частью и окном (это два процесса одного exe).

/// Класс скрытого окна фоновой части.
pub const CORE_CLASS: &str = "KeyboardFixWindow";
/// Класс главного окна интерфейса.
pub const UI_CLASS: &str = "KeyboardFixUI";
const WM_APP: u32 = 0x8000;
/// Любой процесс -> фоновая часть: открой окно.
pub const WM_SHOW: u32 = WM_APP + 5;
/// В обе стороны: файл настроек изменился, перечитай.
pub const WM_RELOAD: u32 = WM_APP + 6;
/// Окно -> фоновая часть: exe заменён, завершайся (новую версию запускает окно с `--updated`).
pub const WM_QUIT_CORE: u32 = WM_APP + 7;
/// Окно -> фоновая часть: выученное изменили, перечитай его файл.
pub const WM_LEARNED: u32 = WM_APP + 9;
/// Фоновая часть -> окно: открой страницу wParam (см. PAGE_*).
pub const WM_PAGE: u32 = WM_APP + 8;
/// Свойство окна (SetPropW): пока оно есть, фоновая часть не трогает ввод - идёт тренировка.
pub const RAW_PROP: &str = "KeyboardFixRaw";

pub const PAGE_HOME: usize = 0;
pub const PAGE_TRAINER: usize = 1;
pub const PAGE_UPDATE: usize = 2;
pub const PAGE_MEMORY: usize = 3;
