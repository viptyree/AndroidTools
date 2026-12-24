use crate::error::{AppError, AppResult};
use crate::security::validate_serial;
use crate::services::adb::AdbService;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde_json::json;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncReadExt;
use tokio::sync::Mutex;

pub struct TerminalSession {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
}

pub struct TerminalService {
    sessions: Mutex<HashMap<String, TerminalSession>>,
    logcats: Mutex<HashMap<String, tokio::process::Child>>,
    counter: AtomicU64,
    adb: Arc<AdbService>,
}

impl TerminalService {
    pub fn new(adb: Arc<AdbService>) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            logcats: Mutex::new(HashMap::new()),
            counter: AtomicU64::new(1),
            adb,
        }
    }

    fn next_id(&self, prefix: &str) -> String {
        format!("{prefix}-{}", self.counter.fetch_add(1, Ordering::SeqCst))
    }

    pub async fn open_adb_shell(&self, app: AppHandle, serial: &str, rows: u16, cols: u16) -> AppResult<String> {
        let serial = validate_serial(serial)?;
        let adb = self.adb.adb_path()?;
        let program = adb.to_string_lossy().to_string();
        let args = vec!["-s".to_string(), serial, "shell".to_string()];
        self.open_pty(app, &program, args, rows.max(8), cols.max(20))
    }

    pub fn open_pty(
        &self,
        app: AppHandle,
        program: &str,
        args: Vec<String>,
        rows: u16,
        cols: u16,
    ) -> AppResult<String> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| AppError::new("PTY_OPEN_FAILED", format!("无法创建伪终端：{e}")))?;
        let mut cmd = CommandBuilder::new(program);
        for arg in &args {
            cmd.arg(arg);
        }
        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| AppError::new("PTY_SPAWN_FAILED", format!("无法启动终端进程：{e}")))?;
        drop(pair.slave);
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| AppError::new("PTY_READER_FAILED", e.to_string()))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| AppError::new("PTY_WRITER_FAILED", e.to_string()))?;

        let session_id = self.next_id("term");
        let emit_id = session_id.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&buf[..n]).to_string();
                        let _ = app.emit(
                            "terminal_output",
                            json!({ "sessionId": emit_id, "data": text, "eof": false }),
                        );
                    }
                    Err(_) => break,
                }
            }
            let _ = app.emit("terminal_output", json!({ "sessionId": emit_id, "eof": true }));
        });

        let mut sessions = self.sessions.blocking_lock();
        sessions.insert(
            session_id.clone(),
            TerminalSession {
                master: pair.master,
                writer,
                child,
            },
        );
        Ok(session_id)
    }

    pub async fn send_input(&self, session_id: &str, data: &str) -> AppResult<()> {
        let mut sessions = self.sessions.lock().await;
        let session = sessions
            .get_mut(session_id)
            .ok_or_else(|| AppError::not_found("终端会话不存在或已关闭。"))?;
        session.writer.write_all(data.as_bytes())?;
        session.writer.flush()?;
        Ok(())
    }

    pub async fn resize(&self, session_id: &str, rows: u16, cols: u16) -> AppResult<()> {
        let sessions = self.sessions.lock().await;
        let session = sessions
            .get(session_id)
            .ok_or_else(|| AppError::not_found("终端会话不存在或已关闭。"))?;
        session
            .master
            .resize(PtySize {
                rows: rows.max(8),
                cols: cols.max(20),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| AppError::new("PTY_RESIZE_FAILED", e.to_string()))?;
        Ok(())
    }

    pub async fn close(&self, session_id: &str) -> AppResult<()> {
        let mut sessions = self.sessions.lock().await;
        if let Some(mut session) = sessions.remove(session_id) {
            let _ = session.child.kill();
            let _ = session.child.wait();
        }
        Ok(())
    }

    pub async fn logcat_start(&self, app: AppHandle, serial: &str) -> AppResult<String> {
        let serial = validate_serial(serial)?;
        let adb = self.adb.adb_path()?;
        let mut child = tokio::process::Command::new(&adb)
            .args(["-s", &serial, "logcat", "-v", "threadtime"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| AppError::new("LOGCAT_START_FAILED", format!("无法启动 logcat：{e}")))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::new("LOGCAT_START_FAILED", "无法读取 logcat 输出"))?;
        let mut stderr = child.stderr.take();
        let session_id = self.next_id("logcat");
        let emit_id = session_id.clone();
        tokio::spawn(async move {
            let mut buf_out = [0u8; 8192];
            let mut buf_err = [0u8; 8192];
            loop {
                tokio::select! {
                    result = stdout.read(&mut buf_out) => {
                        match result {
                            Ok(0) => break,
                            Ok(n) => {
                                let text = String::from_utf8_lossy(&buf_out[..n]).to_string();
                                let _ = app.emit("logcat_output", json!({ "sessionId": emit_id, "stream": "stdout", "data": text }));
                            }
                            Err(_) => break,
                        }
                    }
                    result = async {
                        match stderr.as_mut() {
                            Some(err) => err.read(&mut buf_err).await,
                            None => std::future::pending().await,
                        }
                    } => {
                        match result {
                            Ok(0) => { stderr = None; }
                            Ok(n) => {
                                let text = String::from_utf8_lossy(&buf_err[..n]).to_string();
                                let _ = app.emit("logcat_output", json!({ "sessionId": emit_id, "stream": "stderr", "data": text }));
                            }
                            Err(_) => { stderr = None; }
                        }
                    }
                }
            }
            let _ = app.emit("logcat_output", json!({ "sessionId": emit_id, "eof": true }));
        });
        let mut logcats = self.logcats.lock().await;
        logcats.insert(session_id.clone(), child);
        Ok(session_id)
    }

    pub async fn logcat_stop(&self, session_id: &str) -> AppResult<()> {
        let mut logcats = self.logcats.lock().await;
        if let Some(mut child) = logcats.remove(session_id) {
            let _ = child.kill().await;
        }
        Ok(())
    }

    pub async fn close_all(&self) {
        let mut sessions = self.sessions.lock().await;
        for (_, mut session) in sessions.drain() {
            let _ = session.child.kill();
            let _ = session.child.wait();
        }
        drop(sessions);
        let mut logcats = self.logcats.lock().await;
        for (_, mut child) in logcats.drain() {
            let _ = child.kill().await;
        }
    }
}
