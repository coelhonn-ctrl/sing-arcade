//! Tipos do libretro.h usados pela Sing Arcade (só o que o frontend precisa).
#![allow(non_camel_case_types, dead_code)]
use std::ffi::{c_char, c_uint, c_void};

pub const API_VERSION: c_uint = 1;
pub const EXPERIMENTAL: c_uint = 0x10000;

pub mod env {
    use super::EXPERIMENTAL as X;
    pub const SET_ROTATION: u32 = 1;
    pub const GET_OVERSCAN: u32 = 2;
    pub const GET_CAN_DUPE: u32 = 3;
    pub const SET_MESSAGE: u32 = 6;
    pub const SHUTDOWN: u32 = 7;
    pub const SET_PERFORMANCE_LEVEL: u32 = 8;
    pub const GET_SYSTEM_DIRECTORY: u32 = 9;
    pub const SET_PIXEL_FORMAT: u32 = 10;
    pub const SET_INPUT_DESCRIPTORS: u32 = 11;
    pub const SET_KEYBOARD_CALLBACK: u32 = 12;
    pub const SET_DISK_CONTROL_INTERFACE: u32 = 13;
    pub const SET_HW_RENDER: u32 = 14;
    pub const GET_VARIABLE: u32 = 15;
    pub const SET_VARIABLES: u32 = 16;
    pub const GET_VARIABLE_UPDATE: u32 = 17;
    pub const SET_SUPPORT_NO_GAME: u32 = 18;
    pub const GET_LIBRETRO_PATH: u32 = 19;
    pub const SET_FRAME_TIME_CALLBACK: u32 = 21;
    pub const SET_AUDIO_CALLBACK: u32 = 22;
    pub const GET_RUMBLE_INTERFACE: u32 = 23;
    pub const GET_INPUT_DEVICE_CAPABILITIES: u32 = 24;
    pub const GET_LOG_INTERFACE: u32 = 27;
    pub const GET_PERF_INTERFACE: u32 = 28;
    pub const GET_CORE_ASSETS_DIRECTORY: u32 = 30;
    pub const GET_SAVE_DIRECTORY: u32 = 31;
    pub const SET_SYSTEM_AV_INFO: u32 = 32;
    pub const SET_PROC_ADDRESS_CALLBACK: u32 = 33;
    pub const SET_SUBSYSTEM_INFO: u32 = 34;
    pub const SET_CONTROLLER_INFO: u32 = 35;
    pub const SET_MEMORY_MAPS: u32 = 36 | X;
    pub const SET_GEOMETRY: u32 = 37;
    pub const GET_USERNAME: u32 = 38;
    pub const GET_LANGUAGE: u32 = 39;
    pub const GET_HW_RENDER_INTERFACE: u32 = 41 | X;
    pub const SET_SUPPORT_ACHIEVEMENTS: u32 = 42 | X;
    pub const SET_SERIALIZATION_QUIRKS: u32 = 44;
    pub const SET_HW_SHARED_CONTEXT: u32 = 44 | X;
    pub const GET_AUDIO_VIDEO_ENABLE: u32 = 47 | X;
    pub const GET_FASTFORWARDING: u32 = 49 | X;
    pub const GET_TARGET_REFRESH_RATE: u32 = 50 | X;
    pub const GET_INPUT_BITMASKS: u32 = 51 | X;
    pub const GET_CORE_OPTIONS_VERSION: u32 = 52;
    pub const SET_CORE_OPTIONS: u32 = 53;
    pub const SET_CORE_OPTIONS_INTL: u32 = 54;
    pub const SET_CORE_OPTIONS_DISPLAY: u32 = 55;
    pub const GET_PREFERRED_HW_RENDER: u32 = 56;
    pub const GET_DISK_CONTROL_INTERFACE_VERSION: u32 = 57;
    pub const SET_DISK_CONTROL_EXT_INTERFACE: u32 = 58;
    pub const GET_MESSAGE_INTERFACE_VERSION: u32 = 59;
    pub const SET_MESSAGE_EXT: u32 = 60;
    pub const GET_INPUT_MAX_USERS: u32 = 61;
    pub const SET_AUDIO_BUFFER_STATUS_CALLBACK: u32 = 62;
    pub const SET_MINIMUM_AUDIO_LATENCY: u32 = 63;
    pub const SET_FASTFORWARDING_OVERRIDE: u32 = 64;
    pub const SET_CONTENT_INFO_OVERRIDE: u32 = 65;
    pub const SET_CORE_OPTIONS_V2: u32 = 67;
    pub const SET_CORE_OPTIONS_V2_INTL: u32 = 68;
    pub const SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK: u32 = 69;
    pub const SET_VARIABLE: u32 = 70;
    pub const GET_THROTTLE_STATE: u32 = 71 | X;
    pub const GET_SAVESTATE_CONTEXT: u32 = 72 | X;
    pub const GET_JIT_CAPABLE: u32 = 74;
}

pub const PIXEL_0RGB1555: u32 = 0;
pub const PIXEL_XRGB8888: u32 = 1;
pub const PIXEL_RGB565: u32 = 2;

pub const HW_OPENGL: u32 = 1;
pub const HW_OPENGLES2: u32 = 2;
pub const HW_OPENGL_CORE: u32 = 3;
pub const HW_OPENGLES3: u32 = 4;
pub const HW_OPENGLES_VERSION: u32 = 5;

pub const DEVICE_JOYPAD: u32 = 1;
pub const DEVICE_MOUSE: u32 = 2;
pub const DEVICE_KEYBOARD: u32 = 3;
pub const DEVICE_ANALOG: u32 = 5;
pub const DEVICE_POINTER: u32 = 6;
pub const DEVICE_MASK: u32 = 0xff;
pub const DEVICE_ID_JOYPAD_MASK: u32 = 256;

pub mod joy {
    pub const B: u32 = 0;
    pub const Y: u32 = 1;
    pub const SELECT: u32 = 2;
    pub const START: u32 = 3;
    pub const UP: u32 = 4;
    pub const DOWN: u32 = 5;
    pub const LEFT: u32 = 6;
    pub const RIGHT: u32 = 7;
    pub const A: u32 = 8;
    pub const X: u32 = 9;
    pub const L: u32 = 10;
    pub const R: u32 = 11;
    pub const L2: u32 = 12;
    pub const R2: u32 = 13;
    pub const L3: u32 = 14;
    pub const R3: u32 = 15;
}

pub const MEMORY_SAVE_RAM: c_uint = 0;
pub const LANGUAGE_PORTUGUESE_BRAZIL: c_uint = 7;
pub const NUM_CORE_OPTION_VALUES_MAX: usize = 128;
pub const HW_FRAME_BUFFER_VALID: *const c_void = usize::MAX as *const c_void;

pub type EnvironmentFn = unsafe extern "C" fn(cmd: c_uint, data: *mut c_void) -> bool;
pub type VideoRefreshFn = unsafe extern "C" fn(data: *const c_void, w: c_uint, h: c_uint, pitch: usize);
pub type AudioSampleFn = unsafe extern "C" fn(l: i16, r: i16);
pub type AudioBatchFn = unsafe extern "C" fn(data: *const i16, frames: usize) -> usize;
pub type InputPollFn = unsafe extern "C" fn();
pub type InputStateFn = unsafe extern "C" fn(port: c_uint, device: c_uint, index: c_uint, id: c_uint) -> i16;
pub type ProcAddress = Option<unsafe extern "C" fn()>;
pub type HwGetFb = unsafe extern "C" fn() -> usize;
pub type HwGetProc = unsafe extern "C" fn(sym: *const c_char) -> ProcAddress;
pub type HwReset = Option<unsafe extern "C" fn()>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SystemInfo {
    pub library_name: *const c_char,
    pub library_version: *const c_char,
    pub valid_extensions: *const c_char,
    pub need_fullpath: bool,
    pub block_extract: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct GameGeometry {
    pub base_width: c_uint,
    pub base_height: c_uint,
    pub max_width: c_uint,
    pub max_height: c_uint,
    pub aspect_ratio: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct SystemTiming {
    pub fps: f64,
    pub sample_rate: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct SystemAvInfo {
    pub geometry: GameGeometry,
    pub timing: SystemTiming,
}

#[repr(C)]
pub struct GameInfo {
    pub path: *const c_char,
    pub data: *const c_void,
    pub size: usize,
    pub meta: *const c_char,
}

#[repr(C)]
pub struct Variable {
    pub key: *const c_char,
    pub value: *const c_char,
}

#[repr(C)]
pub struct Message {
    pub msg: *const c_char,
    pub frames: c_uint,
}

#[repr(C)]
pub struct MessageExt {
    pub msg: *const c_char,
    pub duration: c_uint,
    pub priority: c_uint,
    pub level: c_uint,
    pub target: c_uint,
    pub kind: c_uint,
    pub progress: i8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CoreOptionValue {
    pub value: *const c_char,
    pub label: *const c_char,
}

#[repr(C)]
pub struct CoreOptionDefinition {
    pub key: *const c_char,
    pub desc: *const c_char,
    pub info: *const c_char,
    pub values: [CoreOptionValue; NUM_CORE_OPTION_VALUES_MAX],
    pub default_value: *const c_char,
}

#[repr(C)]
pub struct CoreOptionsIntl {
    pub us: *const CoreOptionDefinition,
    pub local: *const CoreOptionDefinition,
}

#[repr(C)]
pub struct CoreOptionV2Category {
    pub key: *const c_char,
    pub desc: *const c_char,
    pub info: *const c_char,
}

#[repr(C)]
pub struct CoreOptionV2Definition {
    pub key: *const c_char,
    pub desc: *const c_char,
    pub desc_categorized: *const c_char,
    pub info: *const c_char,
    pub info_categorized: *const c_char,
    pub category_key: *const c_char,
    pub values: [CoreOptionValue; NUM_CORE_OPTION_VALUES_MAX],
    pub default_value: *const c_char,
}

#[repr(C)]
pub struct CoreOptionsV2 {
    pub categories: *const CoreOptionV2Category,
    pub definitions: *const CoreOptionV2Definition,
}

#[repr(C)]
pub struct CoreOptionsV2Intl {
    pub us: *const CoreOptionsV2,
    pub local: *const CoreOptionsV2,
}

#[repr(C)]
pub struct CoreOptionDisplay {
    pub key: *const c_char,
    pub visible: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HwRenderCallback {
    pub context_type: c_uint,
    pub context_reset: HwReset,
    pub get_current_framebuffer: Option<HwGetFb>,
    pub get_proc_address: Option<HwGetProc>,
    pub depth: bool,
    pub stencil: bool,
    pub bottom_left_origin: bool,
    pub version_major: c_uint,
    pub version_minor: c_uint,
    pub cache_context: bool,
    pub context_destroy: HwReset,
    pub debug_context: bool,
}

#[repr(C)]
pub struct PerfCounter {
    pub ident: *const c_char,
    pub start: u64,
    pub total: u64,
    pub call_cnt: u64,
    pub registered: bool,
}

#[repr(C)]
pub struct PerfCallback {
    pub get_time_usec: unsafe extern "C" fn() -> i64,
    pub get_cpu_features: unsafe extern "C" fn() -> u64,
    pub get_perf_counter: unsafe extern "C" fn() -> u64,
    pub perf_register: unsafe extern "C" fn(*mut PerfCounter),
    pub perf_start: unsafe extern "C" fn(*mut PerfCounter),
    pub perf_stop: unsafe extern "C" fn(*mut PerfCounter),
    pub perf_log: unsafe extern "C" fn(),
}

#[repr(C)]
pub struct LogCallback {
    pub log: unsafe extern "C" fn(level: i32, fmt: *const c_char, ...),
}

#[repr(C)]
pub struct RumbleInterface {
    pub set_rumble_state: unsafe extern "C" fn(port: c_uint, effect: c_uint, strength: u16) -> bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FrameTimeCallback {
    pub callback: Option<unsafe extern "C" fn(usec: i64)>,
    pub reference: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DiskControl {
    pub set_eject_state: Option<unsafe extern "C" fn(bool) -> bool>,
    pub get_eject_state: Option<unsafe extern "C" fn() -> bool>,
    pub get_image_index: Option<unsafe extern "C" fn() -> c_uint>,
    pub set_image_index: Option<unsafe extern "C" fn(c_uint) -> bool>,
    pub get_num_images: Option<unsafe extern "C" fn() -> c_uint>,
    pub replace_image_index: Option<unsafe extern "C" fn(c_uint, *const GameInfo) -> bool>,
    pub add_image_index: Option<unsafe extern "C" fn() -> bool>,
    pub set_initial_image: Option<unsafe extern "C" fn(c_uint, *const c_char) -> bool>,
    pub get_image_path: Option<unsafe extern "C" fn(c_uint, *mut c_char, usize) -> bool>,
    pub get_image_label: Option<unsafe extern "C" fn(c_uint, *mut c_char, usize) -> bool>,
}

#[repr(C)]
pub struct ThrottleState {
    pub mode: c_uint,
    pub rate: f32,
}

pub type KeyboardFn = unsafe extern "C" fn(down: bool, keycode: c_uint, character: u32, mods: u16);
