// Optional User32 composition path for non-activating background windows.
// Resolve dynamically and only use on surfaces owned by this process.
use super::*;
#[repr(C)]
struct Attribute {
    key: u32,
    value: *mut [u32; 4],
    size: usize,
}
type SetAttribute = unsafe extern "system" fn(HWND, *mut Attribute) -> i32;
pub fn enable(h: HWND) -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    unsafe {
        let Some(f) = GetProcAddress(
            GetModuleHandleW(w!("user32.dll")),
            c"SetWindowCompositionAttribute".as_ptr().cast(),
        ) else {
            return false;
        };
        let set = std::mem::transmute::<unsafe extern "system" fn() -> isize, SetAttribute>(f);
        let mut policy = [4, 0, 0x66302a22, 0];
        let mut data = Attribute {
            key: 19,
            value: &mut policy,
            size: size_of::<[u32; 4]>(),
        };
        set(h, &mut data) != 0
    }
}
