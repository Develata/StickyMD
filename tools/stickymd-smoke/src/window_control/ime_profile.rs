//! Test-only TSF input-profile activation with explicit restoration.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-verification-harness

use std::ffi::c_void;
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use super::WindowHandle;
use crate::input_method::{Guid, MICROSOFT_PINYIN, TextService, WETYPE};

mod active;
pub(crate) use active::active_input_method;
#[cfg(test)]
pub(crate) use active::window_keyboard_layout;

const S_OK: i32 = 0;
const COINIT_APARTMENTTHREADED: u32 = 0x2;
const CLSCTX_INPROC_SERVER: u32 = 0x1;
const TF_PROFILETYPE_INPUTPROCESSOR: u32 = 1;
const TF_IPPMF_FORSESSION: u32 = 0x2000_0000;
const TF_IPP_FLAG_ENABLED: u32 = 0x2;
const WM_INPUTLANGCHANGEREQUEST: u32 = 0x0050;
const WM_IME_CONTROL: u32 = 0x0283;
const IMC_GETCONVERSIONMODE: usize = 0x0001;
const IMC_SETCONVERSIONMODE: usize = 0x0002;
const IMC_GETOPENSTATUS: usize = 0x0005;
const IMC_SETOPENSTATUS: usize = 0x0006;
const IME_CMODE_NATIVE: isize = 0x0001;
const PROFILE_TIMEOUT: Duration = Duration::from_secs(3);

const CLSID_TF_INPUT_PROCESSOR_PROFILES: Guid =
    Guid::from_u128(0x33C5_3A50_F456_4884_B049_85FD_643E_CFED);
const IID_INPUT_PROCESSOR_PROFILE_MGR: Guid =
    Guid::from_u128(0x71C6_E74C_0F28_11D8_A82A_0006_5B84_435C);
const GUID_TFCAT_TIP_KEYBOARD: Guid = Guid::from_u128(0x3474_5C63_B2F0_4784_8B67_5E12_C870_1A31);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ImeProfile {
    MicrosoftPinyin,
    WeType,
}

impl ImeProfile {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::MicrosoftPinyin => "Microsoft Pinyin",
            Self::WeType => "WeType",
        }
    }

    const fn service(self) -> TextService {
        match self {
            Self::MicrosoftPinyin => MICROSOFT_PINYIN,
            Self::WeType => WETYPE,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct NativeProfile {
    profile_type: u32,
    language: u16,
    class: Guid,
    profile: Guid,
    category: Guid,
    substitute_layout: isize,
    capabilities: u32,
    keyboard_layout: isize,
    flags: u32,
}

#[repr(C)]
struct UnknownVTable {
    query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct ProfileManagerVTable {
    base: UnknownVTable,
    activate_profile: unsafe extern "system" fn(
        *mut c_void,
        u32,
        u16,
        *const Guid,
        *const Guid,
        isize,
        u32,
    ) -> i32,
    deactivate_profile: usize,
    get_profile: unsafe extern "system" fn(
        *mut c_void,
        u32,
        u16,
        *const Guid,
        *const Guid,
        isize,
        *mut NativeProfile,
    ) -> i32,
    enum_profiles: usize,
    release_input_processor: usize,
    register_profile: usize,
    unregister_profile: usize,
    get_active_profile:
        unsafe extern "system" fn(*mut c_void, *const Guid, *mut NativeProfile) -> i32,
}

#[repr(C)]
struct ProfileManager {
    vtable: *const ProfileManagerVTable,
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *const c_void, concurrency: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: *const Guid,
        outer: *mut c_void,
        context: u32,
        interface: *const Guid,
        result: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "imm32")]
unsafe extern "system" {
    fn ImmGetDefaultIMEWnd(window: isize) -> isize;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetKeyboardLayout(thread_id: u32) -> isize;
    fn GetWindowThreadProcessId(window: isize, process_id: *mut u32) -> u32;
    fn PostMessageW(window: isize, message: u32, wparam: usize, lparam: isize) -> i32;
    fn SendMessageW(window: isize, message: u32, wparam: usize, lparam: isize) -> isize;
}

pub(crate) fn set_ime_open_status(window: WindowHandle, open: bool) -> Result<(), String> {
    let ime_window = default_ime_window(window)?;
    send_ime_control(ime_window, IMC_SETOPENSTATUS, isize::from(open))?;
    let observed = send_ime_query(ime_window, IMC_GETOPENSTATUS) != 0;
    if observed != open {
        return Err(format!(
            "StickyMD IME open status acknowledgement mismatch: requested={open} observed={observed}"
        ));
    }
    Ok(())
}

/// Read the target thread's native open status without changing profile, focus or mode.
pub(crate) fn ime_open_status(window: WindowHandle) -> Result<bool, String> {
    Ok(send_ime_query(default_ime_window(window)?, IMC_GETOPENSTATUS) != 0)
}

pub(crate) fn set_ime_native_mode(window: WindowHandle, native: bool) -> Result<(), String> {
    let ime_window = default_ime_window(window)?;
    let mode = if native { IME_CMODE_NATIVE } else { 0 };
    send_ime_control(ime_window, IMC_SETCONVERSIONMODE, mode)?;
    let observed = send_ime_query(ime_window, IMC_GETCONVERSIONMODE);
    if (observed & IME_CMODE_NATIVE != 0) != native {
        return Err(format!(
            "StickyMD IME conversion acknowledgement mismatch: requested_native={native} observed_mode=0x{observed:x}"
        ));
    }
    Ok(())
}

fn default_ime_window(window: WindowHandle) -> Result<isize, String> {
    // SAFETY: WindowHandle contains the borrowed live StickyMD HWND selected by
    // exact-candidate process ownership. The returned default IME HWND is also
    // borrowed and exists specifically to receive WM_IME_CONTROL.
    let ime_window = unsafe { ImmGetDefaultIMEWnd(window.0) };
    if ime_window == 0 {
        return Err(format!(
            "StickyMD thread has no default IME window: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(ime_window)
}

fn send_ime_control(ime_window: isize, command: usize, value: isize) -> Result<(), String> {
    // SAFETY: the borrowed default IME HWND belongs to the candidate thread;
    // scalar command parameters contain no pointers and SendMessageW returns
    // only after the IME window has processed the request.
    let result = unsafe { SendMessageW(ime_window, WM_IME_CONTROL, command, value) };
    if result != 0 {
        return Err(format!(
            "default IME window rejected command 0x{command:x} value=0x{value:x}: result={result}"
        ));
    }
    Ok(())
}

fn send_ime_query(ime_window: isize, command: usize) -> isize {
    // SAFETY: the same borrowed IME HWND remains live and the GET command has
    // no pointer-bearing parameter.
    unsafe { SendMessageW(ime_window, WM_IME_CONTROL, command, 0) }
}

fn route_input_language(
    window: WindowHandle,
    profile: &NativeProfile,
    label: &str,
) -> Result<(), String> {
    let thread_id = window_thread_id(window)?;
    let before = keyboard_layout(thread_id);
    let requested_layout = if profile.substitute_layout == 0 {
        if input_language(before) != profile.language {
            return Err(format!(
                "cannot route {label} to StickyMD: profile language=0x{:04x}, current layout=0x{before:x}, and TSF exposed no substitute layout",
                profile.language
            ));
        }
        // A zero substitute HKL is normal for some modern TSF profiles. Post
        // the target thread's existing full HKL anyway: after profile
        // activation, DefWindowProc must traverse WM_INPUTLANGCHANGE so the
        // already-running target refreshes its text-service binding.
        before
    } else {
        profile.substitute_layout
    };

    // A matching LANGID is insufficient: the target thread can still be bound
    // to a different TIP for the same language. Always post the selected HKL
    // after TSF profile activation so the already-running candidate refreshes
    // its text-service binding.
    // SAFETY: the exact-candidate HWND is live and focused. The message copies
    // the scalar requested HKL and retains no caller-owned
    // memory. DefWindowProc performs the target-thread locale transition.
    if unsafe { PostMessageW(window.0, WM_INPUTLANGCHANGEREQUEST, 0, requested_layout) } == 0 {
        return Err(format!(
            "cannot post {label} input-language request to StickyMD: {}",
            std::io::Error::last_os_error()
        ));
    }

    // WM_INPUTLANGCHANGEREQUEST is explicitly a posted message. When the
    // target already has the same LANGID, GetKeyboardLayout cannot distinguish
    // the old TIP binding from the newly requested one, so allow the candidate
    // thread one narrow dispatch interval before acknowledgement polling.
    thread::sleep(Duration::from_millis(50));

    let deadline = Instant::now() + PROFILE_TIMEOUT;
    loop {
        let observed = keyboard_layout(thread_id);
        if input_language(observed) == profile.language {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "StickyMD did not acknowledge {label} input language: requested_lang=0x{:04x} requested_layout=0x{requested_layout:x} substitute_layout=0x{:x} observed_layout=0x{observed:x}",
                profile.language, profile.substitute_layout,
            ));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn window_thread_id(window: WindowHandle) -> Result<u32, String> {
    let mut process_id = 0_u32;
    // SAFETY: the exact-candidate HWND is borrowed and `process_id` is valid
    // writable stack storage. The API retains no pointer.
    let thread_id = unsafe { GetWindowThreadProcessId(window.0, &raw mut process_id) };
    if thread_id == 0 {
        return Err(format!(
            "cannot read StickyMD GUI thread for input-language routing: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(thread_id)
}

fn keyboard_layout(thread_id: u32) -> isize {
    // SAFETY: the thread id came from the live exact-candidate HWND; the API
    // returns a copied input-locale handle and retains no caller state.
    unsafe { GetKeyboardLayout(thread_id) }
}

fn input_language(layout: isize) -> u16 {
    (layout as usize & 0xffff) as u16
}

/// One COM apartment on this thread and the profile manager made in it.
struct ProfileSession {
    manager: *mut ProfileManager,
}

impl ProfileSession {
    fn open() -> Result<Self, String> {
        let initialized = {
            // SAFETY: null reserved storage and a documented apartment flag are
            // passed on the current smoke thread. Successful initialization is
            // balanced by `CoUninitialize` on the same thread.
            unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED) }
        };
        if initialized < 0 {
            return Err(format!(
                "cannot initialize TSF COM apartment: HRESULT=0x{:08X}",
                initialized as u32
            ));
        }

        let mut raw = ptr::null_mut();
        // SAFETY: all GUID pointers refer to static values, aggregation is not
        // requested, and `raw` is valid writable interface-pointer storage.
        let created = unsafe {
            CoCreateInstance(
                &CLSID_TF_INPUT_PROCESSOR_PROFILES,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_INPUT_PROCESSOR_PROFILE_MGR,
                &mut raw,
            )
        };
        if created != S_OK || raw.is_null() {
            // SAFETY: COM initialization succeeded on this thread and no
            // interface ownership escaped.
            unsafe { CoUninitialize() };
            return Err(format!(
                "cannot create TSF profile manager: HRESULT=0x{:08X}",
                created as u32
            ));
        }

        Ok(Self {
            manager: raw.cast(),
        })
    }
}

impl Drop for ProfileSession {
    fn drop(&mut self) {
        release_manager(self.manager);
        // SAFETY: this balances the successful initialization in `open` on this same thread (the
        // raw pointer keeps the session on it), after the only COM reference has been released.
        unsafe { CoUninitialize() };
    }
}

pub(crate) struct ImeProfileGuard {
    session: ProfileSession,
    original: NativeProfile,
    target: NativeProfile,
    target_label: &'static str,
    active: bool,
}

impl ImeProfileGuard {
    pub(crate) fn activate(profile: ImeProfile, window: WindowHandle) -> Result<Self, String> {
        let session = ProfileSession::open()?;
        let manager = session.manager;
        let mut guard = Self {
            session,
            original: NativeProfile::default(),
            target: NativeProfile::default(),
            target_label: profile.name(),
            active: false,
        };
        guard.original = active_profile(manager)?;
        let target = registered_profile(manager, profile)?;
        if target.flags & TF_IPP_FLAG_ENABLED == 0 {
            return Err(format!(
                "{} TSF profile is installed but disabled",
                profile.name()
            ));
        }

        // From this point Drop must restore the captured profile even when
        // activation succeeds but acknowledgement times out.
        guard.active = true;
        guard.target = target;
        guard.activate_native(&target, profile.name())?;
        route_input_language(window, &target, profile.name())?;
        Ok(guard)
    }

    pub(crate) fn route_to(&self, window: WindowHandle) -> Result<(), String> {
        if !self.active {
            return Err("cannot route a restored IME profile guard".to_owned());
        }
        route_input_language(window, &self.target, self.target_label)
    }

    pub(crate) fn reassert(&self, window: WindowHandle) -> Result<(), String> {
        if !self.active {
            return Err("cannot reassert a restored IME profile guard".to_owned());
        }
        self.activate_native(&self.target, self.target_label)?;
        self.route_to(window)
    }

    pub(crate) fn restore(mut self) -> Result<(), String> {
        self.restore_inner()
    }

    fn activate_native(&self, profile: &NativeProfile, label: &str) -> Result<(), String> {
        // SAFETY: the guard owns the interface reference for this whole call.
        let manager = unsafe { self.session.manager.as_ref() }
            .ok_or_else(|| "TSF profile manager is null".to_owned())?;
        let vtable = profile_vtable(manager)?;
        // SAFETY: `self.session` owns a live COM interface; all profile fields
        // are copied values supplied by TSF and the call retains no pointers.
        let result = unsafe {
            (vtable.activate_profile)(
                self.session.manager.cast(),
                profile.profile_type,
                profile.language,
                &profile.class,
                &profile.profile,
                profile.keyboard_layout,
                TF_IPPMF_FORSESSION,
            )
        };
        if result != S_OK {
            return Err(format!(
                "cannot activate {label} for the current input desktop: HRESULT=0x{:08X}",
                result as u32
            ));
        }
        wait_for_profile(self.session.manager, profile, label)
    }

    fn restore_inner(&mut self) -> Result<(), String> {
        if !self.active {
            return Ok(());
        }
        let original = self.original;
        self.activate_native(&original, "original input profile")?;
        self.active = false;
        Ok(())
    }
}

impl Drop for ImeProfileGuard {
    fn drop(&mut self) {
        let _ = self.restore_inner();
    }
}

fn active_profile(manager: *mut ProfileManager) -> Result<NativeProfile, String> {
    // SAFETY: callers retain the live interface reference for this call.
    let manager_ref =
        unsafe { manager.as_ref() }.ok_or_else(|| "TSF profile manager is null".to_owned())?;
    let vtable = profile_vtable(manager_ref)?;
    let mut profile = NativeProfile::default();
    // SAFETY: `manager` is live and `profile` is valid writable storage for a
    // copied TSF profile structure.
    let result = unsafe {
        (vtable.get_active_profile)(manager.cast(), &GUID_TFCAT_TIP_KEYBOARD, &mut profile)
    };
    if result != S_OK {
        return Err(format!(
            "cannot read active TSF keyboard profile: HRESULT=0x{:08X}",
            result as u32
        ));
    }
    Ok(profile)
}

fn registered_profile(
    manager: *mut ProfileManager,
    wanted: ImeProfile,
) -> Result<NativeProfile, String> {
    // SAFETY: callers retain the live interface reference for this call.
    let manager_ref =
        unsafe { manager.as_ref() }.ok_or_else(|| "TSF profile manager is null".to_owned())?;
    let vtable = profile_vtable(manager_ref)?;
    let service = wanted.service();
    let mut profile = NativeProfile::default();
    // SAFETY: `manager` is live, GUID pointers refer to copied constants, and
    // `profile` is valid writable storage retained only for this call.
    let result = unsafe {
        (vtable.get_profile)(
            manager.cast(),
            TF_PROFILETYPE_INPUTPROCESSOR,
            service.language,
            &service.class,
            &service.profile,
            0,
            &mut profile,
        )
    };
    if result != S_OK {
        return Err(format!(
            "{} TSF profile is unavailable: HRESULT=0x{:08X}",
            wanted.name(),
            result as u32
        ));
    }
    Ok(profile)
}

fn wait_for_profile(
    manager: *mut ProfileManager,
    expected: &NativeProfile,
    label: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + PROFILE_TIMEOUT;
    loop {
        let observed = active_profile(manager)?;
        if same_profile(&observed, expected) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "TSF did not acknowledge {label} activation within {PROFILE_TIMEOUT:?}"
            ));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn same_profile(left: &NativeProfile, right: &NativeProfile) -> bool {
    left.profile_type == right.profile_type
        && left.language == right.language
        && left.class == right.class
        && left.profile == right.profile
        && left.keyboard_layout == right.keyboard_layout
}

fn profile_vtable(manager: &ProfileManager) -> Result<&ProfileManagerVTable, String> {
    // SAFETY: a successful `CoCreateInstance` for this IID supplies a stable
    // vtable for the lifetime of the borrowed interface.
    unsafe { manager.vtable.as_ref() }
        .ok_or_else(|| "TSF profile manager has a null vtable".to_owned())
}

fn release_manager(manager: *mut ProfileManager) {
    // SAFETY: this is called before consuming the session's sole live reference.
    let Some(manager_ref) = (unsafe { manager.as_ref() }) else {
        return;
    };
    let Ok(vtable) = profile_vtable(manager_ref) else {
        return;
    };
    // SAFETY: the session owns exactly one interface reference returned by
    // `CoCreateInstance`; this consumes that reference once.
    unsafe { (vtable.base.release)(manager.cast()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_identity_ignores_capabilities_but_not_tip_identity() {
        let left = NativeProfile {
            profile_type: 1,
            language: 0x0804,
            class: MICROSOFT_PINYIN.class,
            profile: MICROSOFT_PINYIN.profile,
            capabilities: 1,
            ..NativeProfile::default()
        };
        let mut right = left;
        right.capabilities = 2;
        assert!(same_profile(&left, &right));
        right.profile = WETYPE.profile;
        assert!(!same_profile(&left, &right));
    }
}
