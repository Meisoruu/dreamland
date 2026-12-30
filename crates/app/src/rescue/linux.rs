//! Сбой в Linux — сигнал упавшему потоку; просьба закрыться (выключение компьютера, `kill`) — тоже сигнал.
#![allow(unsafe_code)]

use std::ffi::CStr;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering::SeqCst};

/// Дольше спасать мир не пытаемся, с
const LIMIT: u32 = 20;
const FALLS: [i32; 5] = [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT];
const ENDS: [i32; 3] = [libc::SIGTERM, libc::SIGHUP, libc::SIGINT];

/// Труба, которой обработчик будит спасателя: сам сигнал и место сбоя лежат рядом
static CALL: AtomicI32 = AtomicI32::new(-1);
static SIGNAL: AtomicI32 = AtomicI32::new(0);
static PLACE: AtomicUsize = AtomicUsize::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
/// Мир записан
static SAVED: AtomicBool = AtomicBool::new(false);

/// Поставить обработчики и запустить спасателя
pub fn listen(quiet: bool) {
    let mut ends = [0; 2];
    // SAFETY: место под два номера передано верно; труба живёт до конца программы
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return;
    }
    CALL.store(ends[1], SeqCst);
    if std::thread::Builder::new().name("спасатель".into()).spawn(move || watch(ends[0], quiet)).is_err() {
        return;
    }
    for signal in FALLS.into_iter().chain(ENDS) {
        // SAFETY: структура обнулена и заполнена целиком; обработчик делает только то, что внутри сигнала разрешено.
        // SA_ONSTACK — свой стек: обычный мог и кончиться
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = fell as extern "C" fn(i32, *mut libc::siginfo_t, *mut libc::c_void) as usize;
            action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK | libc::SA_RESTART;
            libc::sigemptyset(&raw mut action.sa_mask);
            libc::sigaction(signal, &raw const action, ptr::null_mut());
        }
    }
}

fn watch(call: i32, quiet: bool) {
    let mut byte = 0_u8;
    // SAFETY: читаем один байт в свою переменную; прерванное чтение повторяем
    while unsafe { libc::read(call, (&raw mut byte).cast(), 1) } != 1 {}
    let signal = SIGNAL.load(SeqCst);
    if ENDS.contains(&signal) {
        super::save("Система закрывает игру");
        crate::system::leave(0);
    }
    let place = module(PLACE.load(SeqCst));
    log::error!("Сбой программы: сигнал {} в {place}", name(signal));
    let world = super::save("Сбой программы");
    SAVED.store(true, SeqCst);
    if !quiet {
        super::tell(&place, world);
    }
    crate::system::die(); // после такого сбоя обычный выход ненадёжен
}

fn name(signal: i32) -> String {
    match signal {
        libc::SIGSEGV => "SIGSEGV".into(),
        libc::SIGBUS => "SIGBUS".into(),
        libc::SIGILL => "SIGILL".into(),
        libc::SIGFPE => "SIGFPE".into(),
        libc::SIGABRT => "SIGABRT".into(),
        n => n.to_string(),
    }
}

/// Упавший поток будит спасателя и ждёт; просьбу закрыться только передаёт
extern "C" fn fell(signal: i32, _: *mut libc::siginfo_t, context: *mut libc::c_void) {
    let falling = FALLS.contains(&signal);
    if !BUSY.swap(true, SeqCst) {
        SIGNAL.store(signal, SeqCst);
        // SAFETY: система передаёт живое описание потока; RIP — место, где он остановился
        if falling && let Some(c) = unsafe { context.cast::<libc::ucontext_t>().as_ref() } {
            PLACE.store(c.uc_mcontext.gregs[libc::REG_RIP as usize] as usize, SeqCst);
        }
        // SAFETY: write внутри сигнала разрешён; байт — свой
        unsafe { libc::write(CALL.load(SeqCst), [1_u8].as_ptr().cast(), 1) };
    }
    if falling {
        // SAFETY: sleep и _exit внутри сигнала разрешены. Программу закроет спасатель, не дождались — закрываемся сами
        unsafe {
            let mut left = LIMIT;
            while left > 0 {
                left = libc::sleep(left);
            }
            // Мир уже записан, но человек ещё читает окошко с ошибкой
            while SAVED.load(SeqCst) {
                libc::sleep(LIMIT);
            }
            libc::_exit(1);
        }
    }
}

/// Файл, в котором это место, и отступ в нём: `libGLX_nvidia.so.0+0x1234`. Папка не пишется
fn module(place: usize) -> String {
    // SAFETY: адрес только сравнивается с границами загруженных файлов; имя живёт, пока файл загружен
    unsafe {
        let mut info: libc::Dl_info = std::mem::zeroed();
        if libc::dladdr(place as *const _, &raw mut info) == 0 || info.dli_fname.is_null() {
            return format!("неизвестном месте {place:#x}");
        }
        let path = CStr::from_ptr(info.dli_fname).to_string_lossy();
        format!("{}+{:#x}", path.rsplit('/').next().unwrap_or_default(), place - info.dli_fbase as usize)
    }
}

/// Для проверок: упасть так, как падают драйверы
pub fn fall() {
    // SAFETY: нарочное обращение по нулевому адресу; дальше программу закрывает спасатель
    unsafe { ptr::null_mut::<u8>().write_volatile(1) };
}
