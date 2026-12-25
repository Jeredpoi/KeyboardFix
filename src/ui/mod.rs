//! Окно программы: отдельный процесс, запускается фоновой частью с `--ui`.

use std::path::PathBuf;

/// `config` - файл настроек (рядом с ним progress.ini), `page` - ipc::PAGE_*.
pub fn run(_config: PathBuf, _page: usize) {}
