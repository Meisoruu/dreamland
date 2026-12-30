//! Замок папки данных: пока игра идёт, `lockfile` занят. Тот же файл держала прежняя игра на Electron, поэтому две
//! версии не откроют одни миры разом, а лаунчер видит, что игра запустилась.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// Живёт, пока идёт игра; пропал — файл удалён, папка свободна
pub struct Lock {
    _file: File,
    #[cfg(not(windows))]
    path: std::path::PathBuf,
}

/// None — папку уже держит другая игра
#[cfg(windows)]
pub fn take(data: &Path) -> io::Result<Option<Lock>> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    let mut options = OpenOptions::new();
    // Без права совместного доступа: пока файл открыт, второй раз его не откроет никто
    options.write(true).create(true).truncate(true).share_mode(0).custom_flags(DELETE_ON_CLOSE);
    match options.open(data.join("lockfile")) {
        Ok(file) => Ok(Some(Lock { _file: file })),
        Err(e) if crate::safe_file::is_busy(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// None — папку уже держит другая игра
#[cfg(not(windows))]
pub fn take(data: &Path) -> io::Result<Option<Lock>> {
    use std::fs::TryLockError;
    use std::os::unix::fs::MetadataExt;
    let path = data.join("lockfile");
    loop {
        let file = OpenOptions::new().write(true).create(true).truncate(false).open(&path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(e)) => return Err(e),
        }
        // Прежняя игра могла удалить файл между открытием и замком: тогда держим уже ничьё имя — берём заново
        let mine = file.metadata()?;
        if std::fs::metadata(&path).is_ok_and(|now| (now.dev(), now.ino()) == (mine.dev(), mine.ino())) {
            file.set_modified(std::time::SystemTime::now())?; // по времени лаунчер узнаёт о запуске
            return Ok(Some(Lock { _file: file, path }));
        }
    }
}

#[cfg(not(windows))]
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
