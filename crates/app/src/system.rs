//! Вызовы Windows, для которых в Rust нет безопасной обёртки.
#![allow(unsafe_code)]

use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, FillRect, HDC};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX, OSVERSIONINFOW};
use windows_sys::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, GetCurrentThread, SetPriorityClass, SetThreadPriority,
    THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_LOWEST, TerminateProcess,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClientRect, IsIconic, MB_ICONERROR, MB_OK, MessageBoxW, SW_RESTORE, SetForegroundWindow, ShowWindow,
    WM_ENDSESSION, WM_ERASEBKGND,
};

/// Игра — на ступень выше обычных программ, поток кадров — ещё на одну. Другие программы время от времени занимают
/// все ядра разом, и кадр терял на этом 15–50 мс раз в минуту: заметный рывок. Поднять один поток кадров мало —
/// он ждёт потоки драйвера видеокарты, а они живут в этой же программе
pub fn draw_first() {
    // SAFETY: обе функции отдают псевдо-дескрипторы этой программы и этого потока, закрывать их не нужно
    unsafe {
        SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
}

/// Генерация и сборка чанков уступают процессор кадру, а с другими программами остаются на равных
pub fn work_in_background() {
    // SAFETY: GetCurrentThread отдаёт псевдо-дескриптор этого потока, закрывать его не нужно
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
}

/// Сторож: если его не отпустить за `limit`, он напечатает `why` и закроет игру, даже когда она висит в драйвере
pub fn guard(limit: Duration, why: String) -> Sender<()> {
    let (hold, released) = channel();
    std::thread::spawn(move || {
        if released.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
            log::error!("{why}");
            println!("{why}");
            // SAFETY: закрываем только самих себя; обычный выход ждал бы тот же зависший драйвер
            unsafe { TerminateProcess(GetCurrentProcess(), 1) };
        }
    });
    hold
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

const CF_UNICODETEXT: u32 = 13;

/// Текст из буфера обмена
pub fn paste() -> Option<String> {
    // SAFETY: памятью владеет Windows, она живёт, пока буфер открыт; читаем не дальше её размера
    unsafe {
        if OpenClipboard(ptr::null_mut()) == 0 {
            return None;
        }
        let memory = GetClipboardData(CF_UNICODETEXT);
        let from = if memory.is_null() { ptr::null() } else { GlobalLock(memory).cast::<u16>().cast_const() };
        let text = (!from.is_null()).then(|| {
            let all = std::slice::from_raw_parts(from, GlobalSize(memory) / 2);
            let text = String::from_utf16_lossy(&all[..all.iter().position(|&c| c == 0).unwrap_or(all.len())]);
            GlobalUnlock(memory);
            text
        });
        CloseClipboard();
        text
    }
}

/// Показать окно игры, которая уже запущена. false — такого окна нет
pub fn show(class: &str) -> bool {
    let class = wide(class);
    // SAFETY: строка кончается нулём и жива до конца вызова; окно может закрыться в любой миг — тогда вызовы ничего не сделают
    unsafe {
        let window = FindWindowW(class.as_ptr(), ptr::null());
        if window.is_null() {
            return false;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
        true
    }
}

/// Положить текст в буфер обмена
pub fn copy(text: &str) -> bool {
    let text = wide(text);
    // SAFETY: память выделена под весь текст с завершающим нулём; после удачного SetClipboardData ею владеет Windows,
    // после неудачного освобождаем сами. Буфер обмена закрываем на любом пути
    unsafe {
        if OpenClipboard(ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2);
        let to = if memory.is_null() { ptr::null_mut() } else { GlobalLock(memory).cast::<u16>() };
        let mut done = false;
        if !to.is_null() {
            ptr::copy_nonoverlapping(text.as_ptr(), to, text.len());
            GlobalUnlock(memory);
            done = !SetClipboardData(CF_UNICODETEXT, memory).is_null();
        }
        if !done && !memory.is_null() {
            GlobalFree(memory);
        }
        CloseClipboard();
        done
    }
}

/// Windows, процессор и память. Имени компьютера и человека здесь нет
pub fn computer() -> [(&'static str, String); 3] {
    let mut os = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: обе функции заполняют переданную структуру, её размер записан в первом поле
    unsafe {
        RtlGetVersion(&mut os);
        GlobalMemoryStatusEx(&mut memory);
    }
    let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
    let gb = |b: u64| b as f64 / f64::from(1 << 30);
    // Windows 11 называет себя десятой, отличается только сборка
    let name = if os.dwBuildNumber >= 22_000 { "11".into() } else { os.dwMajorVersion.to_string() };
    [
        ("Система", format!("Windows {name} ({}.{}.{}, x64)", os.dwMajorVersion, os.dwMinorVersion, os.dwBuildNumber)),
        ("Процессор", format!("{}, потоков {threads}", processor())),
        ("Память", format!("{:.1} ГБ, свободно {:.1} ГБ", gb(memory.ullTotalPhys), gb(memory.ullAvailPhys))),
    ]
}

/// Название, которое процессор сообщает сам
fn processor() -> String {
    use std::arch::x86_64::__cpuid;
    if __cpuid(0x8000_0000).eax < 0x8000_0004 {
        return "неизвестен".into();
    }
    let parts = (0x8000_0002..=0x8000_0004).map(__cpuid);
    let bytes: Vec<u8> = parts.flat_map(|r| [r.eax, r.ebx, r.ecx, r.edx]).flat_map(u32::to_le_bytes).collect();
    String::from_utf8_lossy(&bytes).trim_matches(['\0', ' ']).to_owned()
}

/// Пока видеокарта готовит первый кадр, окно красим сами: иначе оно белое
static PAINT: AtomicBool = AtomicBool::new(true);

pub fn painted() {
    PAINT.store(false, Relaxed);
}

/// Слушать то, чего не показывает winit: конец сеанса Windows. Окно — своё, вызывать из его потока
pub fn listen(window: isize) {
    // SAFETY: окно живо и создано этим же потоком; обработчик живёт всё время программы, Windows снимает его вместе с окном
    unsafe { SetWindowSubclass(window as HWND, Some(heard), 1, 0) };
}

unsafe extern "system" fn heard(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    // Компьютер выключают: после ответа на это сообщение Windows закроет программу
    if message == WM_ENDSESSION && w != 0 {
        crate::rescue::save("Завершение сеанса Windows");
    }
    // SAFETY: Windows передаёт живое окно и его холст; кисть своя, удаляем её здесь же
    unsafe {
        if message == WM_ERASEBKGND && PAINT.load(Relaxed) {
            let mut area = RECT::default();
            GetClientRect(window, &mut area);
            let brush = CreateSolidBrush(0x12_1d2b); // #2b1d12, байты наоборот
            FillRect(w as HDC, &area, brush);
            DeleteObject(brush);
            return 1;
        }
        DefSubclassProc(window, message, w, l)
    }
}

/// Окошко с ошибкой — на случай, когда своё окно открыть не вышло
pub fn complain(text: &str) {
    let (text, title) = (wide(text), wide("dreamland"));
    // SAFETY: обе строки живы до конца вызова и кончаются нулём
    unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::StationsAndDesktops::{CreateWindowStationW, SetProcessWindowStation};

    use super::*;

    #[test]
    fn copies_the_report() {
        const ALL_ACCESS: u32 = 0x37f;
        // SAFETY: своя оконная станция — свой буфер обмена. Настоящий, с тем, что скопировал человек, тест не трогает
        unsafe {
            let station = CreateWindowStationW(ptr::null(), 0, ALL_ACCESS, ptr::null());
            assert!(!station.is_null() && SetProcessWindowStation(station) != 0, "нет своей станции");
        }
        let text = "Всего: средний 240 FPS\r\nПроцессор — «Core i7»";
        assert!(copy(text));
        assert_eq!(paste().as_deref(), Some(text));
    }
}
