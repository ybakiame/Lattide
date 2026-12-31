//! One message-only return address per in-flight command. Only scalars cross
//! the process boundary. The manager never waits for a consumer to dispatch.
use super::*;
use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

pub(super) const REQUEST: u32 = WM_APP + 0x14c;
const REPLY: u32 = WM_APP + 0x14d;
const CLASS_NAME: *const u16 = w!("Lattide.Receipt.1");
const TARGET: *const u16 = w!("lattide.display.1");
const OP: *const u16 = w!("lattide.operation.1");
const SERIAL: *const u16 = w!("lattide.serial.1");

unsafe extern "system" fn receive(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == REPLY {
        unsafe {
            if wp != 0
                && GetPropW(h, SERIAL) as usize == wp
                && GetWindowLongPtrW(h, GWLP_USERDATA) == 0
            {
                SetWindowLongPtrW(h, GWLP_USERDATA, lp);
            }
        }
        return 0;
    }
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

pub struct Receipt {
    h: HWND,
    server: HWND,
    pid: u32,
    deadline: Instant,
}

pub fn send(cmd: Command) -> Result<Receipt, String> {
    if Command::decode(cmd.code(), cmd.target()) != Some(cmd) {
        return Err("桌面命令无效".into());
    }
    let server = manager();
    if matches!(cmd, Command::Workspace(_) | Command::Display(_)) {
        let pid = layout::owner(server);
        if pid != 0 {
            // Let the foreground panel hand activation to the layout manager.
            unsafe {
                AllowSetForegroundWindow(pid);
            }
        }
    }
    Receipt::post(server, cmd.code(), cmd.target())
}

impl Receipt {
    pub(super) fn post(server: HWND, op: usize, target: Option<DisplayId>) -> Result<Self, String> {
        let pid = layout::owner(server);
        if pid == 0 {
            return Err("管理器未运行".into());
        }
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let serial =
            ((std::process::id() as usize) << 32) | NEXT.fetch_add(1, Ordering::Relaxed) as usize;
        unsafe {
            let instance = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                lpszClassName: CLASS_NAME,
                lpfnWndProc: Some(receive),
                hInstance: instance,
                ..Default::default()
            });
            let h = CreateWindowExW(
                0,
                CLASS_NAME,
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                instance,
                null(),
            );
            if h.is_null() {
                return Err("无法创建操作回执".into());
            }
            let receipt = Self {
                h,
                server,
                pid,
                deadline: Instant::now() + Duration::from_millis(1800),
            };
            if SetPropW(h, OP, op as HANDLE) == 0
                || target.is_some_and(|id| SetPropW(h, TARGET, id.value() as HANDLE) == 0)
                || SetPropW(h, SERIAL, serial as HANDLE) == 0
                || PostMessageW(server, REQUEST, h as usize, serial as isize) == 0
            {
                return Err("无法发送桌面命令".into());
            }
            Ok(receipt)
        }
    }
    pub fn poll(&self) -> Result<Option<Outcome>, String> {
        drain_client(self.h, REPLY);
        match unsafe { GetWindowLongPtrW(self.h, GWLP_USERDATA) } {
            1 => Ok(Some(Outcome::Accepted)),
            2 => Ok(Some(Outcome::Applied)),
            3 => Ok(Some(Outcome::Unchanged)),
            4 => Ok(Some(Outcome::Rejected)),
            _ if layout::owner(self.server) != self.pid => Err("管理器已断开".into()),
            _ if Instant::now() >= self.deadline => Err("操作超时，请核对当前状态".into()),
            _ => Ok(None),
        }
    }
    /// CLI only. Graphical clients call poll from their event loop.
    pub fn wait(&self) -> Result<Outcome, String> {
        loop {
            if let Some(outcome) = self.poll()? {
                return Ok(outcome);
            }
            unsafe {
                MsgWaitForMultipleObjects(0, null(), 0, 25, QS_POSTMESSAGE);
            }
        }
    }
}
impl Drop for Receipt {
    fn drop(&mut self) {
        unsafe {
            RemovePropW(self.h, SERIAL);
            RemovePropW(self.h, OP);
            RemovePropW(self.h, TARGET);
            DestroyWindow(self.h);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Command(Command),
    Activate(usize),
}
pub struct Request {
    h: HWND,
    serial: usize,
    pub operation: Operation,
}
impl Request {
    pub fn reply(self, outcome: Outcome) {
        unsafe {
            if GetPropW(self.h, SERIAL) as usize == self.serial {
                PostMessageW(self.h, REPLY, self.serial, outcome as isize);
            }
        }
    }
}

impl Server {
    pub fn request(&mut self, msg: &MSG) -> Option<Request> {
        if msg.hwnd != self.h || msg.message != REQUEST {
            return None;
        }
        let h = msg.wParam as HWND;
        let serial = msg.lParam as usize;
        let mut class = [0; 48];
        let n = unsafe { GetClassNameW(h, class.as_mut_ptr(), 48) } as usize;
        if !class[..n]
            .iter()
            .copied()
            .eq("Lattide.Receipt.1".encode_utf16())
            || serial == 0
            || layout::owner(h) as usize != serial >> 32
            || self.recent.contains(&(msg.wParam, serial))
        {
            return None;
        }
        let code = unsafe { GetPropW(h, OP) as usize };
        let target = DisplayId::new(unsafe { GetPropW(h, TARGET) } as u64);
        if unsafe { GetPropW(h, SERIAL) as usize } != serial {
            return None;
        }
        let operation = if code >> 32 != 0 && target.is_none() {
            Operation::Activate(code)
        } else {
            Operation::Command(Command::decode(code, target)?)
        };
        if self.recent.len() == 128 {
            self.recent.pop_front();
        }
        self.recent.push_back((msg.wParam, serial));
        Some(Request {
            h,
            serial,
            operation,
        })
    }
}

#[test]
fn targeted_receipts_preserve_all_device_bits_and_require_a_target() {
    let mut server = super::test_server();
    let target = DisplayId::new(0xffff_aaaa_0000_bbbb).unwrap();
    for action in [DisplayAction::Focus(target), DisplayAction::Move(target)] {
        let cmd = Command::Display(action);
        for id in [None, cmd.target()] {
            let receipt = Receipt::post(server.h, cmd.code(), id).unwrap();
            let mut msg = MSG::default();
            assert_ne!(
                unsafe { PeekMessageW(&mut msg, server.h, REQUEST, REQUEST, PM_REMOVE) },
                0
            );
            if id.is_none() {
                assert!(server.request(&msg).is_none());
            } else {
                let request = server.request(&msg).unwrap();
                assert_eq!(request.operation, Operation::Command(cmd));
                request.reply(Outcome::Applied);
                assert_eq!(receipt.wait(), Ok(Outcome::Applied));
            }
        }
    }
}
