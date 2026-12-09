//! RAM total del equipo, para ofrecer solo las cantidades que caben. Sin dependencias nuevas:
//! Windows `GlobalMemoryStatusEx`, Linux `/proc/meminfo`, macOS `sysctl hw.memsize`.

/// RAM total en MB, o `None` si no se pudo leer.
pub fn total_mb() -> Option<u64> {
    imp::total_bytes().map(|b| b / (1024 * 1024)).filter(|&mb| mb >= 512)
}

#[cfg(windows)]
mod imp {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }
    pub fn total_bytes() -> Option<u64> {
        // SAFETY: estructura con el tamaño correcto en `length`, como pide la API.
        unsafe {
            let mut s: MemoryStatusEx = std::mem::zeroed();
            s.length = std::mem::size_of::<MemoryStatusEx>() as u32;
            (GlobalMemoryStatusEx(&mut s) != 0).then_some(s.total_phys)
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub fn total_bytes() -> Option<u64> {
        let s = std::fs::read_to_string("/proc/meminfo").ok()?;
        super::parse_meminfo(&s)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    pub fn total_bytes() -> Option<u64> {
        let out = std::process::Command::new("/usr/sbin/sysctl").args(["-n", "hw.memsize"]).output().ok()?;
        String::from_utf8(out.stdout).ok()?.trim().parse().ok()
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod imp {
    pub fn total_bytes() -> Option<u64> {
        None
    }
}

#[allow(dead_code)]
fn parse_meminfo(s: &str) -> Option<u64> {
    let line = s.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

#[tauri::command]
pub fn system_memory_mb() -> Option<u64> {
    total_mb()
}

#[cfg(test)]
mod tests {
    #[test]
    fn lee_meminfo() {
        assert_eq!(super::parse_meminfo("MemTotal:       16314172 kB\nMemFree: 1 kB"), Some(16314172 * 1024));
        assert_eq!(super::parse_meminfo("nada"), None);
    }
    #[test]
    fn este_equipo_tiene_ram() {
        assert!(super::total_mb().unwrap_or(0) >= 512);
    }
}
