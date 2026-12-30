//! Замок папки данных: пока игра идёт, `lockfile` открыт без права совместного доступа. Тот же файл держала прежняя
//! игра на Electron, поэтому две версии не откроют одни миры разом, а лаунчер видит, что игра запустилась.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

use crate::safe_file::is_busy;

/// Живёт, пока идёт игра; пропал — файл удалён, папка свободна
pub struct Lock(#[allow(dead_code)] File);

/// None — папку уже держит другая игра
pub fn take(data: &Path) -> io::Result<Option<Lock>> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const DELETE_ON_CLOSE: u32 = 0x0400_0000;
        options.share_mode(0).custom_flags(DELETE_ON_CLOSE);
    }
    match options.open(data.join("lockfile")) {
        Ok(file) => Ok(Some(Lock(file))),
        Err(e) if is_busy(&e) => Ok(None),
        Err(e) => Err(e),
    }
}
