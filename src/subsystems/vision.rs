use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::mpsc;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc as tokio_mpsc;

use crate::core::app_state::PythonEngineStatus;
use crate::core::config::PythonConfig;
use crate::core::error::AppError;
use crate::core::events::AppEvent;

pub const PROTOCOL_VERSION: &str = "1.0";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineRequest {
    pub id: String,
    pub command: String,
    pub protocol_version: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineErrorPayload {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineResponse {
    pub id: String,
    pub event: String,
    pub ok: bool,
    pub protocol_version: String,
    #[serde(default)]
    pub payload: HashMap<String, serde_json::Value>,
    pub error: Option<EngineErrorPayload>,
}

#[derive(Debug)]
pub enum WorkerOutput {
    Response(EngineResponse),
    Exited(String),
}

struct WorkerHandle {
    cmd_tx: tokio_mpsc::UnboundedSender<String>,
    resp_rx: mpsc::Receiver<WorkerOutput>,
    next_req_id: u64,
}

/// Manages a persistent isolated Python computer vision worker over JSON-Lines stdin/stdout.
#[derive(Default)]
pub struct VisionSubsystem {
    pub last_python_path: Option<PathBuf>,
    worker: Option<WorkerHandle>,
}

impl VisionSubsystem {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn resolve_python_executable(&self, cfg: &PythonConfig) -> Result<PathBuf, AppError> {
        if !cfg.python_executable.trim().is_empty() {
            let explicit = PathBuf::from(cfg.python_executable.trim());
            if explicit.exists() {
                return Ok(explicit);
            }
            return Err(AppError::PythonEngineUnavailable(format!(
                "Configured Python executable not found: {}",
                explicit.display()
            )));
        }

        let venv_dir = PathBuf::from(&cfg.venv_dir);
        let candidate = if cfg!(windows) {
            venv_dir.join("Scripts").join("python.exe")
        } else {
            venv_dir.join("bin").join("python")
        };

        if candidate.exists() {
            Ok(candidate)
        } else {
            Err(AppError::PythonEngineUnavailable(format!(
                "Isolated virtual environment missing at '{}'. Run scripts/setup_python_env.ps1.",
                candidate.display()
            )))
        }
    }

    pub fn is_worker_running(&self) -> bool {
        self.worker.is_some()
    }

    pub fn start_worker(
        &mut self,
        cfg: &PythonConfig,
        rt: &tokio::runtime::Handle,
        egui_ctx: Option<egui::Context>,
    ) -> Result<(), AppError> {
        self.shutdown();

        let py_exe = self.resolve_python_executable(cfg)?;
        self.last_python_path = Some(py_exe.clone());
        let worker_module = cfg.worker_module.clone();
        let engine_src = PathBuf::from("python_engine").join("src");

        let mut cmd = Command::new(&py_exe);
        cmd.arg("-m")
            .arg(&worker_module)
            .env("PYTHONPATH", engine_src)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd.spawn().map_err(|err| {
            AppError::PythonEngineUnavailable(format!(
                "Failed to launch '{}': {err}",
                py_exe.display()
            ))
        })?;

        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| AppError::PythonEngineUnavailable("Missing worker stdin".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::PythonEngineUnavailable("Missing worker stdout".into()))?;
        let stderr = child.stderr.take();

        // Drain stderr continuously: an unread pipe fills up (OpenCV logs warnings there)
        // and would block the Python worker.
        if let Some(stderr) = stderr {
            rt.spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tracing::debug!(target: "python_worker", "{line}");
                }
            });
        }

        let (cmd_tx, mut cmd_rx) = tokio_mpsc::unbounded_channel::<String>();
        let (resp_tx, resp_rx) = mpsc::channel::<WorkerOutput>();

        rt.spawn(async move {
            while let Some(line) = cmd_rx.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
                if stdin.write_all(b"\n").await.is_err() {
                    break;
                }
                if stdin.flush().await.is_err() {
                    break;
                }
            }
        });

        let resp_tx_exit = resp_tx.clone();
        let ctx_clone = egui_ctx.clone();
        rt.spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match serde_json::from_str::<EngineResponse>(trimmed) {
                    Ok(parsed) => {
                        let _ = resp_tx.send(WorkerOutput::Response(parsed));
                        if let Some(ctx) = &ctx_clone {
                            ctx.request_repaint();
                        }
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, line = %trimmed, "Failed to parse Python worker JSON line");
                    }
                }
            }

            let status_desc = match child.wait().await {
                Ok(status) => format!("Python worker exited ({status})"),
                Err(err) => format!("Python worker terminated ({err})"),
            };
            let _ = resp_tx_exit.send(WorkerOutput::Exited(status_desc));
            if let Some(ctx) = &ctx_clone {
                ctx.request_repaint();
            }
        });

        self.worker = Some(WorkerHandle {
            cmd_tx,
            resp_rx,
            next_req_id: 1,
        });

        self.send_command("initialize_engine", serde_json::json!({}))?;
        Ok(())
    }

    pub fn send_command(
        &mut self,
        command: &str,
        payload: serde_json::Value,
    ) -> Result<String, AppError> {
        let worker = self.worker.as_mut().ok_or_else(|| {
            AppError::PythonEngineUnavailable("Python worker is not running".to_string())
        })?;

        let req_id = format!("req-{}", worker.next_req_id);
        worker.next_req_id += 1;

        let req = EngineRequest {
            id: req_id.clone(),
            command: command.to_string(),
            protocol_version: PROTOCOL_VERSION.to_string(),
            payload,
        };
        let line = serde_json::to_string(&req)
            .map_err(|e| AppError::PythonEngineUnavailable(e.to_string()))?;

        worker.cmd_tx.send(line).map_err(|_| {
            AppError::PythonEngineUnavailable("Python worker command channel closed".to_string())
        })?;

        Ok(req_id)
    }

    pub fn poll_outputs(&mut self) -> Vec<WorkerOutput> {
        let Some(worker) = &self.worker else {
            return Vec::new();
        };
        let mut out = Vec::new();
        while let Ok(item) = worker.resp_rx.try_recv() {
            out.push(item);
        }
        if out.iter().any(|item| matches!(item, WorkerOutput::Exited(_))) {
            self.worker = None;
        }
        out
    }

    pub fn shutdown(&mut self) {
        if let Some(mut worker) = self.worker.take() {
            let req = EngineRequest {
                id: format!("req-{}", worker.next_req_id),
                command: "shutdown".to_string(),
                protocol_version: PROTOCOL_VERSION.to_string(),
                payload: serde_json::json!({}),
            };
            if let Ok(line) = serde_json::to_string(&req) {
                let _ = worker.cmd_tx.send(line);
            }
            worker.next_req_id += 1;
        }
    }
}

impl Drop for VisionSubsystem {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn update_python_status(state: &mut PythonEngineStatus, event: &AppEvent) {
    match event {
        AppEvent::PythonEngineStatusRequested => {
            *state = PythonEngineStatus::Starting;
        }
        AppEvent::PythonEngineReady {
            python_version,
            protocol_version,
        } => {
            *state = PythonEngineStatus::Ready {
                python_version: python_version.clone(),
                protocol_version: protocol_version.clone(),
            };
        }
        AppEvent::PythonEngineFailed(err) => {
            *state = PythonEngineStatus::Error(err.clone());
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn serializes_versioned_engine_request() {
        let req = EngineRequest {
            id: "req-42".to_string(),
            command: "initialize_engine".to_string(),
            protocol_version: PROTOCOL_VERSION.to_string(),
            payload: serde_json::json!({}),
        };
        let raw = serde_json::to_string(&req).expect("serialize request");
        let back: EngineRequest = serde_json::from_str(&raw).expect("deserialize request");
        assert_eq!(back.id, "req-42");
        assert_eq!(back.command, "initialize_engine");
        assert_eq!(back.protocol_version, "1.0");
    }

    #[test]
    fn executes_persistent_worker_handshake_if_venv_present() {
        let cfg = PythonConfig::default();
        let mut vision = VisionSubsystem::new();
        if vision.resolve_python_executable(&cfg).is_err() {
            return;
        }

        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        vision
            .start_worker(&cfg, rt.handle(), None)
            .expect("worker starts");

        let start = Instant::now();
        let mut initialized = false;
        while start.elapsed() < Duration::from_secs(5) {
            for msg in vision.poll_outputs() {
                if let WorkerOutput::Response(resp) = msg {
                    if resp.event == "engine_initialized" && resp.ok {
                        initialized = true;
                    }
                }
            }
            if initialized {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        assert!(initialized, "persistent worker should initialize");
        vision.shutdown();
    }
}
