use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::OnceLock;

use serde_json::Value;

use crate::voice::ASR_RATE;

const ALTERED_SEARCH_PATH: u32 = 0x8;
const ANSI: u32 = 0;
const PATH_BYTES: usize = 2048;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(file: *const u16, reserved: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn WideCharToMultiByte(
        page: u32,
        flags: u32,
        wide: *const u16,
        wide_len: c_int,
        out: *mut u8,
        out_len: c_int,
        default: *const c_char,
        used_default: *mut c_int,
    ) -> c_int;
}

type Ptr = *mut c_void;

type NewModel = unsafe extern "C" fn(*const c_char) -> Ptr;
type NewFree = unsafe extern "C" fn(Ptr, f32) -> Ptr;
type Accept = unsafe extern "C" fn(Ptr, *const c_char, c_int) -> c_int;
type Text = unsafe extern "C" fn(Ptr) -> *const c_char;
type Plain = unsafe extern "C" fn(Ptr);
type Level = unsafe extern "C" fn(c_int);

struct Api {
    model_new: NewModel,
    model_free: Plain,
    new: NewFree,
    accept: Accept,
    partial: Text,
    sentence: Text,
    last: Text,
    reset: Plain,
    free: Plain,
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn ansi(path: &Path) -> Option<CString> {
    let from = wide(path);
    let mut out = vec![0u8; PATH_BYTES];
    let mut lost = 0;
    let n = unsafe {
        WideCharToMultiByte(
            ANSI,
            0,
            from.as_ptr(),
            from.len() as c_int - 1,
            out.as_mut_ptr(),
            PATH_BYTES as c_int,
            std::ptr::null(),
            &raw mut lost,
        )
    };
    out.truncate(usize::try_from(n).ok().filter(|n| *n > 0 && lost == 0)?);
    CString::new(out).ok()
}

fn load(dll: &Path) -> Result<Api, String> {
    let module = unsafe { LoadLibraryExW(wide(dll).as_ptr(), std::ptr::null_mut(), ALTERED_SEARCH_PATH) };
    if module.is_null() {
        return Err(format!("cannot load the speech library ({})", std::io::Error::last_os_error()));
    }
    macro_rules! entry {
        ($name:literal, $kind:ty) => {{
            let at = unsafe { GetProcAddress(module, $name.as_ptr()) };
            if at.is_null() {
                return Err(format!("the speech library has no {}", $name.to_string_lossy()));
            }
            unsafe { std::mem::transmute::<Ptr, $kind>(at) }
        }};
    }
    let quiet = entry!(c"vosk_set_log_level", Level);
    unsafe { quiet(-1) };
    Ok(Api {
        model_new: entry!(c"vosk_model_new", NewModel),
        model_free: entry!(c"vosk_model_free", Plain),
        new: entry!(c"vosk_recognizer_new", NewFree),
        accept: entry!(c"vosk_recognizer_accept_waveform", Accept),
        partial: entry!(c"vosk_recognizer_partial_result", Text),
        sentence: entry!(c"vosk_recognizer_result", Text),
        last: entry!(c"vosk_recognizer_final_result", Text),
        reset: entry!(c"vosk_recognizer_reset", Plain),
        free: entry!(c"vosk_recognizer_free", Plain),
    })
}

fn api(dll: &Path) -> Result<&'static Api, String> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(|| load(dll)).as_ref().map_err(Clone::clone)
}

pub struct Model(Ptr, &'static Api);
pub struct Recognizer(Ptr, &'static Api);

unsafe impl Send for Model {}
unsafe impl Send for Recognizer {}

impl Model {
    pub fn open(dll: &Path, dir: &Path) -> Result<Model, String> {
        let api = api(dll)?;
        let path = ansi(dir).ok_or("the path of the speech model has letters this Windows cannot pass on")?;
        let model = unsafe { (api.model_new)(path.as_ptr()) };
        if model.is_null() { Err("the speech model does not load".into()) } else { Ok(Model(model, api)) }
    }

    pub fn listen(&self) -> Option<Recognizer> {
        let made = unsafe { (self.1.new)(self.0, ASR_RATE as f32) };
        (!made.is_null()).then_some(Recognizer(made, self.1))
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        unsafe { (self.1.model_free)(self.0) };
    }
}

impl Recognizer {
    /// Whether a sentence ended here. It is gone with the next sound, see `sentence`.
    pub fn feed(&self, pcm: &[u8]) -> bool {
        unsafe { (self.1.accept)(self.0, pcm.as_ptr().cast(), pcm.len() as c_int) == 1 }
    }

    fn text(&self, get: unsafe extern "C" fn(Ptr) -> *const c_char, key: &str) -> String {
        let raw = unsafe { get(self.0) };
        if raw.is_null() {
            return String::new();
        }
        let data: Value = serde_json::from_slice(unsafe { CStr::from_ptr(raw) }.to_bytes()).unwrap_or_default();
        data[key].as_str().unwrap_or("").to_string()
    }

    pub fn so_far(&self) -> String {
        self.text(self.1.partial, "partial")
    }

    pub fn sentence(&self) -> String {
        self.text(self.1.sentence, "text")
    }

    pub fn done(&self) -> String {
        let said = self.text(self.1.last, "text");
        unsafe { (self.1.reset)(self.0) };
        said
    }
}

impl Drop for Recognizer {
    fn drop(&mut self) {
        unsafe { (self.1.free)(self.0) };
    }
}
