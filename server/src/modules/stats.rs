//! Live system stats.
use serde::Serialize;
use sysinfo::{Disks, System};

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Stats {
    pub hostname: String,
    pub cpu: f32,
    pub cpu_cores: usize,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub disk_used: u64,
    pub disk_total: u64,
    pub load: [f64; 3],
    pub uptime: u64,
    pub battery: Option<u8>,
    pub charging: Option<bool>,
}

pub struct StatsReader {
    sys: Option<System>,
    disks: Option<Disks>,
}

impl StatsReader {
    pub fn new() -> Self {
        StatsReader { sys: System::new().ok(), disks: Disks::new_with_refreshed_list().ok() }
    }

    pub fn read(&mut self) -> Stats {
        let mut s = Stats {
            hostname: System::host_name().ok().unwrap_or_default(),
            uptime: System::uptime().unwrap_or(0),
            ..Default::default()
        };
        if let Some(sys) = self.sys.as_mut() {
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            s.cpu = sys.global_cpu_usage();
            s.cpu_cores = sys.cpus().len();
            s.mem_used = sys.used_memory();
            s.mem_total = sys.total_memory();
            s.swap_used = sys.used_swap();
            s.swap_total = sys.total_swap();
        }
        if let Ok(l) = System::load_average() {
            s.load = [l.one, l.five, l.fifteen];
        }
        if let Some(disks) = self.disks.as_mut() {
            disks.refresh(true);
        }
        let root_mount = system_drive();
        if let Some(root) = self.disks.iter().flat_map(|d| d.iter()).find(|d| d.mount_point() == root_mount.as_path()) {
            s.disk_total = root.total_space();
            s.disk_used = root.total_space() - root.available_space();
        }
        (s.battery, s.charging) = battery();
        s
    }
}

/// The disk to report: `/`, or the drive Windows is installed on.
fn system_drive() -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        std::path::PathBuf::from(format!("{drive}\\"))
    }
    #[cfg(unix)]
    {
        std::path::PathBuf::from("/")
    }
}

/// (percent, charging) for the first battery, if there is one.
#[cfg(unix)]
fn battery() -> (Option<u8>, Option<bool>) {
    if let Ok(rd) = std::fs::read_dir("/sys/class/power_supply") {
        for e in rd.flatten() {
            let p = e.path();
            if std::fs::read_to_string(p.join("type")).map(|t| t.trim() == "Battery").unwrap_or(false) {
                return (
                    std::fs::read_to_string(p.join("capacity")).ok().and_then(|v| v.trim().parse().ok()),
                    std::fs::read_to_string(p.join("status")).ok().map(|v| v.trim() != "Discharging"),
                );
            }
        }
    }
    (None, None)
}

#[cfg(windows)]
fn battery() -> (Option<u8>, Option<bool>) {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut ps = SYSTEM_POWER_STATUS::default();
    // BatteryFlag 128 = no battery; 255 = unknown.
    if unsafe { GetSystemPowerStatus(&mut ps) }.is_err() || ps.BatteryFlag & 128 != 0 || ps.BatteryLifePercent > 100 {
        return (None, None);
    }
    (Some(ps.BatteryLifePercent), Some(ps.ACLineStatus == 1))
}
