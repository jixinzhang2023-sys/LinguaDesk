use super::{fail, Endpoint, Result};
use std::{
    collections::BTreeSet,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use wasapi::{DeviceEnumerator, Direction};
use windows_sys::Win32::{
    Foundation::{FILETIME, HWND, LPARAM, WAIT_TIMEOUT},
    System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GetShellWindow, GetWindowTextLengthW, GetWindowThreadProcessId,
        IsWindowVisible,
    },
};

const UNAVAILABLE: &str = "目标应用已退出或无法访问，请刷新应用列表并重新选择";

pub(super) struct Target {
    handle: OwnedHandle,
    pub pid: u32,
    pub endpoint: Endpoint,
}

impl Target {
    fn open(pid: u32) -> Result<Self> {
        let mut shell = 0;
        unsafe { GetWindowThreadProcessId(GetShellWindow(), &mut shell) };
        if pid == 0 || pid == std::process::id() || pid == shell {
            return Err(fail(UNAVAILABLE));
        }
        let raw = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if raw.is_null() {
            return Err(fail(UNAVAILABLE));
        }
        // OpenProcess transfers one handle to us. Retain it throughout capture to track this instance.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut created = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        if unsafe { GetProcessTimes(raw, &mut created, &mut exit, &mut kernel, &mut user) } == 0
            || unsafe { QueryFullProcessImageNameW(raw, 0, path.as_mut_ptr(), &mut len) } == 0
        {
            return Err(fail(UNAVAILABLE));
        }
        let path = String::from_utf16_lossy(&path[..len as usize]);
        let executable = path.rsplit('\\').next().unwrap_or_default();
        let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
        let target = Self {
            pid,
            handle,
            endpoint: Endpoint {
                id: format!("{pid}:{created}"),
                name: format!("{executable} · PID {pid}"),
            },
        };
        target.check_running()?;
        Ok(target)
    }

    pub fn resolve(id: &str) -> Result<Self> {
        let pid = id
            .split_once(':')
            .and_then(|(pid, _)| pid.parse().ok())
            .ok_or_else(|| fail("请先选择要采集声音的应用"))?;
        let target = Self::open(pid)?;
        if target.endpoint.id != id {
            return Err(fail(UNAVAILABLE));
        }
        Ok(target)
    }

    pub fn check_running(&self) -> Result<()> {
        if unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 0) } != WAIT_TIMEOUT {
            return Err(fail(UNAVAILABLE));
        }
        Ok(())
    }
}

unsafe extern "system" fn collect_window(window: HWND, context: LPARAM) -> i32 {
    if unsafe { IsWindowVisible(window) != 0 && GetWindowTextLengthW(window) > 0 } {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        // EnumWindows calls synchronously while the set in endpoints is alive.
        unsafe { &mut *(context as *mut BTreeSet<u32>) }.insert(pid);
    }
    1
}

pub(super) fn endpoints() -> Result<Vec<Endpoint>> {
    let mut pids = BTreeSet::<u32>::new();
    if unsafe {
        EnumWindows(
            Some(collect_window),
            std::ptr::from_mut(&mut pids) as LPARAM,
        )
    } == 0
    {
        return Err(fail("无法读取应用列表，请刷新后重试"));
    }
    let windows = pids.clone();
    // Include background players with audio sessions, even when their windows are hidden.
    if let Ok(devices) = DeviceEnumerator::new()
        .and_then(|enumerator| enumerator.get_device_collection(Direction::Render))
    {
        for index in 0..devices.get_nbr_devices().unwrap_or(0) {
            let sessions = devices
                .get_device_at_index(index)
                .and_then(|device| device.get_iaudiosessionmanager())
                .and_then(|manager| manager.get_audiosessionenumerator());
            if let Ok(sessions) = sessions {
                for index in 0..sessions.get_count().unwrap_or(0) {
                    if let Ok(pid) = sessions.get_session(index).and_then(|s| s.get_process_id()) {
                        pids.insert(pid);
                    }
                }
            }
        }
    }
    let mut endpoints: Vec<_> = pids
        .into_iter()
        .filter_map(|pid| {
            let mut endpoint = Target::open(pid).ok()?.endpoint;
            // Window visibility is a picker hint, not part of the authorization scope.
            if !windows.contains(&pid) {
                endpoint.name.push_str(" · 后台音频");
            }
            Some(endpoint)
        })
        .collect();
    endpoints.sort_by_cached_key(|endpoint| endpoint.name.to_lowercase());
    Ok(endpoints)
}
