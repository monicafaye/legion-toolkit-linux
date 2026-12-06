use legion_core::automation::{default_config_path, load_config, save_config};
use legion_core::ipc::{MAX_IPC_RESPONSE_BYTES, default_socket_path};
use legion_core::{HardwareSnapshot, IpcRequest, IpcResponse, LegionBackend};
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

const IPC_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct ActionOutcome {
    pub message: String,
    pub requires_reboot: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AsyncToolkitClient {
    socket_path: Option<PathBuf>,
    backend: LegionBackend,
}

impl AsyncToolkitClient {
    pub fn resolved_socket_path(&self) -> PathBuf {
        self.socket_path.clone().unwrap_or_else(default_socket_path)
    }

    async fn send_ipc(&self, request: &IpcRequest) -> Result<IpcResponse, String> {
        let socket_path = self.resolved_socket_path();
        let fut = async move {
            let stream = UnixStream::connect(&socket_path).await.map_err(|e| {
                format!(
                    "could not connect to legiond at {}: {e}",
                    socket_path.display()
                )
            })?;
            let (read_half, mut write_half) = stream.into_split();

            let mut payload =
                serde_json::to_string(request).map_err(|e| format!("encode error: {e}"))?;
            payload.push('\n');
            write_half
                .write_all(payload.as_bytes())
                .await
                .map_err(|e| format!("write error: {e}"))?;
            write_half
                .flush()
                .await
                .map_err(|e| format!("flush error: {e}"))?;

            let mut reader = BufReader::new(read_half).take((MAX_IPC_RESPONSE_BYTES + 1) as u64);
            let mut line = String::new();
            let bytes_read = reader
                .read_line(&mut line)
                .await
                .map_err(|e| format!("read error: {e}"))?;
            if bytes_read > MAX_IPC_RESPONSE_BYTES {
                return Err("response from legiond exceeded size limit".into());
            }
            if line.trim().is_empty() {
                return Err("empty response from legiond".into());
            }
            serde_json::from_str(&line).map_err(|e| format!("decode error: {e}"))
        };

        tokio::time::timeout(IPC_TIMEOUT, fut)
            .await
            .map_err(|_| "legiond request timed out".to_string())?
    }

    pub async fn fetch_snapshot(&self) -> HardwareSnapshot {
        if let Ok(IpcResponse::Snapshot { snapshot }) =
            self.send_ipc(&IpcRequest::GetSnapshot).await
        {
            return *snapshot;
        }

        let backend = self.backend.clone();
        tokio::task::spawn_blocking(move || {
            let mut snap = backend.read_snapshot();
            if let Ok(cfg) = load_config(&default_config_path()) {
                snap.automation_rules = cfg.rules;
            }
            snap.daemon_connected = false;
            snap
        })
        .await
        .unwrap_or_default()
    }

    pub async fn execute(&self, request: IpcRequest) -> Result<ActionOutcome, String> {
        match self.send_ipc(&request).await {
            Ok(IpcResponse::ActionOk {
                message,
                requires_reboot,
            }) => Ok(ActionOutcome {
                message,
                requires_reboot,
            }),
            Ok(IpcResponse::AutomationRules { .. }) => Ok(ActionOutcome {
                message: "Automation rules saved".into(),
                requires_reboot: false,
            }),
            Ok(IpcResponse::Error { message }) => Err(message),
            Ok(_) => Ok(ActionOutcome {
                message: "Done".into(),
                requires_reboot: false,
            }),
            Err(_) => {
                let backend = self.backend.clone();
                tokio::task::spawn_blocking(move || execute_direct_fallback(&backend, request))
                    .await
                    .map_err(|e| format!("worker failed: {e}"))?
            }
        }
    }

    pub async fn apply_custom_attributes(
        &self,
        changes: Vec<(String, i64)>,
    ) -> Result<ActionOutcome, String> {
        if changes.is_empty() {
            return Ok(ActionOutcome {
                message: "No custom limit changes to apply".into(),
                requires_reboot: false,
            });
        }

        let count = changes.len();
        for (name, value) in changes {
            self.execute(IpcRequest::SetCustomAttribute { name, value })
                .await?;
        }

        let label = if count == 1 {
            "Applied 1 custom mode limit".into()
        } else {
            format!("Applied {count} custom mode limits")
        };
        Ok(ActionOutcome {
            message: label,
            requires_reboot: false,
        })
    }
}

fn execute_direct_fallback(
    backend: &LegionBackend,
    request: IpcRequest,
) -> Result<ActionOutcome, String> {
    match request {
        IpcRequest::SetPowerMode { mode } => backend
            .set_power_mode(mode)
            .map(|_| ActionOutcome {
                message: format!("Power mode set to {}", mode.label()),
                requires_reboot: false,
            })
            .map_err(|e| e.to_string()),
        IpcRequest::SetCustomAttribute { name, value } => backend
            .set_custom_attribute(&name, value)
            .map(|_| ActionOutcome {
                message: format!("Set {name} to {value}"),
                requires_reboot: false,
            })
            .map_err(|e| e.to_string()),
        IpcRequest::SetBatteryMode { mode } => backend
            .set_battery_mode(mode)
            .map(|_| ActionOutcome {
                message: format!("Battery mode set to {}", mode.label()),
                requires_reboot: false,
            })
            .map_err(|e| e.to_string()),
        IpcRequest::SetGpuMode { mode } => backend
            .set_gpu_mode(mode)
            .map(|requires_reboot| ActionOutcome {
                message: if requires_reboot {
                    format!("GPU mode set to {} (reboot required)", mode.label())
                } else {
                    format!("GPU mode set to {}", mode.label())
                },
                requires_reboot,
            })
            .map_err(|e| e.to_string()),
        IpcRequest::SetToggle { kind, enabled } => backend
            .set_toggle(kind, enabled)
            .map(|_| ActionOutcome {
                message: format!(
                    "{} {}",
                    kind.label(),
                    if enabled { "enabled" } else { "disabled" }
                ),
                requires_reboot: false,
            })
            .map_err(|e| e.to_string()),
        IpcRequest::SetAutomationRuleEnabled { id, enabled } => {
            let path = default_config_path();
            let mut cfg = load_config(&path).map_err(|e| e.to_string())?;
            let Some(rule) = cfg.rules.iter_mut().find(|r| r.id == id) else {
                return Err(format!("Rule '{id}' not found"));
            };
            rule.enabled = enabled;
            let name = rule.name.clone();
            save_config(&path, &cfg).map_err(|e| e.to_string())?;
            Ok(ActionOutcome {
                message: format!(
                    "Rule '{name}' {} (start legiond to run triggers automatically)",
                    if enabled { "enabled" } else { "disabled" }
                ),
                requires_reboot: false,
            })
        }
        IpcRequest::UpsertAutomationRule { rule } => {
            let path = default_config_path();
            let mut cfg = load_config(&path).map_err(|e| e.to_string())?;
            if let Some(existing) = cfg.rules.iter_mut().find(|r| r.id == rule.id) {
                *existing = rule;
            } else {
                cfg.rules.push(rule);
            }
            save_config(&path, &cfg).map_err(|e| e.to_string())?;
            Ok(ActionOutcome {
                message: "Saved rule to local config".into(),
                requires_reboot: false,
            })
        }
        IpcRequest::DeleteAutomationRule { id } => {
            let path = default_config_path();
            let mut cfg = load_config(&path).map_err(|e| e.to_string())?;
            cfg.rules.retain(|r| r.id != id);
            save_config(&path, &cfg).map_err(|e| e.to_string())?;
            Ok(ActionOutcome {
                message: format!("Deleted rule '{id}'"),
                requires_reboot: false,
            })
        }
        IpcRequest::TriggerAutomationRule { .. } => {
            Err("Start legiond to trigger automation rules".into())
        }
        _ => Err("legiond is not running".into()),
    }
}
