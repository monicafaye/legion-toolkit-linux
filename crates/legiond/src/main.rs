use anyhow::{Context, Result, bail};
use chrono::Timelike;
use clap::Parser;
use legion_core::automation::{
    AutomationConfig, AutomationEvaluator, EnvironmentState, MAX_AUTOMATION_RULES,
    default_config_path, load_config, save_config, scan_running_processes, validate_rule,
};
use legion_core::ipc::{MAX_IPC_REQUEST_BYTES, default_bind_socket_path, effective_uid, is_root};
use legion_core::{
    AutomationAction, AutomationEvent, AutomationRule, IpcRequest, IpcResponse, LegionBackend,
    Sysfs,
};
use std::collections::{HashSet, VecDeque};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::unix::UCred;
use tokio::net::{UnixListener, UnixStream};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::Semaphore;
use tracing::{error, info, warn};

const MAX_EVENT_HISTORY: usize = 50;
const MAX_CONCURRENT_CLIENTS: usize = 64;
const CLIENT_READ_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_ALLOWED_GROUPS: [&str; 3] = ["legion", "sudo", "wheel"];

#[derive(Debug, Parser)]
#[command(name = "legiond", about = "Lenovo Legion Toolkit daemon for Linux")]
struct Args {
    #[arg(long, help = "Unix socket path to bind")]
    socket: Option<PathBuf>,

    #[arg(long, help = "Automation TOML configuration path")]
    config: Option<PathBuf>,

    #[arg(
        long,
        default_value_t = 2000,
        help = "Automation poll interval in milliseconds"
    )]
    poll_ms: u64,

    #[arg(
        long,
        help = "Octal permissions for the Unix socket (defaults to 666 when root with peer checks, or 600 when non-root)"
    )]
    socket_mode: Option<String>,

    #[arg(
        long = "allow-group",
        help = "Unix group allowed to control legiond via SO_PEERCRED (repeatable; defaults to legion, sudo, wheel)"
    )]
    allow_groups: Vec<String>,

    #[arg(
        long = "allow-uid",
        help = "Additional numeric UID allowed to control legiond via SO_PEERCRED (repeatable)"
    )]
    allow_uids: Vec<u32>,

    #[arg(long, help = "Disable nvidia-smi queries")]
    no_nvidia: bool,
}

#[derive(Debug, Clone)]
struct PeerAuthPolicy {
    daemon_uid: u32,
    allow_groups: Vec<String>,
    allow_uids: HashSet<u32>,
}

impl PeerAuthPolicy {
    fn new(daemon_uid: u32, allow_groups: Vec<String>, allow_uids: Vec<u32>) -> Self {
        let groups = if allow_groups.is_empty() {
            DEFAULT_ALLOWED_GROUPS
                .iter()
                .map(|g| (*g).to_string())
                .collect()
        } else {
            allow_groups
        };
        Self {
            daemon_uid,
            allow_groups: groups,
            allow_uids: allow_uids.into_iter().collect(),
        }
    }

    fn is_authorized(&self, cred: &UCred) -> bool {
        let uid = cred.uid();
        if uid == self.daemon_uid || self.allow_uids.contains(&uid) {
            return true;
        }
        if self.daemon_uid != 0 {
            return false;
        }
        if uid == 0 {
            return true;
        }

        let passwd_raw = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
        let group_raw = std::fs::read_to_string("/etc/group").unwrap_or_default();
        let proc_status_raw = cred
            .pid()
            .and_then(|pid| std::fs::read_to_string(format!("/proc/{pid}/status")).ok());

        uid_in_allowed_groups(
            uid,
            cred.gid(),
            &self.allow_groups,
            &passwd_raw,
            &group_raw,
            proc_status_raw.as_deref(),
        )
    }

    fn denial_message(&self, uid: u32) -> String {
        if self.daemon_uid != 0 {
            format!(
                "permission denied: uid {uid} does not match legiond owner uid {}",
                self.daemon_uid
            )
        } else {
            format!(
                "permission denied: uid {uid} is not in an allowed group ({})",
                self.allow_groups.join(", ")
            )
        }
    }
}

fn uid_in_allowed_groups(
    uid: u32,
    primary_gid: u32,
    allow_groups: &[String],
    passwd_raw: &str,
    group_raw: &str,
    proc_status_raw: Option<&str>,
) -> bool {
    let allow_set: HashSet<&str> = allow_groups.iter().map(String::as_str).collect();
    let mut allowed_gids = HashSet::new();
    let mut allowed_members = HashSet::new();

    for line in group_raw.lines() {
        let mut fields = line.split(':');
        let Some(name) = fields.next() else {
            continue;
        };
        if !allow_set.contains(name) {
            continue;
        }
        let _passwd = fields.next();
        let Some(gid_str) = fields.next() else {
            continue;
        };
        if let Ok(gid) = gid_str.parse::<u32>() {
            allowed_gids.insert(gid);
        }
        if let Some(members) = fields.next() {
            for member in members.split(',').map(str::trim).filter(|m| !m.is_empty()) {
                allowed_members.insert(member);
            }
        }
    }

    if allowed_gids.contains(&primary_gid) {
        return true;
    }

    if let Some(status) = proc_status_raw {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Groups:") {
                for tok in rest.split_whitespace() {
                    if let Ok(gid) = tok.parse::<u32>()
                        && allowed_gids.contains(&gid)
                    {
                        return true;
                    }
                }
            }
        }
    }

    for line in passwd_raw.lines() {
        let mut fields = line.split(':');
        let Some(user) = fields.next() else {
            continue;
        };
        let _passwd = fields.next();
        let Some(uid_str) = fields.next() else {
            continue;
        };
        let Some(gid_str) = fields.next() else {
            continue;
        };
        if uid_str.parse::<u32>().ok() == Some(uid) {
            if gid_str
                .parse::<u32>()
                .ok()
                .is_some_and(|gid| allowed_gids.contains(&gid))
            {
                return true;
            }
            if allowed_members.contains(user) {
                return true;
            }
        }
    }

    false
}

fn parse_socket_mode(raw: &str) -> Result<u32> {
    let mode = u32::from_str_radix(raw, 8)
        .with_context(|| format!("invalid octal --socket-mode '{raw}'"))?;
    if mode > 0o777 {
        bail!("--socket-mode '{raw}' must be between 000 and 777");
    }
    Ok(mode)
}

fn remove_stale_socket(socket_path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(socket_path) {
        Ok(meta) => {
            if !meta.file_type().is_socket() {
                bail!(
                    "refusing to replace non-socket path {}",
                    socket_path.display()
                );
            }
            std::fs::remove_file(socket_path)
                .with_context(|| format!("failed to remove stale socket {}", socket_path.display()))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err).with_context(|| format!("failed to stat {}", socket_path.display())),
    }
}

struct DaemonState {
    backend: LegionBackend,
    config_path: PathBuf,
    config: AutomationConfig,
    events: VecDeque<AutomationEvent>,
}

impl DaemonState {
    fn execute_rule(&mut self, rule: &AutomationRule) -> AutomationEvent {
        let mut messages = Vec::new();
        let mut all_ok = true;

        for action in &rule.actions {
            match self.execute_action(action) {
                Ok(msg) => messages.push(msg),
                Err(err) => {
                    all_ok = false;
                    messages.push(format!("failed {}: {err}", action.summary()));
                }
            }
        }

        let event = AutomationEvent {
            timestamp_unix: unix_now(),
            rule_id: rule.id.clone(),
            rule_name: rule.name.clone(),
            message: if messages.is_empty() {
                "No actions configured".into()
            } else {
                messages.join("; ")
            },
            success: all_ok,
        };

        self.events.push_front(event.clone());
        while self.events.len() > MAX_EVENT_HISTORY {
            self.events.pop_back();
        }
        event
    }

    fn execute_action(&self, action: &AutomationAction) -> Result<String> {
        match action {
            AutomationAction::SetPowerMode { mode } => {
                self.backend.set_power_mode(*mode)?;
                Ok(format!("Power mode set to {}", mode.label()))
            }
            AutomationAction::SetBatteryMode { mode } => {
                self.backend.set_battery_mode(*mode)?;
                Ok(format!("Battery mode set to {}", mode.label()))
            }
            AutomationAction::SetToggle { kind, enabled } => {
                self.backend.set_toggle(*kind, *enabled)?;
                let state = if *enabled { "On" } else { "Off" };
                Ok(format!("{} set to {state}", kind.label()))
            }
            AutomationAction::SetCustomAttribute { name, value } => {
                self.backend.set_custom_attribute(name, *value)?;
                Ok(format!("{name} set to {value}"))
            }
        }
    }

    fn save_automation(&self) -> Result<()> {
        save_config(&self.config_path, &self.config).map_err(Into::into)
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "legiond=info".into()),
        )
        .init();

    let args = Args::parse();
    let daemon_uid = effective_uid().unwrap_or(0);
    let running_as_root = is_root();
    let socket_path = args.socket.unwrap_or_else(default_bind_socket_path);
    let config_path = args.config.unwrap_or_else(default_config_path);
    let default_mode = if running_as_root { "666" } else { "600" };
    let socket_mode = parse_socket_mode(args.socket_mode.as_deref().unwrap_or(default_mode))?;
    let auth_policy = Arc::new(PeerAuthPolicy::new(
        daemon_uid,
        args.allow_groups,
        args.allow_uids,
    ));

    let config = load_config(&config_path).unwrap_or_else(|err| {
        warn!(
            "Failed to load automation config from {}: {err}; using defaults",
            config_path.display()
        );
        AutomationConfig::default()
    });
    if !config_path.exists()
        && let Err(err) = save_config(&config_path, &config)
    {
        warn!(
            "Could not write starter config to {}: {err}",
            config_path.display()
        );
    }

    if let Some(parent) = socket_path.parent() {
        let existed = parent.exists();
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
        if !existed && !running_as_root {
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    remove_stale_socket(&socket_path)?;

    let listener = UnixListener::bind(&socket_path)
        .with_context(|| format!("failed to bind {}", socket_path.display()))?;
    std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(socket_mode))
        .with_context(|| format!("failed to chmod {}", socket_path.display()))?;

    let backend = LegionBackend::new(Sysfs::default(), !args.no_nvidia);
    let state = Arc::new(Mutex::new(DaemonState {
        backend,
        config_path: config_path.clone(),
        config,
        events: VecDeque::new(),
    }));

    info!(
        "legiond {} listening on {} (config: {}, mode: {:03o})",
        env!("CARGO_PKG_VERSION"),
        socket_path.display(),
        config_path.display(),
        socket_mode,
    );

    let poll_state = Arc::clone(&state);
    let poll_interval = Duration::from_millis(args.poll_ms.max(500));
    tokio::spawn(async move {
        let evaluator = Arc::new(Mutex::new(AutomationEvaluator::default()));
        let mut ticker = tokio::time::interval(poll_interval);
        loop {
            ticker.tick().await;
            let state_clone = Arc::clone(&poll_state);
            let eval_clone = Arc::clone(&evaluator);
            let _ = tokio::task::spawn_blocking(move || {
                let mut guard = match state_clone.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                let mut eval = match eval_clone.lock() {
                    Ok(e) => e,
                    Err(_) => return,
                };
                let bat = guard.backend.read_battery_status();
                let now = chrono::Local::now();
                let env = EnvironmentState {
                    ac_online: bat.ac_online,
                    battery_pct: bat.capacity_pct,
                    running_processes: scan_running_processes(),
                    local_hour: now.hour() as u8,
                    local_minute: now.minute() as u8,
                };
                let rules_snapshot = guard.config.rules.clone();
                let fired_ids: Vec<String> = eval
                    .evaluate(&rules_snapshot, &env)
                    .into_iter()
                    .map(|r| r.id.clone())
                    .collect();

                for id in fired_ids {
                    if let Some(rule) = guard.config.rules.iter().find(|r| r.id == id).cloned() {
                        let ev = guard.execute_rule(&rule);
                        info!(
                            "Automation rule '{}' fired (success={}): {}",
                            ev.rule_name, ev.success, ev.message
                        );
                    }
                }
            })
            .await;
        }
    });

    let client_permits = Arc::new(Semaphore::new(MAX_CONCURRENT_CLIENTS));
    let mut sigterm =
        signal(SignalKind::terminate()).context("failed to register SIGTERM handler")?;

    loop {
        tokio::select! {
            accept = listener.accept() => {
                match accept {
                    Ok((stream, _)) => {
                        let Ok(permit) = Arc::clone(&client_permits).try_acquire_owned() else {
                            warn!("Rejecting IPC client: concurrent client limit reached");
                            continue;
                        };
                        let st = Arc::clone(&state);
                        let auth = Arc::clone(&auth_policy);
                        tokio::spawn(async move {
                            let _permit = permit;
                            if let Err(err) = handle_client(stream, st, auth).await {
                                error!("client error: {err}");
                            }
                        });
                    }
                    Err(err) => error!("accept error: {err}"),
                }
            }
            _ = tokio::signal::ctrl_c() => {
                info!("Received SIGINT, shutting down legiond");
                let _ = remove_stale_socket(&socket_path);
                break;
            }
            _ = sigterm.recv() => {
                info!("Received SIGTERM, shutting down legiond");
                let _ = remove_stale_socket(&socket_path);
                break;
            }
        }
    }

    Ok(())
}

async fn write_response(
    write_half: &mut tokio::net::unix::OwnedWriteHalf,
    response: &IpcResponse,
) -> Result<()> {
    let mut encoded = serde_json::to_string(response)?;
    encoded.push('\n');
    write_half.write_all(encoded.as_bytes()).await?;
    write_half.flush().await?;
    Ok(())
}

async fn handle_client(
    stream: UnixStream,
    state: Arc<Mutex<DaemonState>>,
    auth_policy: Arc<PeerAuthPolicy>,
) -> Result<()> {
    let cred = stream
        .peer_cred()
        .context("failed to read Unix peer credentials")?;
    let authorized = auth_policy.is_authorized(&cred);

    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut buf = Vec::new();

    loop {
        buf.clear();
        let read_result = tokio::time::timeout(CLIENT_READ_TIMEOUT, async {
            (&mut reader)
                .take((MAX_IPC_REQUEST_BYTES + 1) as u64)
                .read_until(b'\n', &mut buf)
                .await
        })
        .await;

        let n = match read_result {
            Ok(Ok(n)) => n,
            Ok(Err(err)) => return Err(err.into()),
            Err(_) => break,
        };
        if n == 0 {
            break;
        }
        if buf.len() > MAX_IPC_REQUEST_BYTES {
            let err = IpcResponse::Error {
                message: format!("request exceeds {MAX_IPC_REQUEST_BYTES} byte limit"),
            };
            let _ = write_response(&mut write_half, &err).await;
            break;
        }

        if !authorized {
            warn!(
                "Rejected unauthorized IPC client uid={} gid={} pid={:?}",
                cred.uid(),
                cred.gid(),
                cred.pid()
            );
            let err = IpcResponse::Error {
                message: auth_policy.denial_message(cred.uid()),
            };
            write_response(&mut write_half, &err).await?;
            break;
        }

        let line = match std::str::from_utf8(&buf) {
            Ok(s) => s,
            Err(_) => {
                let err = IpcResponse::Error {
                    message: "request is not valid UTF-8".into(),
                };
                write_response(&mut write_half, &err).await?;
                break;
            }
        };

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let response = match serde_json::from_str::<IpcRequest>(trimmed) {
            Ok(req) => {
                let st = Arc::clone(&state);
                tokio::task::spawn_blocking(move || dispatch_request(req, &st))
                    .await
                    .unwrap_or_else(|e| IpcResponse::Error {
                        message: format!("worker panicked: {e}"),
                    })
            }
            Err(err) => IpcResponse::Error {
                message: format!("invalid request JSON: {err}"),
            },
        };

        write_response(&mut write_half, &response).await?;
    }

    Ok(())
}

fn dispatch_request(req: IpcRequest, state: &Mutex<DaemonState>) -> IpcResponse {
    let mut guard = match state.lock() {
        Ok(g) => g,
        Err(_) => {
            return IpcResponse::Error {
                message: "daemon state lock poisoned".into(),
            };
        }
    };

    match req {
        IpcRequest::Ping => IpcResponse::Pong {
            version: env!("CARGO_PKG_VERSION").to_string(),
        },
        IpcRequest::GetSnapshot => {
            let mut snap = guard.backend.read_snapshot();
            snap.automation_rules = guard.config.rules.clone();
            snap.recent_automation_events = guard.events.iter().cloned().collect();
            snap.daemon_connected = true;
            IpcResponse::Snapshot {
                snapshot: Box::new(snap),
            }
        }
        IpcRequest::SetPowerMode { mode } => match guard.backend.set_power_mode(mode) {
            Ok(()) => IpcResponse::ActionOk {
                message: format!("Power mode set to {}", mode.label()),
                requires_reboot: false,
            },
            Err(e) => IpcResponse::Error {
                message: e.to_string(),
            },
        },
        IpcRequest::SetCustomAttribute { name, value } => {
            match guard.backend.set_custom_attribute(&name, value) {
                Ok(()) => IpcResponse::ActionOk {
                    message: format!("Set {name} to {value}"),
                    requires_reboot: false,
                },
                Err(e) => IpcResponse::Error {
                    message: e.to_string(),
                },
            }
        }
        IpcRequest::SetBatteryMode { mode } => match guard.backend.set_battery_mode(mode) {
            Ok(()) => IpcResponse::ActionOk {
                message: format!("Battery mode set to {}", mode.label()),
                requires_reboot: false,
            },
            Err(e) => IpcResponse::Error {
                message: e.to_string(),
            },
        },
        IpcRequest::SetGpuMode { mode } => match guard.backend.set_gpu_mode(mode) {
            Ok(requires_reboot) => IpcResponse::ActionOk {
                message: if requires_reboot {
                    format!("GPU mode set to {} (reboot required)", mode.label())
                } else {
                    format!("GPU mode set to {}", mode.label())
                },
                requires_reboot,
            },
            Err(e) => IpcResponse::Error {
                message: e.to_string(),
            },
        },
        IpcRequest::SetToggle { kind, enabled } => match guard.backend.set_toggle(kind, enabled) {
            Ok(()) => IpcResponse::ActionOk {
                message: format!(
                    "{} {}",
                    kind.label(),
                    if enabled { "enabled" } else { "disabled" }
                ),
                requires_reboot: false,
            },
            Err(e) => IpcResponse::Error {
                message: e.to_string(),
            },
        },
        IpcRequest::ListAutomationRules => IpcResponse::AutomationRules {
            rules: guard.config.rules.clone(),
        },
        IpcRequest::UpsertAutomationRule { rule } => {
            if let Err(err) = validate_rule(&rule) {
                return IpcResponse::Error {
                    message: err.to_string(),
                };
            }
            if let Some(existing) = guard.config.rules.iter_mut().find(|r| r.id == rule.id) {
                *existing = rule;
            } else {
                if guard.config.rules.len() >= MAX_AUTOMATION_RULES {
                    return IpcResponse::Error {
                        message: format!(
                            "cannot store more than {MAX_AUTOMATION_RULES} automation rules"
                        ),
                    };
                }
                guard.config.rules.push(rule);
            }
            match guard.save_automation() {
                Ok(()) => IpcResponse::AutomationRules {
                    rules: guard.config.rules.clone(),
                },
                Err(e) => IpcResponse::Error {
                    message: e.to_string(),
                },
            }
        }
        IpcRequest::DeleteAutomationRule { id } => {
            guard.config.rules.retain(|r| r.id != id);
            match guard.save_automation() {
                Ok(()) => IpcResponse::AutomationRules {
                    rules: guard.config.rules.clone(),
                },
                Err(e) => IpcResponse::Error {
                    message: e.to_string(),
                },
            }
        }
        IpcRequest::SetAutomationRuleEnabled { id, enabled } => {
            if let Some(rule) = guard.config.rules.iter_mut().find(|r| r.id == id) {
                rule.enabled = enabled;
                let rule_name = rule.name.clone();
                match guard.save_automation() {
                    Ok(()) => IpcResponse::ActionOk {
                        message: format!(
                            "Rule '{rule_name}' {}",
                            if enabled { "enabled" } else { "disabled" }
                        ),
                        requires_reboot: false,
                    },
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            } else {
                IpcResponse::Error {
                    message: format!("automation rule '{id}' not found"),
                }
            }
        }
        IpcRequest::TriggerAutomationRule { id } => {
            if let Some(rule) = guard.config.rules.iter().find(|r| r.id == id).cloned() {
                let ev = guard.execute_rule(&rule);
                if ev.success {
                    IpcResponse::ActionOk {
                        message: ev.message,
                        requires_reboot: false,
                    }
                } else {
                    IpcResponse::Error {
                        message: ev.message,
                    }
                }
            } else {
                IpcResponse::Error {
                    message: format!("automation rule '{id}' not found"),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_auth_matches_passwd_group_and_proc_status() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\n\
                      alice:x:1000:1000::/home/alice:/bin/bash\n\
                      bob:x:1001:27::/home/bob:/bin/bash\n\
                      www-data:x:33:33::/var/www:/usr/sbin/nologin\n";
        let group = "sudo:x:27:charlie\n\
                     legion:x:998:alice\n";
        let groups = vec!["legion".into(), "sudo".into(), "wheel".into()];

        // Newly added to legion in /etc/group (even before re-login updates /proc/pid/status).
        assert!(uid_in_allowed_groups(
            1000,
            1000,
            &groups,
            passwd,
            group,
            Some("Groups:\t1000 4\n"),
        ));

        // Authorized via primary gid matching sudo.
        assert!(uid_in_allowed_groups(
            1001, 27, &groups, passwd, group, None
        ));

        // Authorized via supplementary group in /proc/<pid>/status (e.g. NSS/SSSD).
        assert!(uid_in_allowed_groups(
            2000,
            2000,
            &groups,
            passwd,
            group,
            Some("Groups:\t2000 27\n"),
        ));

        // Service account not in any allowed group is rejected.
        assert!(!uid_in_allowed_groups(
            33,
            33,
            &groups,
            passwd,
            group,
            Some("Groups:\t33\n"),
        ));
    }

    #[test]
    fn socket_mode_parser_rejects_special_bits_and_invalid_octal() {
        assert_eq!(parse_socket_mode("660").unwrap(), 0o660);
        assert_eq!(parse_socket_mode("600").unwrap(), 0o600);
        assert!(parse_socket_mode("4777").is_err());
        assert!(parse_socket_mode("999").is_err());
    }
}
