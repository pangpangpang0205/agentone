//! 原生 macOS 窗口分屏实现（AppKit 控制 Agentone 自身 + AXUIElement 控制 Gemini App）。
//!
//! 相比 AppleScript / System Events：
//! - Agentone 自身通过 AppKit `NSWindow` 直接贴左半屏，零权限依赖、即时生效；
//! - Gemini App 通过 `ApplicationServices` 的 `AXUIElement` API 直接设置精确坐标与尺寸，
//!   不依赖 Finder / System Events 自动化权限，并能筛选标准主窗口（`AXStandardWindow`）。

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use workbench_core::gemini_bridge::launch_or_focus_gemini_app;

/// CoreGraphics / Accessibility 坐标系（主屏左上角原点，Y 轴向下）下的矩形。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Gemini 窗口贴边执行结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeminiSnapResult {
    Snapped,
    NeedsAccessibilityPermission,
    GeminiNotRunning,
    Failed(String),
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

type Id = *mut c_void;
type Sel = *mut c_void;
type Class = *mut c_void;
type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFArrayRef = *const c_void;
type CFDictionaryRef = *const c_void;
type AXUIElementRef = *mut c_void;
type AXValueRef = *mut c_void;
type AXError = i32;

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_AX_VALUE_TYPE_CGPOINT: u32 = 1;
const K_AX_VALUE_TYPE_CGSIZE: u32 = 2;
const K_AX_ERROR_SUCCESS: AXError = 0;
const K_AX_ERROR_API_DISABLED: AXError = -25211;
const NS_WINDOW_STYLE_MASK_FULL_SCREEN: usize = 1 << 14;

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Class;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: CFTypeRef;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;

    fn CFRelease(cf: CFTypeRef);
    fn CFStringCreateWithCString(
        alloc: CFTypeRef,
        c_str: *const c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> u8;
    fn CFArrayGetCount(the_array: CFArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: isize) -> *const c_void;
    fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const *const c_void,
        values: *const *const c_void,
        num_values: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFDictionaryRef;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: CFStringRef;

    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> AXError;
    fn AXUIElementSetAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: CFTypeRef,
    ) -> AXError;
    fn AXValueCreate(value_type: u32, value_ptr: *const c_void) -> AXValueRef;
}

unsafe fn cls(name: &str) -> Class {
    let c = CString::new(name).expect("valid class name");
    unsafe { objc_getClass(c.as_ptr()) }
}

unsafe fn sel(name: &str) -> Sel {
    let c = CString::new(name).expect("valid selector name");
    unsafe { sel_registerName(c.as_ptr()) }
}

unsafe fn msg_id(obj: Id, selector: Sel) -> Id {
    let f: unsafe extern "C" fn(Id, Sel) -> Id = unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, selector) }
}

unsafe fn msg_id_arg_id(obj: Id, selector: Sel, arg: Id) -> Id {
    let f: unsafe extern "C" fn(Id, Sel, Id) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, selector, arg) }
}

unsafe fn msg_id_arg_usize(obj: Id, selector: Sel, arg: usize) -> Id {
    let f: unsafe extern "C" fn(Id, Sel, usize) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, selector, arg) }
}

unsafe fn msg_usize(obj: Id, selector: Sel) -> usize {
    let f: unsafe extern "C" fn(Id, Sel) -> usize =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, selector) }
}

unsafe fn msg_i32(obj: Id, selector: Sel) -> i32 {
    let f: unsafe extern "C" fn(Id, Sel) -> i32 =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, selector) }
}

unsafe fn msg_bool(obj: Id, selector: Sel) -> bool {
    let f: unsafe extern "C" fn(Id, Sel) -> u8 =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, selector) != 0 }
}

unsafe fn msg_void(obj: Id, selector: Sel) {
    let f: unsafe extern "C" fn(Id, Sel) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, selector) }
}

unsafe fn msg_void_rect_bool_bool(obj: Id, selector: Sel, rect: CGRect, b1: u8, b2: u8) {
    let f: unsafe extern "C" fn(Id, Sel, CGRect, u8, u8) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, selector, rect, b1, b2) }
}

unsafe fn msg_rect(obj: Id, selector: Sel) -> CGRect {
    #[cfg(target_arch = "aarch64")]
    {
        let f: unsafe extern "C" fn(Id, Sel) -> CGRect =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, selector) }
    }
    #[cfg(target_arch = "x86_64")]
    {
        let mut out = CGRect::default();
        let f: unsafe extern "C" fn(*mut CGRect, Id, Sel) =
            unsafe { std::mem::transmute(objc_msgSend_stret as *const ()) };
        unsafe { f(&mut out, obj, selector) };
        out
    }
}

unsafe fn cf_string(s: &str) -> CFStringRef {
    let c = CString::new(s).expect("valid utf8");
    unsafe { CFStringCreateWithCString(ptr::null(), c.as_ptr(), K_CF_STRING_ENCODING_UTF8) }
}

unsafe fn cf_string_to_rust(cf_str: CFStringRef) -> Option<String> {
    if cf_str.is_null() {
        return None;
    }
    let mut buf = [0i8; 256];
    let ok = unsafe {
        CFStringGetCString(
            cf_str,
            buf.as_mut_ptr(),
            buf.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
        )
    };
    if ok == 0 {
        return None;
    }
    let cstr = unsafe { CStr::from_ptr(buf.as_ptr()) };
    cstr.to_str().ok().map(ToString::to_string)
}

/// 检查当前 Agentone 进程是否已获得 macOS「辅助功能」权限；`prompt = true` 时主动弹出系统授权引导。
pub fn check_accessibility_trusted(prompt: bool) -> bool {
    unsafe {
        if !prompt {
            return AXIsProcessTrusted() != 0;
        }
        let key = kAXTrustedCheckOptionPrompt;
        let val = kCFBooleanTrue;
        let dict = CFDictionaryCreate(
            ptr::null(),
            &key,
            &val,
            1,
            &kCFTypeDictionaryKeyCallBacks as *const c_void,
            &kCFTypeDictionaryValueCallBacks as *const c_void,
        );
        if dict.is_null() {
            return AXIsProcessTrusted() != 0;
        }
        let trusted = AXIsProcessTrustedWithOptions(dict) != 0;
        CFRelease(dict);
        trusted
    }
}

/// 在主线程上将 Agentone 自身窗口贴齐当前屏幕左半边（50%），并返回右半边在 AX 坐标系下的目标矩形。
pub fn snap_agentone_left_half() -> Result<AxRect, String> {
    unsafe {
        let ns_app_cls = cls("NSApplication");
        if ns_app_cls.is_null() {
            return Err("无法获取 NSApplication".to_string());
        }
        let app = msg_id(ns_app_cls, sel("sharedApplication"));
        if app.is_null() {
            return Err("无法获取 sharedApplication".to_string());
        }

        // 优先取 keyWindow / mainWindow，回退遍历 windows 中首个可见主窗口
        let mut win = msg_id(app, sel("keyWindow"));
        if win.is_null() {
            win = msg_id(app, sel("mainWindow"));
        }
        if win.is_null() {
            let windows = msg_id(app, sel("windows"));
            if !windows.is_null() {
                let count = msg_usize(windows, sel("count"));
                let sel_obj_at = sel("objectAtIndex:");
                let sel_is_visible = sel("isVisible");
                let sel_frame = sel("frame");
                for i in 0..count {
                    let candidate = msg_id_arg_usize(windows, sel_obj_at, i);
                    if !candidate.is_null() && msg_bool(candidate, sel_is_visible) {
                        let f = msg_rect(candidate, sel_frame);
                        if f.size.width >= 200.0 && f.size.height >= 200.0 {
                            win = candidate;
                            break;
                        }
                    }
                }
            }
        }
        if win.is_null() {
            return Err("未找到 Agentone 主窗口".to_string());
        }

        let style_mask = msg_usize(win, sel("styleMask"));
        if (style_mask & NS_WINDOW_STYLE_MASK_FULL_SCREEN) != 0 {
            return Err("Agentone 当前处于全屏模式，请先退出全屏再分屏".to_string());
        }

        let ns_screen_cls = cls("NSScreen");
        let screens = msg_id(ns_screen_cls, sel("screens"));
        if screens.is_null() || msg_usize(screens, sel("count")) == 0 {
            return Err("未检测到可用显示器".to_string());
        }
        let primary_screen = msg_id_arg_usize(screens, sel("objectAtIndex:"), 0);
        let primary_frame = msg_rect(primary_screen, sel("frame"));
        let primary_h = primary_frame.size.height;

        let mut target_screen = msg_id(win, sel("screen"));
        if target_screen.is_null() {
            target_screen = msg_id(ns_screen_cls, sel("mainScreen"));
        }
        if target_screen.is_null() {
            target_screen = primary_screen;
        }

        let vis = msg_rect(target_screen, sel("visibleFrame"));
        if vis.size.width < 400.0 || vis.size.height < 300.0 {
            return Err("屏幕可用尺寸异常".to_string());
        }

        let left_w = (vis.size.width * 0.5).floor();
        let right_w = vis.size.width - left_w;

        let left_appkit_rect = CGRect {
            origin: CGPoint {
                x: vis.origin.x,
                y: vis.origin.y,
            },
            size: CGSize {
                width: left_w,
                height: vis.size.height,
            },
        };

        msg_void_rect_bool_bool(
            win,
            sel("setFrame:display:animate:"),
            left_appkit_rect,
            1,
            0,
        );
        msg_void(win, sel("orderFrontRegardless"));

        // 将 AppKit 坐标（主屏左下角原点）转换为 CoreGraphics / AX 坐标（主屏左上角原点）
        let ax_y = primary_h - (vis.origin.y + vis.size.height);
        Ok(AxRect {
            x: vis.origin.x + left_w,
            y: ax_y,
            width: right_w,
            height: vis.size.height,
        })
    }
}

/// 通过 Bundle ID 查询正在运行的应用程序 PID。
fn find_running_app_pid(bundle_id: &str) -> Option<i32> {
    unsafe {
        let ns_str_cls = cls("NSString");
        let c_bundle = CString::new(bundle_id).ok()?;
        let f_str: unsafe extern "C" fn(Class, Sel, *const c_char) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        let ns_bundle_id = f_str(ns_str_cls, sel("stringWithUTF8String:"), c_bundle.as_ptr());
        if ns_bundle_id.is_null() {
            return None;
        }

        let ns_running_cls = cls("NSRunningApplication");
        let apps = msg_id_arg_id(
            ns_running_cls,
            sel("runningApplicationsWithBundleIdentifier:"),
            ns_bundle_id,
        );
        if apps.is_null() || msg_usize(apps, sel("count")) == 0 {
            return None;
        }
        let app = msg_id_arg_usize(apps, sel("objectAtIndex:"), 0);
        if app.is_null() {
            return None;
        }
        let pid = msg_i32(app, sel("processIdentifier"));
        (pid > 0).then_some(pid)
    }
}

/// 读取 AX 元素的字符串属性（如 `AXSubrole` / `AXRole`）。
unsafe fn copy_ax_string_attr(elem: AXUIElementRef, attr_name: &str) -> Option<String> {
    let attr = unsafe { cf_string(attr_name) };
    let mut val: CFTypeRef = ptr::null();
    let err = unsafe { AXUIElementCopyAttributeValue(elem, attr, &mut val) };
    unsafe { CFRelease(attr) };
    if err != K_AX_ERROR_SUCCESS || val.is_null() {
        return None;
    }
    let out = unsafe { cf_string_to_rust(val) };
    unsafe { CFRelease(val) };
    out
}

/// 在目标应用的 `AXWindows` 中挑选标准主窗口（优先 `AXStandardWindow`）。
unsafe fn find_target_ax_window(app_elem: AXUIElementRef) -> Result<Option<AXUIElementRef>, AXError> {
    let attr_windows = unsafe { cf_string("AXWindows") };
    let mut windows_ref: CFTypeRef = ptr::null();
    let err = unsafe { AXUIElementCopyAttributeValue(app_elem, attr_windows, &mut windows_ref) };
    unsafe { CFRelease(attr_windows) };

    if err == K_AX_ERROR_API_DISABLED {
        return Err(err);
    }

    if err == K_AX_ERROR_SUCCESS && !windows_ref.is_null() {
        let count = unsafe { CFArrayGetCount(windows_ref) };
        let mut fallback: Option<AXUIElementRef> = None;
        let mut chosen: Option<AXUIElementRef> = None;

        for i in 0..count {
            let win = unsafe { CFArrayGetValueAtIndex(windows_ref, i) } as AXUIElementRef;
            if win.is_null() {
                continue;
            }
            if fallback.is_none() {
                fallback = Some(win);
            }
            let subrole = unsafe { copy_ax_string_attr(win, "AXSubrole") };
            if subrole.as_deref() == Some("AXStandardWindow") {
                chosen = Some(win);
                break;
            }
        }

        if let Some(target) = chosen.or(fallback) {
            // Retain via CFRetain? 避免额外符号：先直接通过 Focused/Main 或在此作用域外使用前 retain
            unsafe extern "C" {
                fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
            }
            unsafe { CFRetain(target as CFTypeRef) };
            unsafe { CFRelease(windows_ref) };
            return Ok(Some(target));
        }
        unsafe { CFRelease(windows_ref) };
    }

    // 回退尝试 AXFocusedWindow / AXMainWindow
    for attr_name in ["AXFocusedWindow", "AXMainWindow"] {
        let attr = unsafe { cf_string(attr_name) };
        let mut win_ref: CFTypeRef = ptr::null();
        let e = unsafe { AXUIElementCopyAttributeValue(app_elem, attr, &mut win_ref) };
        unsafe { CFRelease(attr) };
        if e == K_AX_ERROR_API_DISABLED {
            return Err(e);
        }
        if e == K_AX_ERROR_SUCCESS && !win_ref.is_null() {
            return Ok(Some(win_ref as AXUIElementRef));
        }
    }

    Ok(None)
}

unsafe fn set_ax_window_rect(win: AXUIElementRef, rect: AxRect) -> AXError {
    let mut pt = CGPoint {
        x: rect.x,
        y: rect.y,
    };
    let mut sz = CGSize {
        width: rect.width,
        height: rect.height,
    };

    let ax_pos = unsafe { AXValueCreate(K_AX_VALUE_TYPE_CGPOINT, (&mut pt as *mut CGPoint).cast()) };
    let ax_size = unsafe { AXValueCreate(K_AX_VALUE_TYPE_CGSIZE, (&mut sz as *mut CGSize).cast()) };
    let attr_pos = unsafe { cf_string("AXPosition") };
    let attr_size = unsafe { cf_string("AXSize") };

    // 经典 macOS AX 三步法：Position -> Size -> Position，避免跨屏或缩放时坐标偏移
    let e1 = unsafe { AXUIElementSetAttributeValue(win, attr_pos, ax_pos as CFTypeRef) };
    let e2 = unsafe { AXUIElementSetAttributeValue(win, attr_size, ax_size as CFTypeRef) };
    let e3 = unsafe { AXUIElementSetAttributeValue(win, attr_pos, ax_pos as CFTypeRef) };

    unsafe {
        CFRelease(attr_pos);
        CFRelease(attr_size);
        if !ax_pos.is_null() {
            CFRelease(ax_pos as CFTypeRef);
        }
        if !ax_size.is_null() {
            CFRelease(ax_size as CFTypeRef);
        }
    }

    if e1 != K_AX_ERROR_SUCCESS {
        e1
    } else if e2 != K_AX_ERROR_SUCCESS {
        e2
    } else {
        e3
    }
}

/// 唤起原生 Gemini App，并通过 macOS AXUIElement 将其主窗口贴齐到目标右半屏矩形。
pub fn snap_gemini_to_ax_rect(bundle_id: &str, rect: AxRect) -> GeminiSnapResult {
    if let Err(err) = launch_or_focus_gemini_app() {
        return GeminiSnapResult::Failed(err.to_string());
    }

    if !check_accessibility_trusted(false) {
        return GeminiSnapResult::NeedsAccessibilityPermission;
    }

    // 最多等待 ~1.8s 让刚启动的 Gemini 进程和标准主窗口就绪
    for _ in 0..12 {
        if let Some(pid) = find_running_app_pid(bundle_id) {
            unsafe {
                let app_elem = AXUIElementCreateApplication(pid);
                if !app_elem.is_null() {
                    let found = find_target_ax_window(app_elem);
                    CFRelease(app_elem as CFTypeRef);
                    match found {
                        Ok(Some(win)) => {
                            let err = set_ax_window_rect(win, rect);
                            CFRelease(win as CFTypeRef);
                            return match err {
                                K_AX_ERROR_SUCCESS => GeminiSnapResult::Snapped,
                                K_AX_ERROR_API_DISABLED => {
                                    GeminiSnapResult::NeedsAccessibilityPermission
                                }
                                code => GeminiSnapResult::Failed(format!(
                                    "Gemini 窗口排布失败（AXError {code}）"
                                )),
                            };
                        }
                        Ok(None) => {}
                        Err(K_AX_ERROR_API_DISABLED) => {
                            return GeminiSnapResult::NeedsAccessibilityPermission;
                        }
                        Err(code) => {
                            return GeminiSnapResult::Failed(format!(
                                "读取 Gemini 窗口失败（AXError {code}）"
                            ));
                        }
                    }
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }

    GeminiSnapResult::GeminiNotRunning
}
