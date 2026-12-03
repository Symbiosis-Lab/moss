//! Machine facts from `NSProcessInfo`, as plain values for `system::resource_heartbeat`.

use objc2_foundation::{NSProcessInfo, NSProcessInfoThermalState as T};

pub fn physical_memory_mb() -> u64 {
    NSProcessInfo::processInfo().physicalMemory() / (1024 * 1024)
}

pub fn os_version() -> String {
    let v = NSProcessInfo::processInfo().operatingSystemVersion();
    format!("{}.{}.{}", v.majorVersion, v.minorVersion, v.patchVersion)
}

pub fn thermal_state() -> &'static str {
    match NSProcessInfo::processInfo().thermalState() {
        T::Nominal => "nominal",
        T::Fair => "fair",
        T::Serious => "serious",
        T::Critical => "critical",
        _ => "unknown",
    }
}

pub fn low_power_mode() -> bool {
    NSProcessInfo::processInfo().isLowPowerModeEnabled()
}
