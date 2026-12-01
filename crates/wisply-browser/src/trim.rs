use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, SetProcessWorkingSetSize};

fn family() -> Vec<u32> {
    let mut all: Vec<(u32, u32)> = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return Vec::new() };
        let mut row = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut row).is_ok();
        while more {
            all.push((row.th32ProcessID, row.th32ParentProcessID));
            more = Process32NextW(snap, &mut row).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    children(&all, std::process::id())
}

fn children(all: &[(u32, u32)], root: u32) -> Vec<u32> {
    let mut found = vec![root];
    let mut at = 0;
    while let Some(parent) = found.get(at).copied() {
        let more: Vec<u32> =
            all.iter().filter(|(pid, up)| *up == parent && !found.contains(pid)).map(|(pid, _)| *pid).collect();
        found.extend(more);
        at += 1;
    }
    found.split_off(1)
}

pub fn tree() {
    for pid in family() {
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_SET_QUOTA, false, pid) {
                let _ = SetProcessWorkingSetSize(process, usize::MAX, usize::MAX);
                let _ = CloseHandle(process);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_own_children_are_found() {
        let all = [(2, 1), (3, 2), (4, 3), (5, 9), (1, 1)];
        assert_eq!(children(&all, 1), [2, 3, 4]);
        assert!(children(&all, 7).is_empty());
    }
}
