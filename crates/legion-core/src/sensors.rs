use crate::model::{BatteryStatus, DgpuTelemetry, SensorSnapshot};
use crate::sysfs::Sysfs;
use std::path::PathBuf;
use std::process::Command;

pub fn read_sensors(sysfs: &Sysfs, query_nvidia: bool) -> SensorSnapshot {
    let mut snapshot = SensorSnapshot::default();

    let hwmon_dirs = sysfs.read_dir_entries("/sys/class/hwmon");
    let mut k10_temp: Option<f32> = None;
    let mut legion_cpu_temp: Option<f32> = None;
    let mut legion_gpu_temp: Option<f32> = None;
    let mut wmi_fans: (Option<u32>, Option<u32>, Option<u32>, Option<u32>) =
        (None, None, None, None);
    let mut legion_fans: (Option<u32>, Option<u32>, Option<u32>, Option<u32>) =
        (None, None, None, None);

    for dir in hwmon_dirs {
        let name = read_file_trimmed(&dir.join("name")).unwrap_or_default();
        match name.as_str() {
            "lenovo_wmi_other" => {
                wmi_fans.0 = read_u32(&dir.join("fan1_input"));
                wmi_fans.1 = read_u32(&dir.join("fan1_max"));
                wmi_fans.2 = read_u32(&dir.join("fan2_input"));
                wmi_fans.3 = read_u32(&dir.join("fan2_max"));
            }
            "legion_hwmon" => {
                legion_fans.0 = read_u32(&dir.join("fan1_input"));
                legion_fans.1 = read_u32(&dir.join("fan1_max"));
                legion_fans.2 = read_u32(&dir.join("fan2_input"));
                legion_fans.3 = read_u32(&dir.join("fan2_max"));
                legion_cpu_temp = read_milli(&dir.join("temp1_input"));
                legion_gpu_temp = read_milli(&dir.join("temp2_input"));
            }
            "k10temp" | "coretemp" | "zenpower" => {
                if k10_temp.is_none() {
                    k10_temp = read_milli(&dir.join("temp1_input"));
                }
            }
            "amdgpu" => {
                snapshot.igpu_temp_c = read_milli(&dir.join("temp1_input"));
                snapshot.apu_power_watts = read_micro(&dir.join("power1_input"))
                    .or_else(|| read_micro(&dir.join("power1_average")));
            }
            _ => {}
        }
    }

    snapshot.cpu_temp_c = k10_temp.or(legion_cpu_temp);
    snapshot.gpu_temp_c = legion_gpu_temp;
    snapshot.fan1_rpm = wmi_fans.0.or(legion_fans.0);
    snapshot.fan1_max_rpm = wmi_fans.1.or(legion_fans.1);
    snapshot.fan2_rpm = wmi_fans.2.or(legion_fans.2);
    snapshot.fan2_max_rpm = wmi_fans.3.or(legion_fans.3);

    if query_nvidia && let Some(dgpu) = query_nvidia_smi() {
        if snapshot.gpu_temp_c.is_none() {
            snapshot.gpu_temp_c = dgpu.temp_c;
        }
        snapshot.dgpu = Some(dgpu);
    }

    snapshot
}

pub fn read_battery_hardware(sysfs: &Sysfs) -> BatteryStatus {
    let mut status = BatteryStatus::default();
    let supplies = sysfs.read_dir_entries("/sys/class/power_supply");

    let mut bat_dir: Option<PathBuf> = None;
    for dir in supplies {
        let supply_type = read_file_trimmed(&dir.join("type")).unwrap_or_default();
        match supply_type.as_str() {
            "Mains" => {
                if read_u32(&dir.join("online")) == Some(1) {
                    status.ac_online = true;
                }
            }
            "Battery" if bat_dir.is_none() => {
                bat_dir = Some(dir);
            }
            _ => {}
        }
    }

    if let Some(bat) = bat_dir {
        status.present = true;
        status.status = read_file_trimmed(&bat.join("status")).unwrap_or_else(|| "Unknown".into());
        status.capacity_pct = read_u32(&bat.join("capacity")).map(|v| v.min(100) as u8);
        status.cycle_count = read_u32(&bat.join("cycle_count"));
        status.power_watts = read_micro(&bat.join("power_now"));
        status.voltage_volts = read_micro(&bat.join("voltage_now"));
        status.energy_wh = read_micro(&bat.join("energy_now"));
        status.energy_full_wh = read_micro(&bat.join("energy_full"));
        status.energy_design_wh = read_micro(&bat.join("energy_full_design"));
        if let (Some(full), Some(design)) = (status.energy_full_wh, status.energy_design_wh)
            && design > 0.0
        {
            status.health_pct = Some((full / design) * 100.0);
        }
        status.manufacturer = read_file_trimmed(&bat.join("manufacturer"));
        status.model_name = read_file_trimmed(&bat.join("model_name"));
    }

    status
}

fn nvidia_smi_binary() -> &'static str {
    for candidate in ["/usr/bin/nvidia-smi", "/usr/local/bin/nvidia-smi"] {
        if std::path::Path::new(candidate).is_file() {
            return candidate;
        }
    }
    "nvidia-smi"
}

pub fn has_nvidia_smi() -> bool {
    Command::new(nvidia_smi_binary())
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn query_nvidia_smi() -> Option<DgpuTelemetry> {
    let output = Command::new(nvidia_smi_binary())
        .args([
            "--query-gpu=name,temperature.gpu,utilization.gpu,memory.used,memory.total,power.draw,pstate,clocks.gr,clocks.mem",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next()?.trim();
    if line.is_empty() {
        return None;
    }
    parse_nvidia_smi_csv(line)
}

pub fn parse_nvidia_smi_csv(line: &str) -> Option<DgpuTelemetry> {
    let cols: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    if cols.len() < 9 {
        return None;
    }
    Some(DgpuTelemetry {
        name: cols[0].to_string(),
        temp_c: parse_opt_f32(cols[1]),
        utilization_pct: parse_opt_u32(cols[2]).map(|v| v.min(100) as u8),
        vram_used_mib: parse_opt_u32(cols[3]),
        vram_total_mib: parse_opt_u32(cols[4]),
        power_watts: parse_opt_f32(cols[5]),
        pstate: clean_nvidia_str(cols[6]),
        graphics_clock_mhz: parse_opt_u32(cols[7]),
        memory_clock_mhz: parse_opt_u32(cols[8]),
    })
}

fn clean_nvidia_str(s: &str) -> Option<String> {
    if s.is_empty() || s.contains("N/A") || s.contains("Not Supported") {
        None
    } else {
        Some(s.to_string())
    }
}

fn parse_opt_f32(s: &str) -> Option<f32> {
    clean_nvidia_str(s)?.parse::<f32>().ok()
}

fn parse_opt_u32(s: &str) -> Option<u32> {
    clean_nvidia_str(s)?.parse::<u32>().ok()
}

fn read_file_trimmed(path: &PathBuf) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_u32(path: &PathBuf) -> Option<u32> {
    read_file_trimmed(path)?.parse::<u32>().ok()
}

fn read_milli(path: &PathBuf) -> Option<f32> {
    let raw = read_file_trimmed(path)?.parse::<f32>().ok()?;
    Some(raw / 1_000.0)
}

fn read_micro(path: &PathBuf) -> Option<f32> {
    let raw = read_file_trimmed(path)?.parse::<f32>().ok()?;
    Some(raw / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nvidia_smi_csv_line() {
        let line = "NVIDIA GeForce RTX 3050 6GB Laptop GPU, 57, 12, 122, 6144, 7.72, P8, 210, 405";
        let dgpu = parse_nvidia_smi_csv(line).unwrap();
        assert_eq!(dgpu.name, "NVIDIA GeForce RTX 3050 6GB Laptop GPU");
        assert_eq!(dgpu.temp_c, Some(57.0));
        assert_eq!(dgpu.utilization_pct, Some(12));
        assert_eq!(dgpu.vram_used_mib, Some(122));
        assert_eq!(dgpu.vram_total_mib, Some(6144));
        assert_eq!(dgpu.power_watts, Some(7.72));
        assert_eq!(dgpu.pstate.as_deref(), Some("P8"));
        assert_eq!(dgpu.graphics_clock_mhz, Some(210));
        assert_eq!(dgpu.memory_clock_mhz, Some(405));
    }

    #[test]
    fn handles_nvidia_na_fields() {
        let line = "NVIDIA GeForce RTX 3050, 52, [N/A], 10, 6144, [Not Supported], P8, 210, 405";
        let dgpu = parse_nvidia_smi_csv(line).unwrap();
        assert_eq!(dgpu.utilization_pct, None);
        assert_eq!(dgpu.power_watts, None);
    }
}
