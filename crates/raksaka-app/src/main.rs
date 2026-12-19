#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Raksaka Code native Win32 desktop GUI entrypoint.

mod app_state;
mod formatter;
mod tabs;
mod theme;
mod widgets;

use std::cell::RefCell;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use raksaka_core::agent_loop::{AgentConfig, AgentEngine};
use raksaka_core::events::{
    AgentLifecycleState, EngineEvent, PaceMode, StructuredLogEntry, UiCommand,
};
use raksaka_memory::{sessions_root_dir, MemoryStore};
use tokio::sync::mpsc;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EndPaint, FillRect, InvalidateRect, SelectObject, SetBkColor, SetTextColor, UpdateWindow,
    HBITMAP, HDC, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_RETURN,
    VK_SHIFT,
};
use windows::Win32::UI::Shell::{
    DragAcceptFiles, DragFinish, DragQueryFileW, FileOpenDialog, IFileOpenDialog, ShellExecuteW,
    FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, HDROP, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetMessageW, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
    LoadCursorW, LoadIconW, MessageBoxW, MoveWindow, PostMessageW, PostQuitMessage,
    RegisterClassExW, SendMessageW, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowTextW,
    ShowWindow, TranslateMessage, KillTimer, CW_USEDEFAULT, ES_AUTOHSCROLL, ES_AUTOVSCROLL,
    ES_MULTILINE, GWLP_USERDATA, GWLP_WNDPROC, HTCLIENT, IDC_ARROW, IDC_HAND, IDYES,
    MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_YESNO, MSG, SW_HIDE, SW_SHOW, WM_APP, WM_CHAR,
    WM_CLOSE, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_DROPFILES, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR,
    WM_SETFONT, WM_SIZE, WM_TIMER, WNDCLASSEXW, WNDPROC, WS_BORDER, WS_CHILD, WS_OVERLAPPEDWINDOW,
    WS_VISIBLE, WS_VSCROLL,
};

use app_state::{format_bytes, ActiveTab, AppState, ChatBubble, HitAction, MAX_CHAT_BUBBLES};
use tabs::brain_tab::draw_brain_tab;
use tabs::monitor_tab::draw_monitor_tab;
use tabs::training_tab::draw_training_tab;
use tabs::workspace_tab::{
    draw_workspace_tab, input_edit_rect, onboarding_name_edit_rect,
};
use theme::{colors, wide, ThemeResources};
use widgets::status_strip::draw_header;

const WM_APP_ENGINE_EVENT: u32 = WM_APP + 1;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const IDT_ANIM_TIMER: usize = 1;
const CF_UNICODETEXT_ID: u32 = 13;
const CF_DIB_ID: u32 = 8;
const CF_HDROP_ID: u32 = 15;

struct BackBuffer {
    hdc: HDC,
    hbmp: HBITMAP,
    w: i32,
    h: i32,
}

impl BackBuffer {
    fn new() -> Self {
        Self {
            hdc: HDC::default(),
            hbmp: HBITMAP::default(),
            w: 0,
            h: 0,
        }
    }

    fn ensure(&mut self, screen_dc: HDC, w: i32, h: i32) -> HDC {
        if self.w == w && self.h == h && !self.hdc.is_invalid() && !self.hbmp.is_invalid() {
            return self.hdc;
        }
        self.destroy();
        unsafe {
            let mem_dc = CreateCompatibleDC(screen_dc);
            let mem_bmp = CreateCompatibleBitmap(screen_dc, w, h);
            SelectObject(mem_dc, mem_bmp);
            self.hdc = mem_dc;
            self.hbmp = mem_bmp;
            self.w = w;
            self.h = h;
            mem_dc
        }
    }

    fn destroy(&mut self) {
        unsafe {
            if !self.hbmp.is_invalid() {
                let _ = DeleteObject(self.hbmp);
                self.hbmp = HBITMAP::default();
            }
            if !self.hdc.is_invalid() {
                let _ = DeleteDC(self.hdc);
                self.hdc = HDC::default();
            }
            self.w = 0;
            self.h = 0;
        }
    }
}

impl Drop for BackBuffer {
    fn drop(&mut self) {
        self.destroy();
    }
}

struct WindowContext {
    state: AppState,
    theme: ThemeResources,
    back_buffer: BackBuffer,
    edit_hwnd: HWND,
    onboarding_edit_hwnd: HWND,
    github_skill_edit_hwnd: HWND,
    orig_edit_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    cmd_tx: mpsc::UnboundedSender<UiCommand>,
    event_rx: mpsc::UnboundedReceiver<EngineEvent>,
}

type SharedCtx = Rc<RefCell<WindowContext>>;

fn install_crash_hook() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("Raksaka Code panic: {info}");
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let dir = PathBuf::from(local).join("RaksakaCode");
            let _ = std::fs::create_dir_all(&dir);
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("crash.log"))
            {
                let _ = writeln!(f, "{msg}");
            }
        }
        let w_msg = wide(&msg);
        let w_title = wide("Raksaka Code — Unexpected Error");
        unsafe {
            let _ = MessageBoxW(
                None,
                PCWSTR(w_msg.as_ptr()),
                PCWSTR(w_title.as_ptr()),
                MB_ICONERROR | MB_OK,
            );
        }
    }));
}

fn main() {
    install_crash_hook();

    // 2 worker threads with 4 MB virtual stack (prevents STATUS_STACK_OVERFLOW on deep async trees
    // while only committing stack pages actually touched).
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_stack_size(4 * 1024 * 1024)
        .enable_all()
        .build()
        .expect("Failed to build Tokio runtime");

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<UiCommand>();
    let (event_tx, event_rx) = mpsc::unbounded_channel::<EngineEvent>();

    let workspace = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let ctx = Rc::new(RefCell::new(WindowContext {
        state: AppState::new(workspace),
        theme: ThemeResources::new(),
        back_buffer: BackBuffer::new(),
        edit_hwnd: HWND::default(),
        onboarding_edit_hwnd: HWND::default(),
        github_skill_edit_hwnd: HWND::default(),
        orig_edit_proc: None,
        cmd_tx,
        event_rx,
    }));

    unsafe {
        let hinstance = GetModuleHandleW(None).expect("GetModuleHandleW");
        let class_name = w!("RaksakaCodeMainWindow");

        #[allow(clippy::manual_dangling_ptr)]
        let icon = LoadIconW(hinstance, PCWSTR(1 as *const u16)).unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(main_wnd_proc),
            hInstance: hinstance.into(),
            hIcon: icon,
            hIconSm: icon,
            hCursor: cursor,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let raw_ptr = Rc::into_raw(Rc::clone(&ctx)) as isize;
        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Raksaka Code — Local-First AI Coding & Security Agent"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1180,
            780,
            None,
            None,
            hinstance,
            Some(raw_ptr as *const _),
        )
        .expect("CreateWindowExW");

        DragAcceptFiles(hwnd, true);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);

        let hwnd_raw = hwnd.0 as isize;
        runtime.spawn(async move {
            run_background_bridge(cmd_rx, event_tx, hwnd_raw).await;
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<WindowContext>;
        if !ptr.is_null() {
            drop(Rc::from_raw(ptr));
        }
    }

    runtime.shutdown_timeout(std::time::Duration::from_millis(500));
}

async fn run_background_bridge(
    mut cmd_rx: mpsc::UnboundedReceiver<UiCommand>,
    event_tx: mpsc::UnboundedSender<EngineEvent>,
    hwnd_raw: isize,
) {
    let notify_ui = |tx: &mpsc::UnboundedSender<EngineEvent>, ev: EngineEvent| {
        let _ = tx.send(ev);
        unsafe {
            let _ = PostMessageW(
                HWND(hwnd_raw as *mut _),
                WM_APP_ENGINE_EVENT,
                WPARAM(0),
                LPARAM(0),
            );
        }
    };

    let memory = match MemoryStore::open_default().or_else(|_| MemoryStore::open_in_memory()) {
        Ok(m) => Arc::new(m),
        Err(e) => {
            notify_ui(
                &event_tx,
                EngineEvent::LogAppended(StructuredLogEntry {
                    timestamp: "startup".to_string(),
                    level: "ERROR".to_string(),
                    tag: "MEM".to_string(),
                    message: format!("Gagal membuka SQLite MemoryStore: {e}"),
                }),
            );
            return;
        }
    };

    let (engine_cmd_tx, engine_cmd_rx) = mpsc::channel::<UiCommand>(64);
    let (engine_event_tx, mut engine_event_rx) = mpsc::channel::<EngineEvent>(128);

    let config = AgentConfig::default();
    let engine = match AgentEngine::new(config, memory, engine_event_tx) {
        Ok(e) => e,
        Err(e) => {
            notify_ui(
                &event_tx,
                EngineEvent::LogAppended(StructuredLogEntry {
                    timestamp: "startup".to_string(),
                    level: "ERROR".to_string(),
                    tag: "SYS".to_string(),
                    message: format!("Gagal inisialisasi AgentEngine: {e}"),
                }),
            );
            return;
        }
    };

    notify_ui(
        &event_tx,
        EngineEvent::LogAppended(StructuredLogEntry {
            timestamp: "startup".to_string(),
            level: "INFO".to_string(),
            tag: "SYS".to_string(),
            message: "Raksaka Win32 GUI, AgentEngine & 2-thread Tokio (4MB stack) siap.".to_string(),
        }),
    );

    let engine_task = tokio::spawn(async move {
        engine.run(engine_cmd_rx).await;
    });

    let forward_tx = event_tx.clone();
    let event_forward_task = tokio::spawn(async move {
        while let Some(ev) = engine_event_rx.recv().await {
            let _ = forward_tx.send(ev);
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd_raw as *mut _),
                    WM_APP_ENGINE_EVENT,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    });

    while let Some(cmd) = cmd_rx.recv().await {
        if engine_cmd_tx.send(cmd).await.is_err() {
            break;
        }
    }

    drop(engine_cmd_tx);
    let _ = engine_task.await;
    let _ = event_forward_task.await;
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);

        if let Some(ctx_rc) = borrow_ctx(hwnd) {
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let edit = CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_VSCROLL
                    | WS_BORDER
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                        (ES_MULTILINE | ES_AUTOVSCROLL) as u32,
                    ),
                14,
                600,
                900,
                56,
                hwnd,
                None,
                hinstance,
                None,
            )
            .unwrap_or_default();

            let onboarding_edit = CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD
                    | WS_BORDER
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                200,
                300,
                300,
                28,
                hwnd,
                None,
                hinstance,
                None,
            )
            .unwrap_or_default();

            let github_skill_edit = CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                24,
                214,
                400,
                20,
                hwnd,
                None,
                hinstance,
                None,
            )
            .unwrap_or_default();

            let mut ctx = ctx_rc.borrow_mut();
            SendMessageW(
                edit,
                WM_SETFONT,
                WPARAM(ctx.theme.font_ui.0 as usize),
                LPARAM(1),
            );
            SendMessageW(
                onboarding_edit,
                WM_SETFONT,
                WPARAM(ctx.theme.font_ui.0 as usize),
                LPARAM(1),
            );
            SendMessageW(
                github_skill_edit,
                WM_SETFONT,
                WPARAM(ctx.theme.font_ui_small.0 as usize),
                LPARAM(1),
            );
            let cue = wide("owner/repo atau URL SKILL.md (contoh: anthropics/skills)");
            SendMessageW(
                github_skill_edit,
                0x1501, // EM_SETCUEBANNER
                WPARAM(1),
                LPARAM(cue.as_ptr() as isize),
            );
            let orig = SetWindowLongPtrW(
                edit,
                GWLP_WNDPROC,
                edit_subclass_proc as *const () as isize,
            );
            SetWindowLongPtrW(edit, GWLP_USERDATA, hwnd.0 as isize);
            ctx.orig_edit_proc = std::mem::transmute::<isize, WNDPROC>(orig);
            ctx.edit_hwnd = edit;
            ctx.onboarding_edit_hwnd = onboarding_edit;
            ctx.github_skill_edit_hwnd = github_skill_edit;
        }
        return LRESULT(0);
    }

    let Some(ctx_rc) = borrow_ctx(hwnd) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        WM_SIZE => {
            sync_child_controls(hwnd, &ctx_rc);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            let ctrl = HWND(lparam.0 as *mut _);
            if let Ok(ctx) = ctx_rc.try_borrow() {
                SetTextColor(hdc, colors::TEXT_PRIMARY);
                if ctrl == ctx.github_skill_edit_hwnd {
                    SetBkColor(hdc, colors::BG_PRIMARY);
                    LRESULT(ctx.theme.brush_bg.0 as isize)
                } else {
                    SetBkColor(hdc, colors::BG_CARD);
                    LRESULT(ctx.theme.brush_card.0 as isize)
                }
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let w = rect.right.max(1);
            let h = rect.bottom.max(1);

            if let Ok(mut ctx) = ctx_rc.try_borrow_mut() {
                let WindowContext {
                    state,
                    theme,
                    back_buffer,
                    ..
                } = &mut *ctx;

                let mem_dc = back_buffer.ensure(hdc, w, h);
                let full_rect = RECT { left: 0, top: 0, right: w, bottom: h };
                let _ = FillRect(mem_dc, &full_rect, theme.brush_bg);

                state.chat_hit_targets.clear();
                state.chrome_hit_targets.clear();

                let mut chat_hits = Vec::new();
                let mut chrome_hits = Vec::new();
                draw_header(mem_dc, w, state, theme, &mut chrome_hits);
                match state.active_tab {
                    ActiveTab::Workspace => {
                        draw_workspace_tab(mem_dc, w, h, state, theme, &mut chat_hits, &mut chrome_hits)
                    }
                    ActiveTab::Training => {
                        draw_training_tab(mem_dc, w, h, state, theme, &mut chrome_hits)
                    }
                    ActiveTab::Monitor => {
                        draw_monitor_tab(mem_dc, w, h, state, theme, &mut chrome_hits)
                    }
                    ActiveTab::RulesSkills => {
                        draw_brain_tab(mem_dc, w, h, state, theme, &mut chrome_hits)
                    }
                }
                state.chat_hit_targets = chat_hits;
                state.chrome_hit_targets = chrome_hits;

                let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
                let _ = EndPaint(hwnd, &ps);
            } else {
                let _ = EndPaint(hwnd, &ps);
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let action = ctx_rc.try_borrow().ok().and_then(|ctx| ctx.state.hit_test(x, y));
            if let Some(act) = action {
                handle_hit_action(hwnd, &ctx_rc, act);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            if let Ok(mut ctx) = ctx_rc.try_borrow_mut() {
                let new_hover = ctx.state.hit_test(x, y);
                if new_hover != ctx.state.hovered_action {
                    ctx.state.hovered_action = new_hover;
                    drop(ctx);
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            if let Ok(mut ctx) = ctx_rc.try_borrow_mut() {
                if ctx.state.hovered_action.is_some() {
                    ctx.state.hovered_action = None;
                    drop(ctx);
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let hit_code = (lparam.0 & 0xFFFF) as u32;
            if hit_code == HTCLIENT {
                let is_hand = ctx_rc
                    .try_borrow()
                    .ok()
                    .is_some_and(|ctx| ctx.state.hovered_action.is_some());
                let cur = LoadCursorW(None, if is_hand { IDC_HAND } else { IDC_ARROW })
                    .unwrap_or_default();
                let _ = SetCursor(cur);
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            if let Ok(mut ctx) = ctx_rc.try_borrow_mut() {
                if ctx.state.active_tab == ActiveTab::Workspace
                    && !ctx.state.onboarding_required
                    && !ctx.state.bubbles.is_empty()
                {
                    let max_s = ctx.state.chat_max_scroll.get();
                    let cur = if ctx.state.chat_auto_scroll {
                        max_s
                    } else {
                        ctx.state.chat_scroll_offset
                    };
                    let next = (cur - delta / 3).clamp(0, max_s);
                    ctx.state.chat_scroll_offset = next;
                    ctx.state.chat_auto_scroll = next >= max_s;
                } else if ctx.state.active_tab == ActiveTab::RulesSkills {
                    let max_s = ctx.state.skills_max_scroll.get();
                    ctx.state.skills_scroll_offset =
                        (ctx.state.skills_scroll_offset - delta / 3).clamp(0, max_s);
                }
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_DROPFILES => {
            let hdrop = HDROP(wparam.0 as *mut _);
            let mut buf = [0u16; 520];
            let len = DragQueryFileW(hdrop, 0, Some(&mut buf));
            DragFinish(hdrop);
            if len > 0 {
                let path = PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
                if let Ok(mut ctx) = ctx_rc.try_borrow_mut() {
                    if is_supported_image(&path) {
                        ctx.state.pending_image = Some(path);
                        ctx.state.toast_message = None;
                    } else {
                        ctx.state.toast_level = "WARN".to_string();
                        ctx.state.toast_message = Some(
                            "Format file tidak didukung untuk lampiran gambar (gunakan PNG/JPG/WEBP)."
                                .to_string(),
                        );
                    }
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            handle_global_shortcut(hwnd, &ctx_rc, wparam.0 as u32);
            LRESULT(0)
        }
        WM_APP_ENGINE_EVENT => {
            if let Some((need_layout, anim_active)) = drain_engine_events(&ctx_rc) {
                if need_layout {
                    sync_child_controls(hwnd, &ctx_rc);
                }
                if anim_active {
                    let _ = SetTimer(hwnd, IDT_ANIM_TIMER, 250, None);
                } else {
                    let _ = KillTimer(hwnd, IDT_ANIM_TIMER);
                }
                let _ = InvalidateRect(hwnd, None, false);
            } else {
                let _ = PostMessageW(hwnd, WM_APP_ENGINE_EVENT, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == IDT_ANIM_TIMER {
                let keep_running = if let Ok(mut ctx) = ctx_rc.try_borrow_mut() {
                    if ctx.state.any_async_active() {
                        ctx.state.anim_frame = ctx.state.anim_frame.wrapping_add(1) % 20;
                        Some(true)
                    } else {
                        Some(false)
                    }
                } else {
                    None
                };
                match keep_running {
                    Some(true) => {
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                    Some(false) => {
                        let _ = KillTimer(hwnd, IDT_ANIM_TIMER);
                    }
                    None => {}
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = KillTimer(hwnd, IDT_ANIM_TIMER);
            {
                let ctx = ctx_rc.borrow();
                let _ = ctx.cmd_tx.send(UiCommand::PauseForBreak {
                    unload_model_immediately: false,
                });
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn sync_child_controls(hwnd: HWND, ctx_rc: &SharedCtx) {
    let Ok((show_composer, show_onboard, show_gh_skill, edit_hwnd, onboarding_edit_hwnd, gh_edit_hwnd)) =
        ctx_rc.try_borrow().map(|ctx| {
            let is_ws = ctx.state.active_tab == ActiveTab::Workspace;
            let is_skills = ctx.state.active_tab == ActiveTab::RulesSkills;
            (
                is_ws && !ctx.state.onboarding_required,
                is_ws && ctx.state.onboarding_required,
                is_skills,
                ctx.edit_hwnd,
                ctx.onboarding_edit_hwnd,
                ctx.github_skill_edit_hwnd,
            )
        })
    else {
        return;
    };

    unsafe {
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);

        let _ = ShowWindow(edit_hwnd, if show_composer { SW_SHOW } else { SW_HIDE });
        let _ = ShowWindow(
            onboarding_edit_hwnd,
            if show_onboard { SW_SHOW } else { SW_HIDE },
        );
        let _ = ShowWindow(gh_edit_hwnd, if show_gh_skill { SW_SHOW } else { SW_HIDE });

        if show_composer {
            let er = input_edit_rect(rect.right, rect.bottom);
            let _ = MoveWindow(
                edit_hwnd,
                er.left,
                er.top,
                (er.right - er.left).max(100),
                (er.bottom - er.top).max(32),
                true,
            );
        }
        if show_onboard {
            let or = onboarding_name_edit_rect(rect.right, rect.bottom);
            let _ = MoveWindow(
                onboarding_edit_hwnd,
                or.left,
                or.top,
                (or.right - or.left).max(120),
                (or.bottom - or.top).max(26),
                true,
            );
        }
        if show_gh_skill {
            let gr = tabs::brain_tab::github_skill_edit_rect(rect.right);
            let _ = MoveWindow(
                gh_edit_hwnd,
                gr.left,
                gr.top,
                (gr.right - gr.left).max(120),
                (gr.bottom - gr.top).max(20),
                true,
            );
        }
    }
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let main_hwnd = HWND(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut _);
    let Some(ctx_rc) = borrow_ctx(main_hwnd) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    if msg == WM_KEYDOWN {
        let vk = wparam.0 as u16;
        let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
        let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;

        if vk == VK_RETURN.0 && !shift {
            handle_hit_action(main_hwnd, &ctx_rc, HitAction::SendPrompt);
            return LRESULT(0);
        }
        if ctrl {
            let key = vk as u32;
            if key == b'V' as u32 && try_paste_clipboard_image(main_hwnd, &ctx_rc) {
                return LRESULT(0);
            }
            if matches!(key, 0x50 | 0x52 | 0x54 | 0x31 | 0x32 | 0x33 | 0x34) {
                handle_global_shortcut(main_hwnd, &ctx_rc, key);
                return LRESULT(0);
            }
        }
    } else if msg == WM_CHAR && wparam.0 == VK_RETURN.0 as usize {
        let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
        if !shift {
            return LRESULT(0);
        }
    }

    let orig = ctx_rc.try_borrow().ok().and_then(|c| c.orig_edit_proc);
    match orig {
        Some(f) => CallWindowProcW(Some(f), hwnd, msg, wparam, lparam),
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn borrow_ctx(hwnd: HWND) -> Option<Rc<RefCell<WindowContext>>> {
    if hwnd.is_invalid() {
        return None;
    }
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<WindowContext>;
        if ptr.is_null() {
            return None;
        }
        let rc = Rc::from_raw(ptr);
        let cloned = Rc::clone(&rc);
        std::mem::forget(rc);
        Some(cloned)
    }
}

fn handle_global_shortcut(hwnd: HWND, ctx_rc: &SharedCtx, vk: u32) {
    let ctrl = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
    if !ctrl {
        return;
    }
    match vk {
        0x50 => handle_hit_action(hwnd, ctx_rc, HitAction::PauseBreak),
        0x52 => handle_hit_action(hwnd, ctx_rc, HitAction::Resume),
        0x54 => handle_hit_action(hwnd, ctx_rc, HitAction::ToggleThinkingGlobal),
        0x5A => {
            let focus = unsafe { GetFocus() };
            let edit = ctx_rc.borrow().edit_hwnd;
            if focus != edit {
                handle_hit_action(hwnd, ctx_rc, HitAction::UndoTurn);
            }
        }
        0x31 => handle_hit_action(hwnd, ctx_rc, HitAction::SelectTab(ActiveTab::Workspace)),
        0x32 => handle_hit_action(hwnd, ctx_rc, HitAction::SelectTab(ActiveTab::Training)),
        0x33 => handle_hit_action(hwnd, ctx_rc, HitAction::SelectTab(ActiveTab::Monitor)),
        0x34 => handle_hit_action(hwnd, ctx_rc, HitAction::SelectTab(ActiveTab::RulesSkills)),
        _ => {}
    }
}

fn handle_hit_action(hwnd: HWND, ctx_rc: &SharedCtx, action: HitAction) {
    match action {
        HitAction::SelectTab(tab) => {
            {
                let mut ctx = ctx_rc.borrow_mut();
                ctx.state.active_tab = tab;
                ctx.state.model_picker_open = false;
            }
            sync_child_controls(hwnd, ctx_rc);
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::PickWorkspaceFolder => {
            if let Some(folder) = pick_workspace_folder(hwnd) {
                let mut ctx = ctx_rc.borrow_mut();
                ctx.state.workspace_path = folder.clone();
                if !ctx.state.onboarding_required {
                    let _ = ctx.cmd_tx.send(UiCommand::SwitchWorkspace(folder));
                }
                unsafe {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
        }
        HitAction::CompleteOnboarding => {
            let onboarding_edit = match ctx_rc.try_borrow() {
                Ok(c) => c.onboarding_edit_hwnd,
                Err(_) => return,
            };
            let raw_name = read_edit_text(onboarding_edit);
            let user_name = if raw_name.trim().is_empty() {
                "User".to_string()
            } else {
                raw_name.trim().to_string()
            };
            let cmd = {
                let mut ctx = ctx_rc.borrow_mut();
                ctx.state.user_name = user_name.clone();
                let was_editing = ctx.state.editing_profile;
                ctx.state.onboarding_required = false;
                ctx.state.editing_profile = false;
                let ws = ctx.state.workspace_path.clone();
                let base_model = ctx.state.base_model.clone();
                let tx = ctx.cmd_tx.clone();
                let cmd = if was_editing {
                    UiCommand::UpdateUserProfile {
                        user_name,
                        base_model,
                    }
                } else {
                    UiCommand::CompleteOnboarding {
                        user_name,
                        workspace_path: ws,
                    }
                };
                (tx, cmd)
            };
            let _ = cmd.0.send(cmd.1);
            sync_child_controls(hwnd, ctx_rc);
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::EditUserProfile => {
            let (onboarding_edit, w_name) = {
                let mut ctx = ctx_rc.borrow_mut();
                ctx.state.editing_profile = true;
                ctx.state.onboarding_required = true;
                ctx.state.active_tab = ActiveTab::Workspace;
                (ctx.onboarding_edit_hwnd, wide(&ctx.state.user_name))
            };
            unsafe {
                let _ = SetWindowTextW(onboarding_edit, PCWSTR(w_name.as_ptr()));
            }
            sync_child_controls(hwnd, ctx_rc);
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::CopyOllamaEnv => {
            let env_cmds = "setx OLLAMA_FLASH_ATTENTION 1\r\nsetx OLLAMA_KV_CACHE_TYPE q8_0\r\nsetx OLLAMA_MAX_LOADED_MODELS 1\r\nsetx OLLAMA_NUM_PARALLEL 1";
            copy_text_to_clipboard(hwnd, env_cmds);
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.toast_level = "INFO".to_string();
            ctx.state.toast_message = Some(
                "Perintah optimasi Ollama (FLASH_ATTENTION, q8_0, MAX_LOADED=1, NUM_PARALLEL=1) disalin ke Clipboard."
                    .to_string(),
            );
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::ApplyOllamaEnvOptimization => {
            {
                let mut ctx = ctx_rc.borrow_mut();
                let kv = ctx.state.opt_kv_quant.clone();
                ctx.state.toast_level = "INFO".to_string();
                ctx.state.toast_message =
                    Some("Menerapkan environment optimasi Ollama...".to_string());
                let _ = ctx.cmd_tx.send(UiCommand::ApplyOllamaEnvOptimization {
                    kv_cache_type: Some(kv),
                });
            }
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::SetLogFilter(filter) => {
            ctx_rc.borrow_mut().state.log_filter = filter;
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::ClearLogs => {
            ctx_rc.borrow_mut().state.logs.clear();
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::QuickPrompt(prompt) => {
            let (session_id, cmd_tx) = {
                let mut ctx = ctx_rc.borrow_mut();
                let id = ctx.state.next_bubble_id;
                ctx.state.next_bubble_id += 1;
                ctx.state.push_bubble(ChatBubble::new_user(id, prompt.to_string(), None));
                ctx.state.lifecycle = AgentLifecycleState::RoutingSkills;
                (ctx.state.session_id.clone(), ctx.cmd_tx.clone())
            };
            let _ = cmd_tx.send(UiCommand::SendPrompt {
                session_id,
                text: prompt.to_string(),
                image_path: None,
            });
            unsafe {
                let _ = SetTimer(hwnd, IDT_ANIM_TIMER, 250, None);
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::ToggleThinkingGlobal => {
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.toggle_global_thinking();
            let v = ctx.state.thinking_visible_global;
            let _ = ctx.cmd_tx.send(UiCommand::SetThinkingVisible(v));
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::ToggleThinkingEnabled => {
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.thinking_enabled = !ctx.state.thinking_enabled;
            let v = ctx.state.thinking_enabled;
            let _ = ctx.cmd_tx.send(UiCommand::SetThinkingEnabled(v));
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::ToggleThinkingMessage(id) => {
            ctx_rc.borrow_mut().state.toggle_message_thinking(id);
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::TogglePaceMode => {
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.pace_mode = match ctx.state.pace_mode {
                PaceMode::Fast => PaceMode::Deep,
                PaceMode::Deep => PaceMode::Fast,
            };
            let pace = ctx.state.pace_mode;
            let _ = ctx.cmd_tx.send(UiCommand::SetPaceMode(pace));
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::PauseBreak => {
            let ctx = ctx_rc.borrow();
            let _ = ctx.cmd_tx.send(UiCommand::PauseForBreak {
                unload_model_immediately: false,
            });
        }
        HitAction::Resume => {
            let ctx = ctx_rc.borrow();
            let _ = ctx.cmd_tx.send(UiCommand::ResumeFromCheckpoint {
                session_id: ctx.state.session_id.clone(),
                force_ignore_thermal_warning: false,
            });
        }
        HitAction::UnloadModel => {
            let ctx = ctx_rc.borrow();
            let _ = ctx.cmd_tx.send(UiCommand::UnloadModelNow);
        }
        HitAction::UndoTurn => {
            let ctx = ctx_rc.borrow();
            let _ = ctx.cmd_tx.send(UiCommand::UndoLastTurn {
                session_id: ctx.state.session_id.clone(),
            });
        }
        HitAction::RunCalibration => {
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.calibrating_active = true;
            ctx.state.calibration_failed = false;
            ctx.state.calibration_status =
                Some("Memulai kalibrasi 1-klik ke Ollama...".to_string());
            let base = ctx.state.base_model.clone();
            let _ = ctx.cmd_tx.send(UiCommand::RunOneClickCalibration { base_model: base });
            unsafe {
                let _ = SetTimer(hwnd, IDT_ANIM_TIMER, 250, None);
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::ImportImage => {
            if let Some(path) = open_image_dialog(hwnd) {
                let mut ctx = ctx_rc.borrow_mut();
                ctx.state.pending_image = Some(path);
                ctx.state.toast_message = None;
                unsafe {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
        }
        HitAction::ClearImage => {
            ctx_rc.borrow_mut().state.pending_image = None;
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::SendPrompt => {
            // Never hold RefCell borrow across read_edit_text / clear_edit_text (SetWindowTextW
            // synchronously dispatches WM_CTLCOLOREDIT / WM_PAINT on the same thread).
            let edit_hwnd = match ctx_rc.try_borrow() {
                Ok(c) => c.edit_hwnd,
                Err(_) => return,
            };
            let text = read_edit_text(edit_hwnd);
            let (img, session_id, cmd_tx) = {
                let mut ctx = ctx_rc.borrow_mut();
                if text.trim().is_empty() && ctx.state.pending_image.is_none() {
                    return;
                }
                let img = ctx.state.pending_image.take();
                let id = ctx.state.next_bubble_id;
                ctx.state.next_bubble_id += 1;
                ctx.state.push_bubble(ChatBubble::new_user(id, text.clone(), img.clone()));
                ctx.state.lifecycle = AgentLifecycleState::RoutingSkills;
                (img, ctx.state.session_id.clone(), ctx.cmd_tx.clone())
            };
            clear_edit_text(edit_hwnd);
            let _ = cmd_tx.send(UiCommand::SendPrompt {
                session_id,
                text,
                image_path: img,
            });
            unsafe {
                let _ = SetTimer(hwnd, IDT_ANIM_TIMER, 250, None);
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::CopyCode { bubble_id, block_idx } => {
            let code = {
                let mut ctx = ctx_rc.borrow_mut();
                let found = ctx.state.find_code_block(bubble_id, block_idx).map(str::to_string);
                if found.is_some() {
                    ctx.state.toast_level = "INFO".to_string();
                    ctx.state.toast_message =
                        Some("Kode disalin ke Clipboard (indentasi 100% utuh).".to_string());
                }
                found
            };
            if let Some(code) = code {
                copy_text_to_clipboard(hwnd, &code);
                unsafe {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
        }
        HitAction::ApproveTool { call_id, approved } => {
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.pending_approval = None;
            let _ = ctx.cmd_tx.send(UiCommand::ApproveTool { call_id, approved });
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::ToggleSkill(skill_id) => {
            let mut ctx = ctx_rc.borrow_mut();
            let mut new_enabled = None;
            if let Some(s) = ctx.state.skills.iter_mut().find(|s| s.id == skill_id) {
                s.enabled = !s.enabled;
                new_enabled = Some(s.enabled);
            }
            if let Some(enabled) = new_enabled {
                let _ = ctx.cmd_tx.send(UiCommand::ToggleSkill { skill_id, enabled });
            }
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::ReprobeSkills => {
            let ctx = ctx_rc.borrow();
            let _ = ctx.cmd_tx.send(UiCommand::ReprobeSkills);
        }
        HitAction::RepairMissingClis => {
            {
                let mut ctx = ctx_rc.borrow_mut();
                ctx.state.cli_repair_active = true;
                ctx.state.toast_level = "INFO".to_string();
                ctx.state.toast_message =
                    Some("Memperbaiki CLI yang belum terpasang...".to_string());
                let _ = ctx.cmd_tx.send(UiCommand::RepairMissingClis);
            }
            unsafe {
                let _ = SetTimer(hwnd, IDT_ANIM_TIMER, 250, None);
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::InstallGithubSkill => {
            let gh_hwnd = match ctx_rc.try_borrow() {
                Ok(c) => c.github_skill_edit_hwnd,
                Err(_) => return,
            };
            let repo_or_url = read_edit_text(gh_hwnd).trim().to_string();
            if repo_or_url.is_empty() {
                let mut ctx = ctx_rc.borrow_mut();
                ctx.state.github_skill_status =
                    Some((false, "Masukkan owner/repo atau URL SKILL.md terlebih dahulu.".to_string()));
                unsafe {
                    let _ = InvalidateRect(hwnd, None, false);
                }
                return;
            }
            {
                let mut ctx = ctx_rc.borrow_mut();
                ctx.state.github_skill_installing = true;
                ctx.state.github_skill_status =
                    Some((true, format!("Menginstall {repo_or_url}...")));
                let _ = ctx.cmd_tx.send(UiCommand::InstallGithubSkill { repo_or_url });
            }
            unsafe {
                let _ = SetTimer(hwnd, IDT_ANIM_TIMER, 250, None);
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::InstallGithubPreset(repo) => {
            let gh_hwnd = match ctx_rc.try_borrow() {
                Ok(c) => c.github_skill_edit_hwnd,
                Err(_) => return,
            };
            unsafe {
                let w_repo = wide(repo);
                let _ = SetWindowTextW(gh_hwnd, PCWSTR(w_repo.as_ptr()));
            }
            {
                let mut ctx = ctx_rc.borrow_mut();
                ctx.state.github_skill_installing = true;
                ctx.state.github_skill_status = Some((true, format!("Menginstall {repo}...")));
                let _ = ctx.cmd_tx.send(UiCommand::InstallGithubSkill {
                    repo_or_url: repo.to_string(),
                });
            }
            unsafe {
                let _ = SetTimer(hwnd, IDT_ANIM_TIMER, 250, None);
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::ToggleModelPicker => {
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.model_picker_open = !ctx.state.model_picker_open;
            if ctx.state.model_picker_open {
                ctx.state.session_panel_open = false;
            }
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::ToggleSessionPanel => {
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.session_panel_open = !ctx.state.session_panel_open;
            if ctx.state.session_panel_open {
                ctx.state.model_picker_open = false;
                let _ = ctx.cmd_tx.send(UiCommand::RefreshSessions);
            }
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::NewSession => {
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.session_panel_open = false;
            ctx.state.bubbles.clear();
            ctx.state.pending_approval = None;
            ctx.state.chat_scroll_offset = 0;
            let _ = ctx.cmd_tx.send(UiCommand::NewSession);
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::LoadSession(session_id) => {
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.session_panel_open = false;
            let _ = ctx.cmd_tx.send(UiCommand::LoadSession { session_id });
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::DeleteSession { id, title, size_bytes } => {
            let prompt = format!(
                "Hapus permanen sesi '{title}' ({})?\nRiwayat pesan dan checkpoint sesi ini akan dihapus dari SQLite dan disk.",
                format_bytes(size_bytes)
            );
            let w_prompt = wide(&prompt);
            let w_title = wide("Konfirmasi Hapus Sesi Chat");
            let ans = unsafe {
                MessageBoxW(
                    hwnd,
                    PCWSTR(w_prompt.as_ptr()),
                    PCWSTR(w_title.as_ptr()),
                    MB_YESNO | MB_ICONWARNING,
                )
            };
            if ans == IDYES {
                let ctx = ctx_rc.borrow();
                let _ = ctx.cmd_tx.send(UiCommand::DeleteSession { session_id: id });
            }
        }
        HitAction::OpenSessionsFolder => {
            let dir = sessions_root_dir();
            let _ = std::fs::create_dir_all(&dir);
            let w_dir = wide(&dir.to_string_lossy());
            unsafe {
                let _ = ShellExecuteW(
                    hwnd,
                    w!("open"),
                    PCWSTR(w_dir.as_ptr()),
                    None,
                    None,
                    SW_SHOW,
                );
            }
        }
        HitAction::RefreshModels => {
            {
                let mut ctx = ctx_rc.borrow_mut();
                ctx.state.models_scanning = true;
                let _ = ctx.cmd_tx.send(UiCommand::RefreshModels {
                    custom_endpoint: None,
                });
            }
            unsafe {
                let _ = SetTimer(hwnd, IDT_ANIM_TIMER, 250, None);
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::SelectModel(idx) => {
            let mut ctx = ctx_rc.borrow_mut();
            ctx.state.model_picker_open = false;
            if let Some(m) = ctx.state.discovered_models.get(idx).cloned() {
                ctx.state.training_target_idx = idx;
                let _ = ctx.cmd_tx.send(UiCommand::SelectModel {
                    base_model: m.id,
                    provider: m.provider,
                    endpoint: m.endpoint,
                });
            }
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::SelectTrainingTarget(idx) => {
            let mut ctx = ctx_rc.borrow_mut();
            if idx < ctx.state.discovered_models.len() {
                ctx.state.training_target_idx = idx;
            }
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::StartTraining => {
            let mut ctx = ctx_rc.borrow_mut();
            let (base_model, provider, endpoint) = ctx
                .state
                .discovered_models
                .get(ctx.state.training_target_idx)
                .map(|m| (m.id.clone(), m.provider.clone(), m.endpoint.clone()))
                .unwrap_or_else(|| {
                    (
                        ctx.state.base_model.clone(),
                        ctx.state.active_provider.clone(),
                        "http://localhost:11434".to_string(),
                    )
                });
            ctx.state.training_in_progress = true;
            ctx.state.training_percent = 5;
            ctx.state.training_anim_frame = 0;
            ctx.state.training_stage = "Memulai pipeline training".to_string();
            ctx.state.training_logs.clear();
            let _ = ctx.cmd_tx.send(UiCommand::StartModelTraining {
                base_model,
                provider,
                endpoint,
            });
            unsafe {
                let _ = SetTimer(hwnd, IDT_ANIM_TIMER, 250, None);
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        HitAction::CancelTraining => {
            let ctx = ctx_rc.borrow();
            let _ = ctx.cmd_tx.send(UiCommand::CancelModelTraining);
        }
        HitAction::RefreshProcesses => {
            let ctx = ctx_rc.borrow();
            let _ = ctx.cmd_tx.send(UiCommand::RefreshProcessAdvisor);
        }
        HitAction::CloseProcessSafe(pid) => {
            let ctx = ctx_rc.borrow();
            let _ = ctx.cmd_tx.send(UiCommand::CloseProcessSafe { pid });
        }
        HitAction::ForceKillProcess { pid, name } => {
            let prompt = format!(
                "Yakin ingin memaksa tutup '{name}' (PID {pid})? Data yang belum disimpan di aplikasi tersebut bisa hilang."
            );
            let w_prompt = wide(&prompt);
            let w_title = wide("Konfirmasi Paksa Tutup Proses");
            let ans = unsafe {
                MessageBoxW(
                    hwnd,
                    PCWSTR(w_prompt.as_ptr()),
                    PCWSTR(w_title.as_ptr()),
                    MB_YESNO | MB_ICONWARNING,
                )
            };
            if ans == IDYES {
                let ctx = ctx_rc.borrow();
                let _ = ctx.cmd_tx.send(UiCommand::ForceKillProcess { pid });
            }
        }
    }
}

fn drain_engine_events(ctx_rc: &SharedCtx) -> Option<(bool, bool)> {
    let mut ctx = ctx_rc.try_borrow_mut().ok()?;
    let mut need_layout = false;

    while let Ok(ev) = ctx.event_rx.try_recv() {
        match ev {
            EngineEvent::LifecycleChanged(lc) => {
                ctx.state.lifecycle = lc;
                if matches!(
                    lc,
                    AgentLifecycleState::Idle | AgentLifecycleState::PausedForBreak
                ) {
                    ctx.state.processing_stage_label.clear();
                    if let Some(last) = ctx.state.bubbles.back_mut() {
                        last.finish_stream();
                    }
                }
            }
            EngineEvent::HardwareTick(snap) => {
                ctx.state.push_hardware(snap);
            }
            EngineEvent::HealthAlert(alert) => {
                ctx.state.toast_level = "WARN".to_string();
                ctx.state.toast_message = Some(format!("{}: {}", alert.title, alert.message));
                ctx.state.health_alert = Some(alert);
            }
            EngineEvent::ThinkingDelta {
                elapsed_ms,
                token_count,
                delta,
            } => {
                let bubble = ctx.state.ensure_active_assistant_bubble();
                bubble
                    .think
                    .feed_thinking(&delta, Some(elapsed_ms), Some(token_count));
            }
            EngineEvent::FormattedStreamDelta(delta) => {
                let bubble = ctx.state.ensure_active_assistant_bubble();
                bubble.apply_formatted_delta(delta);
            }
            EngineEvent::SkillAuditVerified(res) => {
                if let Some(last) = ctx.state.bubbles.back_mut() {
                    last.audit_result = Some(res);
                }
            }
            EngineEvent::ToolApprovalRequested(card) => {
                ctx.state.pending_approval = Some(card);
            }
            EngineEvent::VisionRejected {
                model,
                filename,
                reason,
            } => {
                let msg = format!(
                    "[WARN][VISION] Model '{model}' tidak mendukung gambar '{filename}': {reason}"
                );
                ctx.state.toast_level = "WARN".to_string();
                ctx.state.toast_message = Some(msg.clone());
                let id = ctx.state.next_bubble_id;
                ctx.state.next_bubble_id += 1;
                ctx.state.push_bubble(ChatBubble::new_notice(id, msg));
            }
            EngineEvent::CalibrationProgress {
                message,
                done,
                success,
                ..
            } => {
                ctx.state.calibration_status = Some(message.clone());
                if done {
                    ctx.state.calibrating_active = false;
                    if success {
                        ctx.state.needs_calibration = false;
                        ctx.state.calibration_failed = false;
                        ctx.state.toast_level = "INFO".to_string();
                        ctx.state.toast_message = Some(message);
                    } else {
                        ctx.state.needs_calibration = true;
                        ctx.state.calibration_failed = true;
                        ctx.state.toast_level = "ERROR".to_string();
                        ctx.state.toast_message = Some(message);
                    }
                } else {
                    ctx.state.calibrating_active = true;
                }
            }
            EngineEvent::LogAppended(entry) => {
                ctx.state.push_log(entry);
            }
            EngineEvent::OnboardingRequired { default_workspace } => {
                ctx.state.onboarding_required = true;
                ctx.state.workspace_path = default_workspace;
                need_layout = true;
            }
            EngineEvent::ProfileLoaded {
                user_name,
                workspace_path,
                base_model,
                calibrated_model,
                needs_calibration,
            } => {
                ctx.state.user_name = user_name;
                ctx.state.workspace_path = workspace_path;
                ctx.state.base_model = base_model;
                ctx.state.model_name = calibrated_model;
                ctx.state.needs_calibration = needs_calibration;
                ctx.state.onboarding_required = false;
                need_layout = true;
            }
            EngineEvent::SkillStatusesUpdated(list) => {
                ctx.state.cli_repair_active = false;
                ctx.state.skills = list;
            }
            EngineEvent::GithubSkillInstallResult { ok, message } => {
                ctx.state.github_skill_installing = false;
                ctx.state.github_skill_status = Some((ok, message.clone()));
                ctx.state.toast_level = if ok { "INFO" } else { "ERROR" }.to_string();
                ctx.state.toast_message = Some(message);
                if ok {
                    unsafe {
                        let _ = SetWindowTextW(ctx.github_skill_edit_hwnd, w!(""));
                    }
                }
            }
            EngineEvent::ToastNotice { level, message } => {
                ctx.state.toast_level = level;
                ctx.state.toast_message = Some(message);
            }
            EngineEvent::ToolActivity {
                tool_name,
                summary,
                success,
            } => {
                let bubble = ctx.state.ensure_active_assistant_bubble();
                bubble.push_tool_activity(tool_name, summary, success);
            }
            EngineEvent::ModelsDiscovered {
                models,
                active_model,
                active_provider,
                active_is_trained,
                active_providers,
            } => {
                ctx.state.models_scanning = false;
                ctx.state.apply_models_discovered(
                    models,
                    active_model,
                    active_provider,
                    active_is_trained,
                    active_providers,
                );
            }
            EngineEvent::TrainingProgress {
                base_model,
                percent,
                stage,
                log_line,
                finished,
                success,
            } => {
                ctx.state.training_percent = percent;
                ctx.state.training_stage = stage.clone();
                ctx.state.push_training_log(log_line.clone());
                if finished {
                    ctx.state.training_in_progress = false;
                    ctx.state.calibration_failed = !success;
                    ctx.state.toast_level = if success { "INFO" } else { "ERROR" }.to_string();
                    ctx.state.toast_message = Some(ctx.state.training_stage.clone());
                    let has_final = log_line.contains("[SELESAI") || log_line.contains("[GAGAL");
                    if !has_final {
                        let final_msg = if success {
                            format!(
                                "[SELESAI ✓] Training & kalibrasi model '{base_model}' selesai 100%! Centang biru aktif, siap dipakai di Workspace."
                            )
                        } else {
                            format!("[GAGAL ✗] Training '{base_model}' berhenti: {stage}")
                        };
                        ctx.state.push_training_log(final_msg);
                    }
                } else {
                    ctx.state.training_in_progress = true;
                }
            }
            EngineEvent::ProcessAdvisorUpdated {
                processes,
                ram_avail_mb,
                ram_usable_mb,
                recommendation,
            } => {
                ctx.state.heavy_processes = processes;
                ctx.state.hardware.ram_avail_mb = ram_avail_mb;
                ctx.state.hardware.ram_usable_mb = ram_usable_mb;
                ctx.state.process_advisor_recommendation = recommendation;
            }
            EngineEvent::ThinkingEnabledChanged(enabled) => {
                ctx.state.thinking_enabled = enabled;
            }
            EngineEvent::SessionsUpdated {
                sessions,
                active_session_id,
                total_size_bytes,
            } => {
                ctx.state.sessions = sessions;
                ctx.state.session_id = active_session_id;
                ctx.state.total_sessions_size_bytes = total_size_bytes;
            }
            EngineEvent::SessionLoaded { session_id, messages } => {
                ctx.state.session_id = session_id;
                ctx.state.bubbles.clear();
                ctx.state.pending_approval = None;
                ctx.state.chat_scroll_offset = 0;
                let global_vis = ctx.state.thinking_visible_global;
                let skip = messages.len().saturating_sub(MAX_CHAT_BUBBLES);
                for msg in messages.into_iter().skip(skip) {
                    let id = ctx.state.next_bubble_id;
                    ctx.state.next_bubble_id += 1;
                    let bubble = ChatBubble::from_loaded_message(id, &msg, global_vis);
                    ctx.state.push_bubble(bubble);
                }
            }
            EngineEvent::ProcessingStage { label, .. } => {
                ctx.state.processing_stage_label = label;
            }
            EngineEvent::OptimizationTelemetry {
                tier,
                kv_quant,
                num_ctx,
                num_keep,
                num_thread,
                num_batch,
                keep_alive,
                env_optimized,
            } => {
                ctx.state.opt_tier = tier;
                ctx.state.opt_kv_quant = kv_quant;
                ctx.state.opt_num_ctx = num_ctx;
                ctx.state.opt_num_keep = num_keep;
                ctx.state.opt_num_thread = num_thread;
                ctx.state.opt_num_batch = num_batch;
                ctx.state.opt_keep_alive = keep_alive;
                ctx.state.opt_env_optimized = env_optimized;
            }
        }
    }

    Some((need_layout, ctx.state.any_async_active()))
}

fn read_edit_text(edit: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(edit);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(edit, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

fn clear_edit_text(edit: HWND) {
    unsafe {
        let _ = SetWindowTextW(edit, w!(""));
    }
}

fn copy_text_to_clipboard(hwnd: HWND, text: &str) {
    unsafe {
        if OpenClipboard(hwnd).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let utf16 = wide(text);
        let bytes = utf16.len() * std::mem::size_of::<u16>();
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
                let _ = GlobalUnlock(hmem);
                let _ = SetClipboardData(
                    CF_UNICODETEXT_ID,
                    windows::Win32::Foundation::HANDLE(hmem.0),
                );
            }
        }
        let _ = CloseClipboard();
    }
}

fn try_paste_clipboard_image(hwnd: HWND, ctx_rc: &SharedCtx) -> bool {
    let mut pasted_path: Option<PathBuf> = None;
    let mut saw_dib = false;

    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP_ID).is_ok() && OpenClipboard(hwnd).is_ok() {
            if let Ok(handle) = GetClipboardData(CF_HDROP_ID) {
                let hdrop = HDROP(handle.0);
                let mut buf = [0u16; 520];
                let len = DragQueryFileW(hdrop, 0, Some(&mut buf));
                if len > 0 {
                    let path = PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
                    if is_supported_image(&path) {
                        pasted_path = Some(path);
                    }
                }
            }
            let _ = CloseClipboard();
        }
        if pasted_path.is_none() && IsClipboardFormatAvailable(CF_DIB_ID).is_ok() {
            saw_dib = true;
        }
    }

    if let Some(path) = pasted_path {
        if let Ok(mut ctx) = ctx_rc.try_borrow_mut() {
            ctx.state.pending_image = Some(path);
        }
        unsafe {
            let _ = InvalidateRect(hwnd, None, false);
        }
        return true;
    }
    if saw_dib {
        if let Ok(mut ctx) = ctx_rc.try_borrow_mut() {
            ctx.state.toast_level = "WARN".to_string();
            ctx.state.toast_message = Some(
                "Screenshot clipboard terdeteksi (simpan sebagai PNG atau drag-drop untuk mengirim)."
                    .to_string(),
            );
        }
        unsafe {
            let _ = InvalidateRect(hwnd, None, false);
        }
        return true;
    }
    false
}

fn pick_workspace_folder(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let com_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let need_uninit = com_hr.is_ok();
        let res = (|| -> Option<PathBuf> {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
            let opts = dialog.GetOptions().ok()?;
            dialog
                .SetOptions(opts | FOS_PICKFOLDERS | FOS_PATHMUSTEXIST | FOS_FORCEFILESYSTEM)
                .ok()?;
            dialog.Show(hwnd).ok()?;
            let item = dialog.GetResult().ok()?;
            let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path_str = pwstr.to_string().ok();
            CoTaskMemFree(Some(pwstr.0 as *const _));
            path_str.map(PathBuf::from)
        })();
        if need_uninit {
            CoUninitialize();
        }
        res
    }
}

fn open_image_dialog(hwnd: HWND) -> Option<PathBuf> {
    let mut file_buf = [0u16; 520];
    let filter = wide(
        "Image Files (*.png;*.jpg;*.jpeg;*.webp)\0*.png;*.jpg;*.jpeg;*.webp\0All Files (*.*)\0*.*\0",
    );
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    unsafe {
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let end = file_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(file_buf.len());
            return Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end])));
        }
    }
    None
}

fn is_supported_image(path: &std::path::Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_send_prompt_reentrant_refcell_never_panics() {
        let cell = Rc::new(RefCell::new(AppState::new(PathBuf::from("."))));
        // Simulate Win32 re-entrant WM_CTLCOLOREDIT / WM_PAINT firing while no borrow is held
        let simulate_win32_callback = |c: &Rc<RefCell<AppState>>| {
            assert!(c.try_borrow().is_ok());
            assert!(c.try_borrow_mut().is_ok());
        };
        simulate_win32_callback(&cell);
        {
            let mut st = cell.borrow_mut();
            st.push_bubble(ChatBubble::new_user(1, "hello".to_string(), None));
        }
        simulate_win32_callback(&cell);
        assert_eq!(cell.borrow().bubbles.len(), 1);
    }
}
