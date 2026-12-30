//! Сбой в Windows: необработанное исключение любого потока.
#![allow(unsafe_code)]

use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::SeqCst};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, SetEvent, TerminateProcess, WaitForSingleObject,
};

/// Дольше спасать мир не пытаемся, мс
const LIMIT: u32 = 20_000;

/// Номера событий Windows; 0 — не создано
static CALL: AtomicUsize = AtomicUsize::new(0);
static SAFE: AtomicUsize = AtomicUsize::new(0);
static CODE: AtomicU32 = AtomicU32::new(0);
static PLACE: AtomicUsize = AtomicUsize::new(0);
static FELL: AtomicBool = AtomicBool::new(false);

/// Поставить обработчик и запустить спасателя
pub fn listen(quiet: bool) {
    // SAFETY: события без имени и прав; живут до конца программы
    let [call, safe] = unsafe { [CreateEventW(ptr::null(), 0, 0, ptr::null()), CreateEventW(ptr::null(), 1, 0, ptr::null())] };
    if call.is_null() || safe.is_null() {
        return;
    }
    CALL.store(call as usize, SeqCst);
    SAFE.store(safe as usize, SeqCst);
    let ready = std::thread::Builder::new().name("спасатель".into()).spawn(move || watch(quiet));
    if ready.is_ok() {
        // SAFETY: обработчик не берёт памяти и живёт всё время программы
        unsafe { SetUnhandledExceptionFilter(Some(fell)) };
    }
}

fn watch(quiet: bool) {
    // SAFETY: события созданы в `start` и не закрываются
    unsafe { WaitForSingleObject(CALL.load(SeqCst) as HANDLE, INFINITE) };
    let place = PLACE.load(SeqCst);
    log::error!("Сбой программы: код {:#x} в {}", CODE.load(SeqCst), module(place));
    let world = super::save("Сбой программы");
    // SAFETY: то же событие
    unsafe { SetEvent(SAFE.load(SeqCst) as HANDLE) };
    if !quiet {
        super::tell(&module(place), world);
    }
    crate::system::die(); // после такого сбоя обычный выход ненадёжен
}

/// Упавший поток будит спасателя и ждёт
unsafe extern "system" fn fell(info: *const EXCEPTION_POINTERS) -> i32 {
    if !FELL.swap(true, SeqCst) {
        // SAFETY: Windows передаёт живое описание сбоя
        if let Some(r) = unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) } {
            CODE.store(r.ExceptionCode.cast_unsigned(), SeqCst);
            PLACE.store(r.ExceptionAddress as usize, SeqCst);
        }
        // SAFETY: события созданы раньше, чем поставлен этот обработчик
        unsafe { SetEvent(CALL.load(SeqCst) as HANDLE) };
    }
    // SAFETY: те же события; не дождались мира — закрываемся, дождались — программу закроет спасатель
    unsafe {
        if WaitForSingleObject(SAFE.load(SeqCst) as HANDLE, LIMIT) != 0 {
            TerminateProcess(GetCurrentProcess(), 1);
        }
        WaitForSingleObject(GetCurrentProcess(), INFINITE);
    }
    1
}

/// Файл, в котором это место, и отступ в нём: `nvoglv64.dll+0x1234`. Папка не пишется
fn module(place: usize) -> String {
    let mut handle = ptr::null_mut();
    let mut name = [0_u16; 512];
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: адрес только сравнивается с границами загруженных файлов; длина буфера передана верно
    let length = unsafe {
        if GetModuleHandleExW(flags, place as *const u16, &mut handle) == 0 {
            return format!("неизвестном месте {place:#x}");
        }
        GetModuleFileNameW(handle, name.as_mut_ptr(), name.len() as u32)
    };
    let path = String::from_utf16_lossy(&name[..length as usize]);
    format!("{}+{:#x}", path.rsplit('\\').next().unwrap_or_default(), place - handle as usize)
}

/// Для проверок: упасть так, как падают драйверы
pub fn fall() {
    // SAFETY: нарочное обращение по нулевому адресу; дальше программу закрывает спасатель
    unsafe { ptr::null_mut::<u8>().write_volatile(1) };
}
