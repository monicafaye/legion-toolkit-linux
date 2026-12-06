use legion_core::HardwareSnapshot;
use std::collections::VecDeque;

pub const HISTORY_CAPACITY: usize = 60;

#[derive(Debug, Clone, Default)]
pub struct TelemetryHistory {
    pub cpu_temp: VecDeque<f32>,
    pub gpu_temp: VecDeque<f32>,
    pub fan1_rpm: VecDeque<f32>,
    pub fan2_rpm: VecDeque<f32>,
    pub apu_watts: VecDeque<f32>,
    pub battery_watts: VecDeque<f32>,
}

impl TelemetryHistory {
    pub fn record(&mut self, snapshot: &HardwareSnapshot) {
        let sensors = &snapshot.sensors;
        if let Some(cpu) = sensors.cpu_temp_c {
            push_capped(&mut self.cpu_temp, cpu);
        }
        let gpu_temp = sensors
            .dgpu
            .as_ref()
            .and_then(|g| g.temp_c)
            .or(sensors.gpu_temp_c);
        if let Some(gpu) = gpu_temp {
            push_capped(&mut self.gpu_temp, gpu);
        }
        if let Some(rpm) = sensors.fan1_rpm {
            push_capped(&mut self.fan1_rpm, rpm as f32);
        }
        if let Some(rpm) = sensors.fan2_rpm {
            push_capped(&mut self.fan2_rpm, rpm as f32);
        }
        if let Some(watts) = sensors.apu_power_watts {
            push_capped(&mut self.apu_watts, watts);
        }
        if let Some(watts) = snapshot.battery.power_watts {
            push_capped(&mut self.battery_watts, watts);
        }
    }

    pub fn cpu_samples(&self) -> Vec<f32> {
        self.cpu_temp.iter().copied().collect()
    }

    pub fn gpu_samples(&self) -> Vec<f32> {
        self.gpu_temp.iter().copied().collect()
    }

    pub fn fan1_samples(&self) -> Vec<f32> {
        self.fan1_rpm.iter().copied().collect()
    }

    pub fn fan2_samples(&self) -> Vec<f32> {
        self.fan2_rpm.iter().copied().collect()
    }
}

fn push_capped(buf: &mut VecDeque<f32>, value: f32) {
    if buf.len() >= HISTORY_CAPACITY {
        buf.pop_front();
    }
    buf.push_back(value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_history_caps_at_60_samples() {
        let mut history = TelemetryHistory::default();
        for i in 0..80 {
            let mut snap = HardwareSnapshot::default();
            snap.sensors.cpu_temp_c = Some(40.0 + i as f32);
            snap.sensors.fan1_rpm = Some(1500 + i * 10);
            history.record(&snap);
        }
        assert_eq!(history.cpu_temp.len(), HISTORY_CAPACITY);
        assert_eq!(history.cpu_temp.front().copied(), Some(60.0));
        assert_eq!(history.cpu_temp.back().copied(), Some(119.0));
        assert_eq!(history.fan1_rpm.len(), HISTORY_CAPACITY);
    }
}
