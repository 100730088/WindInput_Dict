//! Windows 无边框窗口顶部那 1px 的修边。
//!
//! winit 为了给无边框窗加投影，在 `WM_NCCALCSIZE` 里把客户区顶边下移 1px
//! （winit 源码原话：`// HACK(msiglreith): To add the drop shadow we slightly tweak
//! the non-client area. This leads to a small black 1px border on the top.`）。
//! 那 1px 属于非客户区，窗口激活时被 DWM 涂成深色；浅色主题下就是窗口最上面
//! 一条黑边。`ViewportBuilder::with_has_shadow(false)` 在 Windows 上不起作用
//! （egui-winit 只按 decorations 决定），所以这里自己接一条窗口过程：
//! 只对 `WM_NCCALCSIZE` 直接返回 0 并保留 `rgrc[0]`（客户区铺满整个窗口），
//! 其余消息原样转给原窗口过程。
//!
//! 代价：系统投影不再可见（winit 那个 1px 偏移原本就是为了露出投影）。
//! 窗口自己有一圈 1px 描边，视觉上不缺轮廓。

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};

const GWLP_WNDPROC: i32 = -4;
const WM_NCCALCSIZE: u32 = 0x0083;
const SWP_FRAMECHANGED: u32 = 0x0002 | 0x0001 | 0x0004 | 0x0020;

/// 原窗口过程的句柄挂在窗口属性上（每个窗口一份，互不干扰）。
static PROP_NAME: &[u16] = &[
    b'W' as u16, b'i' as u16, b'n' as u16, b'E' as u16, b'd' as u16, b'g' as u16, b'e' as u16,
    b'O' as u16, b'l' as u16, b'd' as u16, b'P' as u16, b'r' as u16, b'o' as u16, b'c' as u16, 0,
];

#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(class_name: *const u16, window_name: *const u16) -> isize;
    fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn CallWindowProcW(prev: isize, hwnd: isize, msg: u32, wp: usize, lp: isize) -> isize;
    fn GetPropW(hwnd: isize, name: *const u16) -> isize;
    fn SetPropW(hwnd: isize, name: *const u16, data: isize) -> i32;
}

unsafe extern "system" fn wnd_proc(hwnd: isize, msg: u32, wp: usize, lp: isize) -> isize {
    // 算客户区这一条自己答：rgrc[0] 原样不动 = 客户区铺满整个窗口。
    if msg == WM_NCCALCSIZE && wp != 0 {
        return 0;
    }
    let old = unsafe { GetPropW(hwnd, PROP_NAME.as_ptr()) };
    if old == 0 {
        return 0;
    }
    unsafe { CallWindowProcW(old, hwnd, msg, wp, lp) }
}

/// 四个自绘窗口各自的标题（`ViewportBuilder::with_title` 用的就是这些）。
#[derive(Clone, Copy)]
pub enum Win {
    Main,
    UiSettings,
    PathSettings,
    DictSettings,
    Help,
}

impl Win {
    fn title(self) -> &'static str {
        match self {
            Win::Main => "WindInput_Dict",
            Win::UiSettings => "界面设置",
            Win::PathSettings => "反查设置",
            Win::DictSettings => "注释设置",
            Win::Help => "帮助",
        }
    }

    /// 「这一窗已经修好了」的标志。**成功之后才置位**，失败留着下次再试。
    fn done(self) -> &'static AtomicBool {
        static MAIN: AtomicBool = AtomicBool::new(false);
        static UI: AtomicBool = AtomicBool::new(false);
        static PATH: AtomicBool = AtomicBool::new(false);
        static DICT: AtomicBool = AtomicBool::new(false);
        static HELP: AtomicBool = AtomicBool::new(false);
        match self {
            Win::Main => &MAIN,
            Win::UiSettings => &UI,
            Win::PathSettings => &PATH,
            Win::DictSettings => &DICT,
            Win::Help => &HELP,
        }
    }
}

/// 把窗口最上面那 1px 非客户区去掉。按标题找窗口，找不到就下次再试。
///
/// **为什么不用 `Once`**：设置窗是在主窗的绘制回调里 `show_viewport_immediate` 创建的，
/// 第一次进到这里时 winit 可能还没把窗口注册上，`FindWindowW` 返回 0。
/// 用 `Once` 的话这一次失败就永久跳过，那两条顶上多出来的 1px 就再也修不掉
/// （反查设置窗左右顶上那条竖边就是它）。改成原子标志：**成功了才置位**。
pub fn fix_top_edge(win: Win) {
    if win.done().load(Ordering::Relaxed) {
        return;
    }
    let mut wide: Vec<u16> = OsStr::new(win.title()).encode_wide().collect();
    wide.push(0);
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hwnd == 0 {
            return;
        }
        let old = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
        if old == 0 || GetPropW(hwnd, PROP_NAME.as_ptr()) != 0 {
            // 已经装过了（别的路径设好的），算完成。
            win.done().store(true, Ordering::Relaxed);
            return;
        }
        SetPropW(hwnd, PROP_NAME.as_ptr(), old);
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, wnd_proc as *const () as usize as isize);
        // 逼一次 WM_NCCALCSIZE，新客户区立刻生效。
        SetWindowPos(hwnd, 0, 0, 0, 0, 0, SWP_FRAMECHANGED);
        win.done().store(true, Ordering::Relaxed);
    }
}
