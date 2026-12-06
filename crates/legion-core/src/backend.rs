use crate::error::{LegionError, Result};
use crate::model::{
    BatteryMode, BatteryStatus, DetectedDrivers, DeviceInfo, FirmwareAttribute, GpuModeState,
    GpuWorkingMode, HardwareSnapshot, PowerMode, ToggleKind, ToggleStates,
};
use crate::sensors::{has_nvidia_smi, read_battery_hardware, read_sensors};
use crate::sysfs::Sysfs;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct LegionBackend {
    sysfs: Sysfs,
    enable_nvidia_smi: bool,
}

impl Default for LegionBackend {
    fn default() -> Self {
        Self::new(Sysfs::default(), true)
    }
}

impl LegionBackend {
    pub fn new(sysfs: Sysfs, enable_nvidia_smi: bool) -> Self {
        Self {
            sysfs,
            enable_nvidia_smi,
        }
    }

    pub fn sysfs(&self) -> &Sysfs {
        &self.sysfs
    }

    fn find_ideapad_dir(&self) -> Option<PathBuf> {
        let base = self.sysfs.path("/sys/bus/platform/drivers/ideapad_acpi");
        if let Ok(entries) = std::fs::read_dir(&base) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.starts_with("VPC2004:") {
                    return Some(entry.path());
                }
            }
        }
        let direct = self.sysfs.path("/sys/bus/platform/devices/VPC2004:00");
        if direct.exists() {
            return Some(direct);
        }
        None
    }

    fn find_legion_platform_dir(&self) -> Option<PathBuf> {
        let candidates = [
            "/sys/bus/platform/drivers/legion/legion",
            "/sys/bus/platform/devices/legion",
        ];
        for c in candidates {
            let path = self.sysfs.path(c);
            if path.exists() {
                return Some(path);
            }
        }
        let drv = self.sysfs.path("/sys/bus/platform/drivers/legion");
        if let Ok(entries) = std::fs::read_dir(drv) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.join("powermode").exists() || p.join("rapidcharge").exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    fn find_wmi_other_attrs_dir(&self) -> Option<PathBuf> {
        let dirs = self
            .sysfs
            .read_dir_entries("/sys/class/firmware-attributes");
        for dir in dirs {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with("lenovo-wmi-other") {
                let attrs = dir.join("attributes");
                if attrs.exists() {
                    return Some(attrs);
                }
            }
        }
        None
    }

    fn find_gamezone_profile_dir(&self) -> Option<PathBuf> {
        let dirs = self.sysfs.read_dir_entries("/sys/class/platform-profile");
        for dir in dirs {
            let name = std::fs::read_to_string(dir.join("name"))
                .ok()
                .map(|s| s.trim().to_string());
            if name.as_deref() == Some("lenovo-wmi-gamezone") {
                return Some(dir);
            }
        }
        None
    }

    fn find_platform_profile_dir(&self) -> Option<PathBuf> {
        let dirs = self.sysfs.read_dir_entries("/sys/class/platform-profile");
        let mut legion_dir = None;
        let mut fallback_dir = None;
        for dir in dirs {
            if !dir.join("profile").exists() {
                continue;
            }
            let name = std::fs::read_to_string(dir.join("name"))
                .ok()
                .map(|s| s.trim().to_string());
            match name.as_deref() {
                Some("lenovo-wmi-gamezone") => return Some(dir),
                Some("lenovo-legion") if legion_dir.is_none() => legion_dir = Some(dir),
                _ if fallback_dir.is_none() => fallback_dir = Some(dir),
                _ => {}
            }
        }
        legion_dir.or(fallback_dir)
    }

    pub fn detect_drivers(&self) -> DetectedDrivers {
        DetectedDrivers {
            lenovo_wmi_gamezone: self.find_gamezone_profile_dir().is_some(),
            lenovo_wmi_other: self.find_wmi_other_attrs_dir().is_some(),
            ideapad_acpi: self.find_ideapad_dir().is_some(),
            legion_laptop: self.find_legion_platform_dir().is_some(),
            nvidia_smi: self.enable_nvidia_smi && has_nvidia_smi(),
        }
    }

    pub fn read_device_info(&self) -> DeviceInfo {
        let kernel_version = self
            .sysfs
            .read_string_opt("/proc/sys/kernel/osrelease")
            .unwrap_or_else(|| "unknown".into());
        DeviceInfo {
            vendor: self
                .sysfs
                .read_string_opt("/sys/class/dmi/id/sys_vendor")
                .unwrap_or_else(|| "Unknown".into()),
            product_name: self
                .sysfs
                .read_string_opt("/sys/class/dmi/id/product_name")
                .unwrap_or_else(|| "Unknown".into()),
            product_family: self
                .sysfs
                .read_string_opt("/sys/class/dmi/id/product_family")
                .unwrap_or_else(|| "Unknown".into()),
            bios_version: self
                .sysfs
                .read_string_opt("/sys/class/dmi/id/bios_version")
                .unwrap_or_else(|| "Unknown".into()),
            kernel_version,
            drivers: self.detect_drivers(),
        }
    }

    pub fn read_power_mode(&self) -> (Option<PowerMode>, Vec<PowerMode>) {
        if let Some(dir) = self.find_platform_profile_dir() {
            let current = std::fs::read_to_string(dir.join("profile"))
                .ok()
                .and_then(|s| PowerMode::from_platform_profile(&s));
            let choices = std::fs::read_to_string(dir.join("choices"))
                .ok()
                .map(|s| parse_power_choices(&s))
                .unwrap_or_default();
            if current.is_some() || !choices.is_empty() {
                return (current, choices);
            }
        }

        let current = self
            .sysfs
            .read_string_opt("/sys/firmware/acpi/platform_profile")
            .and_then(|s| PowerMode::from_platform_profile(&s));
        let choices = self
            .sysfs
            .read_string_opt("/sys/firmware/acpi/platform_profile_choices")
            .map(|s| parse_power_choices(&s))
            .unwrap_or_default();
        (current, choices)
    }

    pub fn set_power_mode(&self, mode: PowerMode) -> Result<()> {
        let (_, choices) = self.read_power_mode();
        if !choices.is_empty() && !choices.contains(&mode) {
            return Err(LegionError::Unsupported(format!(
                "power mode {} is not offered by firmware",
                mode.label()
            )));
        }

        let profile_str = mode.to_platform_profile();
        // Linux 6.14+ rejects writing "custom" to the legacy
        // /sys/firmware/acpi/platform_profile aggregate file (-EINVAL), so
        // prefer the class device interface when available.
        if let Some(dir) = self.find_platform_profile_dir() {
            let path = dir.join("profile");
            return std::fs::write(&path, profile_str).map_err(|e| LegionError::from_io(path, e));
        }

        if self.sysfs.exists("/sys/firmware/acpi/platform_profile") {
            return self
                .sysfs
                .write_string("/sys/firmware/acpi/platform_profile", profile_str);
        }

        Err(LegionError::Unsupported(
            "no platform_profile sysfs interface detected".into(),
        ))
    }

    pub fn read_custom_attributes(&self) -> Vec<FirmwareAttribute> {
        let Some(attrs_dir) = self.find_wmi_other_attrs_dir() else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(&attrs_dir) else {
            return Vec::new();
        };

        let mut attrs = Vec::new();
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(current_value) = read_i64(&dir.join("current_value")) else {
                continue;
            };
            let min_value = read_i64(&dir.join("min_value")).unwrap_or(0);
            let max_value = read_i64(&dir.join("max_value")).unwrap_or(0);
            let step = read_i64(&dir.join("scalar_increment")).unwrap_or(1);
            let default_value = read_i64(&dir.join("default_value"));
            let display_name = std::fs::read_to_string(dir.join("display_name"))
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| name.clone());
            let writable = max_value > min_value && step > 0;
            let unit = if name.contains("temp") {
                "°C".to_string()
            } else {
                "W".to_string()
            };

            attrs.push(FirmwareAttribute {
                name,
                display_name,
                current_value,
                default_value,
                min_value,
                max_value,
                step,
                writable,
                unit,
            });
        }

        attrs.sort_by(|a, b| a.name.cmp(&b.name));
        attrs
    }

    pub fn set_custom_attribute(&self, name: &str, value: i64) -> Result<()> {
        if !is_valid_custom_attribute_name(name) {
            return Err(LegionError::InvalidValue {
                field: "attribute".into(),
                reason: format!("invalid firmware attribute name '{name}'"),
            });
        }

        let Some(attrs_dir) = self.find_wmi_other_attrs_dir() else {
            return Err(LegionError::Unsupported(
                "lenovo-wmi-other firmware attributes not available".into(),
            ));
        };

        let attr_dir = attrs_dir.join(name);
        let dir_meta = std::fs::symlink_metadata(&attr_dir).map_err(|_| {
            LegionError::Unsupported(format!("firmware attribute '{name}' not found"))
        })?;
        if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
            return Err(LegionError::Unsupported(format!(
                "firmware attribute '{name}' not found"
            )));
        }

        let canonical_attrs = attrs_dir
            .canonicalize()
            .map_err(|e| LegionError::from_io(&attrs_dir, e))?;
        let canonical_attr = attr_dir
            .canonicalize()
            .map_err(|e| LegionError::from_io(&attr_dir, e))?;
        if canonical_attr.parent() != Some(canonical_attrs.as_path()) {
            return Err(LegionError::InvalidValue {
                field: "attribute".into(),
                reason: format!(
                    "firmware attribute '{name}' resolves outside attributes directory"
                ),
            });
        }

        let min_value = read_i64(&attr_dir.join("min_value")).unwrap_or(0);
        let max_value = read_i64(&attr_dir.join("max_value")).unwrap_or(0);
        let step = read_i64(&attr_dir.join("scalar_increment")).unwrap_or(0);

        if max_value <= min_value || step <= 0 {
            return Err(LegionError::Unsupported(format!(
                "firmware attribute '{name}' is read-only on this laptop"
            )));
        }

        if value < min_value || value > max_value {
            return Err(LegionError::InvalidValue {
                field: name.to_string(),
                reason: format!("must be between {min_value} and {max_value}"),
            });
        }

        let path = attr_dir.join("current_value");
        let file_meta =
            std::fs::symlink_metadata(&path).map_err(|e| LegionError::from_io(&path, e))?;
        if file_meta.file_type().is_symlink() || !file_meta.is_file() {
            return Err(LegionError::InvalidValue {
                field: name.to_string(),
                reason: "attribute current_value must be a regular file".into(),
            });
        }

        // lenovo-wmi-other requires the custom platform profile before accepting writes.
        let (current_mode, choices) = self.read_power_mode();
        if current_mode != Some(PowerMode::Custom) && choices.contains(&PowerMode::Custom) {
            self.set_power_mode(PowerMode::Custom)?;
        }

        std::fs::write(&path, value.to_string()).map_err(|e| LegionError::from_io(path, e))
    }

    pub fn read_battery_status(&self) -> BatteryStatus {
        let mut status = read_battery_hardware(&self.sysfs);

        let conservation_path = self.conservation_path();
        let rapid_path = self.rapid_charge_path();

        status.supports_conservation = conservation_path.is_some();
        status.supports_rapid_charge = rapid_path.is_some();

        let conservation_on = conservation_path
            .as_ref()
            .and_then(read_bool)
            .unwrap_or(false);
        let rapid_on = rapid_path.as_ref().and_then(read_bool).unwrap_or(false);

        if status.supports_conservation || status.supports_rapid_charge {
            status.mode = Some(if conservation_on {
                BatteryMode::Conservation
            } else if rapid_on {
                BatteryMode::RapidCharge
            } else {
                BatteryMode::Normal
            });
        }

        status
    }

    pub fn set_battery_mode(&self, mode: BatteryMode) -> Result<()> {
        let conservation_path = self.conservation_path();
        let rapid_path = self.rapid_charge_path();

        if conservation_path.is_none() && rapid_path.is_none() {
            return Err(LegionError::Unsupported(
                "no battery charging mode interface detected".into(),
            ));
        }

        match mode {
            BatteryMode::Conservation => {
                if let Some(rapid) = &rapid_path {
                    write_bool_file(rapid, false)?;
                }
                let cons = conservation_path.ok_or_else(|| {
                    LegionError::Unsupported("conservation mode not available".into())
                })?;
                write_bool_file(&cons, true)?;
            }
            BatteryMode::Normal => {
                if let Some(cons) = &conservation_path {
                    write_bool_file(cons, false)?;
                }
                if let Some(rapid) = &rapid_path {
                    write_bool_file(rapid, false)?;
                }
            }
            BatteryMode::RapidCharge => {
                if let Some(cons) = &conservation_path {
                    write_bool_file(cons, false)?;
                }
                let rapid = rapid_path
                    .ok_or_else(|| LegionError::Unsupported("rapid charge not available".into()))?;
                write_bool_file(&rapid, true)?;
            }
        }

        Ok(())
    }

    fn conservation_path(&self) -> Option<PathBuf> {
        if let Some(ideapad) = self.find_ideapad_dir() {
            let p = ideapad.join("conservation_mode");
            if p.exists() {
                return Some(p);
            }
        }
        if let Some(legion) = self.find_legion_platform_dir() {
            let p = legion.join("battery_conservation");
            if p.exists() {
                return Some(p);
            }
        }
        None
    }

    fn rapid_charge_path(&self) -> Option<PathBuf> {
        let legion = self.find_legion_platform_dir()?;
        let p = legion.join("rapidcharge");
        p.exists().then_some(p)
    }

    pub fn read_gpu_mode(&self) -> GpuModeState {
        let Some(legion) = self.find_legion_platform_dir() else {
            return GpuModeState::default();
        };

        let supports_gsync = read_i64(&legion.join("issupportgsync")).unwrap_or(0) > 0;
        let supports_igpu_mode = read_i64(&legion.join("issupportigpumode")).unwrap_or(0) > 0;

        let supported = match (supports_gsync, supports_igpu_mode) {
            (true, true) => vec![
                GpuWorkingMode::Hybrid,
                GpuWorkingMode::HybridIgpuOnly,
                GpuWorkingMode::HybridAuto,
                GpuWorkingMode::DiscreteOnly,
            ],
            (false, true) => vec![
                GpuWorkingMode::Hybrid,
                GpuWorkingMode::HybridIgpuOnly,
                GpuWorkingMode::HybridAuto,
            ],
            (true, false) => vec![GpuWorkingMode::Hybrid, GpuWorkingMode::DiscreteOnly],
            (false, false) => Vec::new(),
        };

        if supported.is_empty() {
            return GpuModeState {
                current: None,
                supported,
                supports_gsync,
                supports_igpu_mode,
            };
        }

        // In legion_laptop, gsync=1 means Hybrid Mode ON, gsync=0 means dGPU-only.
        let is_discrete_only = supports_gsync && read_bool(&legion.join("gsync")) == Some(false);
        let current = if is_discrete_only {
            Some(GpuWorkingMode::DiscreteOnly)
        } else if supports_igpu_mode {
            match read_i64(&legion.join("igpumode")) {
                Some(1) => Some(GpuWorkingMode::HybridIgpuOnly),
                Some(2) => Some(GpuWorkingMode::HybridAuto),
                Some(0) => Some(GpuWorkingMode::Hybrid),
                _ => Some(GpuWorkingMode::Hybrid),
            }
        } else {
            Some(GpuWorkingMode::Hybrid)
        };

        GpuModeState {
            current,
            supported,
            supports_gsync,
            supports_igpu_mode,
        }
    }

    pub fn set_gpu_mode(&self, mode: GpuWorkingMode) -> Result<bool> {
        let state = self.read_gpu_mode();
        if !state.supported.contains(&mode) {
            return Err(LegionError::Unsupported(format!(
                "GPU working mode {} is not supported on this laptop",
                mode.label()
            )));
        }

        let legion = self.find_legion_platform_dir().ok_or_else(|| {
            LegionError::Unsupported("legion_laptop sysfs driver not available".into())
        })?;

        let reboot = mode.requires_reboot(state.current);

        match mode {
            GpuWorkingMode::DiscreteOnly => {
                if state.supports_igpu_mode {
                    write_str_file(&legion.join("igpumode"), "0")?;
                }
                write_bool_file(&legion.join("gsync"), false)?;
            }
            GpuWorkingMode::Hybrid => {
                if state.supports_gsync {
                    write_bool_file(&legion.join("gsync"), true)?;
                }
                if state.supports_igpu_mode {
                    write_str_file(&legion.join("igpumode"), "0")?;
                }
            }
            GpuWorkingMode::HybridIgpuOnly => {
                if state.supports_gsync {
                    write_bool_file(&legion.join("gsync"), true)?;
                }
                write_str_file(&legion.join("igpumode"), "1")?;
            }
            GpuWorkingMode::HybridAuto => {
                if state.supports_gsync {
                    write_bool_file(&legion.join("gsync"), true)?;
                }
                write_str_file(&legion.join("igpumode"), "2")?;
            }
        }

        Ok(reboot)
    }

    fn find_touchpad_inhibit_paths(&self) -> Vec<PathBuf> {
        let mut candidates: Vec<(PathBuf, String, String)> = Vec::new();
        let mut touchpad_phys: HashSet<String> = HashSet::new();

        for dir in self.sysfs.read_dir_entries("/sys/class/input") {
            let Some(entry_name) = dir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !entry_name.starts_with("input") {
                continue;
            }
            let inhibit_path = dir.join("inhibited");
            if !inhibit_path.exists() {
                continue;
            }
            let bustype = read_trimmed_lower(&dir.join("id/bustype")).unwrap_or_default();
            if !is_internal_touchpad_bus(&bustype) {
                continue;
            }
            let name = read_trimmed_lower(&dir.join("name")).unwrap_or_default();
            let phys = read_trimmed(&dir.join("phys")).unwrap_or_default();
            if is_touchpad_name(&name) && !phys.is_empty() {
                touchpad_phys.insert(phys.clone());
            }
            candidates.push((inhibit_path, name, phys));
        }

        candidates
            .into_iter()
            .filter(|(_, name, phys)| {
                is_touchpad_name(name) || (!phys.is_empty() && touchpad_phys.contains(phys))
            })
            .map(|(path, _, _)| path)
            .collect()
    }

    fn find_internal_camera_usb_paths(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();

        for dir in self.sysfs.read_dir_entries("/sys/bus/usb/devices") {
            let Some(dev_name) = dir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if dev_name.starts_with("usb") || dev_name.contains(':') {
                continue;
            }
            let authorized = dir.join("authorized");
            if !authorized.exists() {
                continue;
            }
            if read_trimmed_lower(&dir.join("removable")).as_deref() == Some("removable") {
                continue;
            }

            let has_uvc_interface = has_usb_video_interface(&dir, dev_name);
            let dev_class = read_trimmed_lower(&dir.join("bDeviceClass")).unwrap_or_default();
            let product = read_trimmed_lower(&dir.join("product")).unwrap_or_default();
            let looks_like_camera = matches!(dev_class.as_str(), "ef" | "0e" | "00")
                && (product.contains("camera")
                    || product.contains("webcam")
                    || product.contains("uvc"));

            if has_uvc_interface || looks_like_camera {
                paths.push(authorized);
            }
        }

        paths
    }

    pub fn read_toggles(&self) -> ToggleStates {
        let ideapad = self.find_ideapad_dir();
        let legion = self.find_legion_platform_dir();

        let fw_camera = ideapad
            .as_ref()
            .and_then(|d| read_bool(&d.join("camera_power")));
        let camera_usb_states: Vec<bool> = self
            .find_internal_camera_usb_paths()
            .iter()
            .filter_map(read_bool)
            .collect();
        let os_camera = (!camera_usb_states.is_empty())
            .then(|| camera_usb_states.iter().any(|&authorized| authorized));

        let fw_touchpad = legion.as_ref().and_then(|d| read_bool(&d.join("touchpad")));
        let touchpad_inhibit_states: Vec<bool> = self
            .find_touchpad_inhibit_paths()
            .iter()
            .filter_map(read_bool)
            .collect();
        let os_touchpad = (!touchpad_inhibit_states.is_empty())
            .then(|| !touchpad_inhibit_states.iter().any(|&inhibited| inhibited));

        ToggleStates {
            fn_lock: ideapad.as_ref().and_then(|d| read_bool(&d.join("fn_lock"))),
            camera: os_camera.or(fw_camera),
            usb_always_on: ideapad
                .as_ref()
                .and_then(|d| read_bool(&d.join("usb_charging"))),
            touchpad: os_touchpad.or(fw_touchpad),
            win_key: legion.as_ref().and_then(|d| read_bool(&d.join("winkey"))),
            fan_full_speed: legion
                .as_ref()
                .and_then(|d| read_bool(&d.join("fan_fullspeed"))),
        }
    }

    pub fn set_toggle(&self, kind: ToggleKind, enabled: bool) -> Result<()> {
        match kind {
            ToggleKind::Touchpad => {
                let fw_path = self
                    .find_legion_platform_dir()
                    .map(|d| d.join("touchpad"))
                    .filter(|p| p.exists());
                let inhibit_paths = self.find_touchpad_inhibit_paths();

                if fw_path.is_none() && inhibit_paths.is_empty() {
                    return Err(LegionError::Unsupported(format!(
                        "toggle {} is not available",
                        kind.label()
                    )));
                }

                if let Some(path) = fw_path {
                    write_bool_file(&path, enabled)?;
                }
                for path in inhibit_paths {
                    write_bool_file(&path, !enabled)?;
                }
                Ok(())
            }
            ToggleKind::Camera => {
                let fw_path = self
                    .find_ideapad_dir()
                    .map(|d| d.join("camera_power"))
                    .filter(|p| p.exists());
                let usb_paths = self.find_internal_camera_usb_paths();

                if fw_path.is_none() && usb_paths.is_empty() {
                    return Err(LegionError::Unsupported(format!(
                        "toggle {} is not available",
                        kind.label()
                    )));
                }

                if enabled {
                    if let Some(path) = fw_path {
                        write_bool_file(&path, true)?;
                    }
                    let usb_targets = if usb_paths.is_empty() {
                        self.find_internal_camera_usb_paths()
                    } else {
                        usb_paths
                    };
                    for path in usb_targets {
                        write_bool_file(&path, true)?;
                    }
                } else {
                    for path in usb_paths {
                        write_bool_file(&path, false)?;
                    }
                    if let Some(path) = fw_path {
                        write_bool_file(&path, false)?;
                    }
                }
                Ok(())
            }
            ToggleKind::FanFullSpeed => {
                let target = self
                    .find_legion_platform_dir()
                    .map(|d| d.join("fan_fullspeed"))
                    .filter(|p| p.exists())
                    .ok_or_else(|| {
                        LegionError::Unsupported(format!(
                            "toggle {} is not available",
                            kind.label()
                        ))
                    })?;

                if enabled {
                    let (current_mode, choices) = self.read_power_mode();
                    if current_mode != Some(PowerMode::Custom)
                        && choices.contains(&PowerMode::Custom)
                    {
                        self.set_power_mode(PowerMode::Custom)?;
                    }
                }

                std::fs::write(&target, if enabled { "1" } else { "0" }).map_err(|e| {
                    if e.raw_os_error() == Some(16) {
                        LegionError::Precondition(
                            "Fan Full Speed requires Custom power mode (connect AC power if on battery)".into(),
                        )
                    } else {
                        LegionError::from_io(&target, e)
                    }
                })
            }
            ToggleKind::FnLock | ToggleKind::UsbAlwaysOn | ToggleKind::WinKey => {
                let path = match kind {
                    ToggleKind::FnLock => self
                        .find_ideapad_dir()
                        .map(|d| d.join("fn_lock"))
                        .filter(|p| p.exists()),
                    ToggleKind::UsbAlwaysOn => self
                        .find_ideapad_dir()
                        .map(|d| d.join("usb_charging"))
                        .filter(|p| p.exists()),
                    ToggleKind::WinKey => self
                        .find_legion_platform_dir()
                        .map(|d| d.join("winkey"))
                        .filter(|p| p.exists()),
                    _ => unreachable!(),
                };

                let target = path.ok_or_else(|| {
                    LegionError::Unsupported(format!("toggle {} is not available", kind.label()))
                })?;
                write_bool_file(&target, enabled)
            }
        }
    }

    pub fn read_snapshot(&self) -> HardwareSnapshot {
        let device = self.read_device_info();
        let (power_mode, available_power_modes) = self.read_power_mode();
        let custom_attributes = self.read_custom_attributes();
        let battery = self.read_battery_status();
        let gpu_mode = self.read_gpu_mode();
        let toggles = self.read_toggles();
        let sensors = read_sensors(&self.sysfs, self.enable_nvidia_smi);

        HardwareSnapshot {
            device,
            power_mode,
            available_power_modes,
            custom_attributes,
            battery,
            gpu_mode,
            toggles,
            sensors,
            automation_rules: Vec::new(),
            recent_automation_events: Vec::new(),
            daemon_connected: false,
        }
    }
}

pub fn is_valid_custom_attribute_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn parse_power_choices(raw: &str) -> Vec<PowerMode> {
    let mut modes = Vec::new();
    for token in raw.split_whitespace() {
        if let Some(mode) = PowerMode::from_platform_profile(token)
            && !modes.contains(&mode)
        {
            modes.push(mode);
        }
    }
    modes
}

fn is_internal_touchpad_bus(bustype: &str) -> bool {
    matches!(bustype, "0018" | "0011" | "001d")
}

fn is_touchpad_name(name_lower: &str) -> bool {
    if name_lower.contains("touchpad")
        || name_lower.contains("trackpad")
        || name_lower.contains("glidepoint")
    {
        return true;
    }
    (name_lower.contains("synaptics") || name_lower.contains("elan") || name_lower.contains("alps"))
        && !name_lower.contains("keyboard")
}

fn has_usb_video_interface(dev_dir: &Path, dev_name: &str) -> bool {
    let prefix = format!("{dev_name}:");
    let Ok(entries) = std::fs::read_dir(dev_dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.starts_with(&prefix) {
            continue;
        }
        if read_trimmed_lower(&entry.path().join("bInterfaceClass")).as_deref() == Some("0e") {
            return true;
        }
    }
    false
}

fn read_trimmed(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_trimmed_lower(path: &Path) -> Option<String> {
    read_trimmed(path).map(|s| s.to_ascii_lowercase())
}

fn read_i64(path: &PathBuf) -> Option<i64> {
    std::fs::read_to_string(path)
        .ok()?
        .trim()
        .parse::<i64>()
        .ok()
}

fn read_bool(path: &PathBuf) -> Option<bool> {
    match std::fs::read_to_string(path).ok()?.trim() {
        "1" | "Y" | "y" | "true" | "on" => Some(true),
        "0" | "N" | "n" | "false" | "off" => Some(false),
        _ => None,
    }
}

fn write_str_file(path: &PathBuf, value: &str) -> Result<()> {
    std::fs::write(path, value).map_err(|e| LegionError::from_io(path, e))
}

fn write_bool_file(path: &PathBuf, value: bool) -> Result<()> {
    write_str_file(path, if value { "1" } else { "0" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn write(root: &TempDir, rel: &str, content: &str) {
        let p = root.path().join(rel.trim_start_matches('/'));
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, content).unwrap();
    }

    fn build_mock_loq() -> (TempDir, LegionBackend) {
        let dir = TempDir::new().unwrap();
        write(&dir, "/sys/class/dmi/id/sys_vendor", "LENOVO\n");
        write(&dir, "/sys/class/dmi/id/product_name", "83S0\n");
        write(&dir, "/sys/class/dmi/id/product_family", "LOQ 15ARP10E\n");
        write(&dir, "/sys/class/dmi/id/bios_version", "SUCN18WW\n");
        write(&dir, "/proc/sys/kernel/osrelease", "7.2.15-generic\n");

        write(
            &dir,
            "/sys/class/platform-profile/platform-profile-0/name",
            "lenovo-wmi-gamezone\n",
        );
        write(
            &dir,
            "/sys/class/platform-profile/platform-profile-0/profile",
            "balanced\n",
        );
        write(
            &dir,
            "/sys/class/platform-profile/platform-profile-0/choices",
            "low-power balanced performance max-power custom\n",
        );
        write(&dir, "/sys/firmware/acpi/platform_profile", "balanced\n");
        write(
            &dir,
            "/sys/firmware/acpi/platform_profile_choices",
            "low-power balanced performance max-power custom\n",
        );

        let attr_base = "/sys/class/firmware-attributes/lenovo-wmi-other-0/attributes/ppt_pl1_spl";
        write(
            &dir,
            &format!("{attr_base}/display_name"),
            "CPU Sustained Power Limit\n",
        );
        write(&dir, &format!("{attr_base}/current_value"), "45\n");
        write(&dir, &format!("{attr_base}/default_value"), "45\n");
        write(&dir, &format!("{attr_base}/min_value"), "20\n");
        write(&dir, &format!("{attr_base}/max_value"), "59\n");
        write(&dir, &format!("{attr_base}/scalar_increment"), "1\n");

        let ro_base = "/sys/class/firmware-attributes/lenovo-wmi-other-0/attributes/gpu_nv_ctgp";
        write(&dir, &format!("{ro_base}/display_name"), "GPU cTGP\n");
        write(&dir, &format!("{ro_base}/current_value"), "55\n");
        write(&dir, &format!("{ro_base}/min_value"), "0\n");
        write(&dir, &format!("{ro_base}/max_value"), "0\n");
        write(&dir, &format!("{ro_base}/scalar_increment"), "0\n");

        let ideapad = "/sys/bus/platform/drivers/ideapad_acpi/VPC2004:00";
        write(&dir, &format!("{ideapad}/conservation_mode"), "0\n");
        write(&dir, &format!("{ideapad}/fn_lock"), "0\n");
        write(&dir, &format!("{ideapad}/camera_power"), "1\n");
        write(&dir, &format!("{ideapad}/usb_charging"), "1\n");

        let legion = "/sys/bus/platform/drivers/legion/legion";
        write(&dir, &format!("{legion}/rapidcharge"), "0\n");
        write(&dir, &format!("{legion}/fan_fullspeed"), "0\n");
        write(&dir, &format!("{legion}/touchpad"), "1\n");
        write(&dir, &format!("{legion}/winkey"), "1\n");
        write(&dir, &format!("{legion}/gsync"), "1\n");
        write(&dir, &format!("{legion}/issupportgsync"), "0\n");
        write(&dir, &format!("{legion}/igpumode"), "0\n");
        write(&dir, &format!("{legion}/issupportigpumode"), "3\n");

        write(&dir, "/sys/class/power_supply/ADP0/type", "Mains\n");
        write(&dir, "/sys/class/power_supply/ADP0/online", "1\n");
        write(&dir, "/sys/class/power_supply/BAT0/type", "Battery\n");
        write(
            &dir,
            "/sys/class/power_supply/BAT0/status",
            "Not charging\n",
        );
        write(&dir, "/sys/class/power_supply/BAT0/capacity", "98\n");
        write(
            &dir,
            "/sys/class/power_supply/BAT0/energy_full",
            "58880000\n",
        );
        write(
            &dir,
            "/sys/class/power_supply/BAT0/energy_full_design",
            "57500000\n",
        );

        write(&dir, "/sys/class/hwmon/hwmon7/name", "k10temp\n");
        write(&dir, "/sys/class/hwmon/hwmon7/temp1_input", "65000\n");
        write(&dir, "/sys/class/hwmon/hwmon8/name", "lenovo_wmi_other\n");
        write(&dir, "/sys/class/hwmon/hwmon8/fan1_input", "2900\n");
        write(&dir, "/sys/class/hwmon/hwmon8/fan1_max", "5200\n");
        write(&dir, "/sys/class/hwmon/hwmon8/fan2_input", "2800\n");
        write(&dir, "/sys/class/hwmon/hwmon8/fan2_max", "5200\n");

        let backend = LegionBackend::new(Sysfs::new(dir.path()), false);
        (dir, backend)
    }

    #[test]
    fn reads_complete_snapshot_and_driver_capabilities() {
        let (_dir, backend) = build_mock_loq();
        let snap = backend.read_snapshot();
        assert_eq!(snap.device.product_family, "LOQ 15ARP10E");
        assert!(snap.device.drivers.lenovo_wmi_gamezone);
        assert!(snap.device.drivers.lenovo_wmi_other);
        assert!(snap.device.drivers.ideapad_acpi);
        assert!(snap.device.drivers.legion_laptop);
        assert_eq!(snap.power_mode, Some(PowerMode::Balanced));
        assert_eq!(snap.available_power_modes.len(), 5);
        assert_eq!(snap.battery.mode, Some(BatteryMode::Normal));
        assert_eq!(snap.gpu_mode.current, Some(GpuWorkingMode::Hybrid));
        assert_eq!(snap.gpu_mode.supported.len(), 3);
        assert_eq!(snap.sensors.cpu_temp_c, Some(65.0));
        assert_eq!(snap.sensors.fan1_rpm, Some(2900));
        assert_eq!(snap.custom_attributes.len(), 2);
        let pl1 = snap
            .custom_attributes
            .iter()
            .find(|a| a.name == "ppt_pl1_spl")
            .unwrap();
        assert!(pl1.writable);
        let ctgp = snap
            .custom_attributes
            .iter()
            .find(|a| a.name == "gpu_nv_ctgp")
            .unwrap();
        assert!(!ctgp.writable);
    }

    #[test]
    fn battery_modes_are_mutually_exclusive() {
        let (_dir, backend) = build_mock_loq();
        backend.set_battery_mode(BatteryMode::Conservation).unwrap();
        assert_eq!(
            backend.read_battery_status().mode,
            Some(BatteryMode::Conservation)
        );
        backend.set_battery_mode(BatteryMode::RapidCharge).unwrap();
        assert_eq!(
            backend.read_battery_status().mode,
            Some(BatteryMode::RapidCharge)
        );
        backend.set_battery_mode(BatteryMode::Normal).unwrap();
        assert_eq!(
            backend.read_battery_status().mode,
            Some(BatteryMode::Normal)
        );
    }

    #[test]
    fn writing_custom_attribute_switches_profile_to_custom_and_checks_bounds() {
        let (_dir, backend) = build_mock_loq();
        assert!(backend.set_custom_attribute("ppt_pl1_spl", 99).is_err());
        assert!(backend.set_custom_attribute("gpu_nv_ctgp", 60).is_err());

        backend.set_custom_attribute("ppt_pl1_spl", 50).unwrap();
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/class/platform-profile/platform-profile-0/profile")
                .unwrap(),
            "custom"
        );
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/firmware/acpi/platform_profile")
                .unwrap(),
            "balanced"
        );
        let pl1 = backend
            .read_custom_attributes()
            .into_iter()
            .find(|a| a.name == "ppt_pl1_spl")
            .unwrap();
        assert_eq!(pl1.current_value, 50);
    }

    #[test]
    fn power_mode_prefers_gamezone_then_legion_then_legacy_sysfs() {
        let dir = TempDir::new().unwrap();
        write(
            &dir,
            "/sys/class/platform-profile/platform-profile-0/name",
            "lenovo-legion\n",
        );
        write(
            &dir,
            "/sys/class/platform-profile/platform-profile-0/profile",
            "balanced\n",
        );
        write(
            &dir,
            "/sys/class/platform-profile/platform-profile-0/choices",
            "low-power balanced performance custom\n",
        );
        write(&dir, "/sys/firmware/acpi/platform_profile", "balanced\n");
        write(
            &dir,
            "/sys/firmware/acpi/platform_profile_choices",
            "low-power balanced performance custom\n",
        );

        let backend = LegionBackend::new(Sysfs::new(dir.path()), false);
        backend.set_power_mode(PowerMode::Custom).unwrap();
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/class/platform-profile/platform-profile-0/profile")
                .unwrap(),
            "custom"
        );
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/firmware/acpi/platform_profile")
                .unwrap(),
            "balanced"
        );

        let legacy_dir = TempDir::new().unwrap();
        write(
            &legacy_dir,
            "/sys/firmware/acpi/platform_profile",
            "balanced\n",
        );
        write(
            &legacy_dir,
            "/sys/firmware/acpi/platform_profile_choices",
            "low-power balanced performance\n",
        );
        let legacy_backend = LegionBackend::new(Sysfs::new(legacy_dir.path()), false);
        legacy_backend
            .set_power_mode(PowerMode::Performance)
            .unwrap();
        assert_eq!(
            legacy_backend
                .sysfs()
                .read_string("/sys/firmware/acpi/platform_profile")
                .unwrap(),
            "performance"
        );
    }

    #[test]
    fn gpu_mode_updates_igpumode_and_blocks_unsupported_discrete_only() {
        let (_dir, backend) = build_mock_loq();
        assert!(backend.set_gpu_mode(GpuWorkingMode::DiscreteOnly).is_err());

        let reboot = backend.set_gpu_mode(GpuWorkingMode::HybridAuto).unwrap();
        assert!(!reboot);
        assert_eq!(
            backend.read_gpu_mode().current,
            Some(GpuWorkingMode::HybridAuto)
        );
    }

    #[test]
    fn toggles_read_and_write_across_ideapad_and_legion() {
        let (_dir, backend) = build_mock_loq();
        backend.set_toggle(ToggleKind::FnLock, true).unwrap();
        backend.set_toggle(ToggleKind::WinKey, false).unwrap();
        backend.set_toggle(ToggleKind::FanFullSpeed, true).unwrap();

        let toggles = backend.read_toggles();
        assert_eq!(toggles.fn_lock, Some(true));
        assert_eq!(toggles.win_key, Some(false));
        assert_eq!(toggles.fan_full_speed, Some(true));
        assert_eq!(backend.read_power_mode().0, Some(PowerMode::Custom));
    }

    #[test]
    fn touchpad_toggle_inhibits_internal_touchpad_and_ignores_usb_mouse() {
        let (dir, backend) = build_mock_loq();
        // Internal I2C-HID touchpad + sibling mouse collection sharing phys
        write(
            &dir,
            "/sys/class/input/input16/name",
            "SYNA2BA6:00 06CB:CE2D Mouse\n",
        );
        write(&dir, "/sys/class/input/input16/phys", "i2c-SYNA2BA6:00\n");
        write(&dir, "/sys/class/input/input16/id/bustype", "0018\n");
        write(&dir, "/sys/class/input/input16/inhibited", "0\n");

        write(
            &dir,
            "/sys/class/input/input17/name",
            "SYNA2BA6:00 06CB:CE2D Touchpad\n",
        );
        write(&dir, "/sys/class/input/input17/phys", "i2c-SYNA2BA6:00\n");
        write(&dir, "/sys/class/input/input17/id/bustype", "0018\n");
        write(&dir, "/sys/class/input/input17/inhibited", "0\n");

        // External USB mouse must never be touched
        write(&dir, "/sys/class/input/input3/name", "USB OPTICAL MOUSE\n");
        write(
            &dir,
            "/sys/class/input/input3/phys",
            "usb-0000:05:00.4-1/input0\n",
        );
        write(&dir, "/sys/class/input/input3/id/bustype", "0003\n");
        write(&dir, "/sys/class/input/input3/inhibited", "0\n");

        assert_eq!(backend.read_toggles().touchpad, Some(true));

        backend.set_toggle(ToggleKind::Touchpad, false).unwrap();
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/class/input/input16/inhibited")
                .unwrap(),
            "1"
        );
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/class/input/input17/inhibited")
                .unwrap(),
            "1"
        );
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/class/input/input3/inhibited")
                .unwrap(),
            "0"
        );
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/bus/platform/drivers/legion/legion/touchpad")
                .unwrap(),
            "0"
        );
        assert_eq!(backend.read_toggles().touchpad, Some(false));

        backend.set_toggle(ToggleKind::Touchpad, true).unwrap();
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/class/input/input16/inhibited")
                .unwrap(),
            "0"
        );
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/class/input/input17/inhibited")
                .unwrap(),
            "0"
        );
        assert_eq!(backend.read_toggles().touchpad, Some(true));
    }

    #[test]
    fn camera_toggle_deauthorizes_internal_usb_webcam_and_reauthorizes_without_interfaces() {
        let (dir, backend) = build_mock_loq();
        // Integrated fixed USB camera
        write(
            &dir,
            "/sys/bus/usb/devices/1-3/product",
            "Integrated Camera\n",
        );
        write(&dir, "/sys/bus/usb/devices/1-3/bDeviceClass", "ef\n");
        write(&dir, "/sys/bus/usb/devices/1-3/removable", "fixed\n");
        write(&dir, "/sys/bus/usb/devices/1-3/authorized", "1\n");
        write(
            &dir,
            "/sys/bus/usb/devices/1-3/1-3:1.0/bInterfaceClass",
            "0e\n",
        );

        // Fixed Bluetooth radio must not match
        write(
            &dir,
            "/sys/bus/usb/devices/3-3/product",
            "Bluetooth Radio\n",
        );
        write(&dir, "/sys/bus/usb/devices/3-3/bDeviceClass", "e0\n");
        write(&dir, "/sys/bus/usb/devices/3-3/removable", "fixed\n");
        write(&dir, "/sys/bus/usb/devices/3-3/authorized", "1\n");
        write(
            &dir,
            "/sys/bus/usb/devices/3-3/3-3:1.0/bInterfaceClass",
            "e0\n",
        );

        // External removable USB webcam must not match
        write(
            &dir,
            "/sys/bus/usb/devices/3-4/product",
            "External USB Camera\n",
        );
        write(&dir, "/sys/bus/usb/devices/3-4/bDeviceClass", "ef\n");
        write(&dir, "/sys/bus/usb/devices/3-4/removable", "removable\n");
        write(&dir, "/sys/bus/usb/devices/3-4/authorized", "1\n");
        write(
            &dir,
            "/sys/bus/usb/devices/3-4/3-4:1.0/bInterfaceClass",
            "0e\n",
        );

        assert_eq!(backend.read_toggles().camera, Some(true));

        backend.set_toggle(ToggleKind::Camera, false).unwrap();
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/bus/usb/devices/1-3/authorized")
                .unwrap(),
            "0"
        );
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/bus/usb/devices/3-3/authorized")
                .unwrap(),
            "1"
        );
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/bus/usb/devices/3-4/authorized")
                .unwrap(),
            "1"
        );
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/bus/platform/drivers/ideapad_acpi/VPC2004:00/camera_power")
                .unwrap(),
            "0"
        );

        // Simulate kernel removing USB interface dirs after authorized=0
        fs::remove_dir_all(dir.path().join("sys/bus/usb/devices/1-3/1-3:1.0")).unwrap();
        assert_eq!(backend.read_toggles().camera, Some(false));

        backend.set_toggle(ToggleKind::Camera, true).unwrap();
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/bus/usb/devices/1-3/authorized")
                .unwrap(),
            "1"
        );
        assert_eq!(
            backend
                .sysfs()
                .read_string("/sys/bus/platform/drivers/ideapad_acpi/VPC2004:00/camera_power")
                .unwrap(),
            "1"
        );
        assert_eq!(backend.read_toggles().camera, Some(true));
    }

    #[test]
    fn custom_attribute_rejects_path_traversal_and_symlinks() {
        let (dir, backend) = build_mock_loq();
        let outside = dir.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("min_value"), "1\n").unwrap();
        fs::write(outside.join("max_value"), "100\n").unwrap();
        fs::write(outside.join("scalar_increment"), "1\n").unwrap();
        fs::write(outside.join("current_value"), "10\n").unwrap();

        for bad in [
            "",
            ".",
            "..",
            "../outside",
            "../../../../outside",
            "/etc/passwd",
            "a/b",
        ] {
            assert!(
                matches!(
                    backend.set_custom_attribute(bad, 42),
                    Err(LegionError::InvalidValue { .. })
                ),
                "expected InvalidValue for '{bad}'"
            );
        }

        // Symlinked current_value inside a valid attribute directory must also be rejected.
        let target = outside.join("victim");
        fs::write(&target, "unchanged\n").unwrap();
        let sym_dir = dir
            .path()
            .join("sys/class/firmware-attributes/lenovo-wmi-other-0/attributes/sym_attr");
        fs::create_dir_all(&sym_dir).unwrap();
        fs::write(sym_dir.join("min_value"), "1\n").unwrap();
        fs::write(sym_dir.join("max_value"), "100\n").unwrap();
        fs::write(sym_dir.join("scalar_increment"), "1\n").unwrap();
        std::os::unix::fs::symlink(&target, sym_dir.join("current_value")).unwrap();

        assert!(backend.set_custom_attribute("sym_attr", 50).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "unchanged\n");
    }
}
