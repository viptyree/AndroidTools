use crate::error::{AppError, AppResult};
use async_trait::async_trait;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

pub type CancelFlag = Arc<AtomicBool>;

pub fn cancel_flag() -> CancelFlag {
    Arc::new(AtomicBool::new(false))
}

#[derive(Clone, Default)]
pub struct RunOptions {
    pub timeout_ms: Option<u64>,
    pub cancel: Option<CancelFlag>,
    pub env: HashMap<String, String>,
    pub cwd: Option<PathBuf>,
    pub stdin: Option<String>,
    pub max_output_bytes: usize,
}

impl RunOptions {
    pub fn new() -> Self {
        Self {
            max_output_bytes: 2 * 1024 * 1024,
            ..Default::default()
        }
    }
    pub fn timeout_ms(mut self, ms: u64) -> Self {
        self.timeout_ms = Some(ms);
        self
    }
    pub fn cancel(mut self, flag: CancelFlag) -> Self {
        self.cancel = Some(flag);
        self
    }
    pub fn env(mut self, key: &str, value: &str) -> Self {
        self.env.insert(key.to_string(), value.to_string());
        self
    }
    pub fn cwd(mut self, path: impl Into<PathBuf>) -> Self {
        self.cwd = Some(path.into());
        self
    }
    pub fn stdin(mut self, input: impl Into<String>) -> Self {
        self.stdin = Some(input.into());
        self
    }
    pub fn output_limit(mut self, bytes: usize) -> Self {
        self.max_output_bytes = bytes.max(1024);
        self
    }
}

#[derive(Debug, Clone)]
pub struct RawOutput {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub truncated: bool,
    pub duration_ms: u64,
}

impl RawOutput {
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).to_string()
    }
    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).to_string()
    }
    pub fn combined_text(&self) -> String {
        let out = self.stdout_text();
        let err = self.stderr_text();
        match (out.is_empty(), err.is_empty()) {
            (false, false) => format!("{out}\n{err}"),
            (false, true) => out,
            (true, false) => err,
            (true, true) => String::new(),
        }
    }
    pub fn to_text(&self) -> ProcessOutput {
        ProcessOutput {
            status: self.status,
            stdout: self.stdout_text(),
            stderr: self.stderr_text(),
            combined: self.combined_text(),
            timed_out: self.timed_out,
            cancelled: self.cancelled,
            truncated: self.truncated,
            duration_ms: self.duration_ms,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
    pub combined: String,
    pub timed_out: bool,
    pub cancelled: bool,
    pub truncated: bool,
    pub duration_ms: u64,
}

#[async_trait]
pub trait Runner: Send + Sync {
    async fn run_raw(&self, program: &Path, args: &[String], opts: RunOptions) -> AppResult<RawOutput>;

    async fn run(&self, program: &Path, args: &[String], opts: RunOptions) -> AppResult<ProcessOutput> {
        Ok(self.run_raw(program, args, opts).await?.to_text())
    }
}

pub struct SystemRunner;

struct ReaderResult {
    bytes: Vec<u8>,
    truncated: bool,
}

async fn read_capped<R: AsyncRead + Unpin>(mut reader: R, limit: usize) -> ReaderResult {
    let mut buf = [0u8; 8192];
    let mut out = Vec::new();
    let mut truncated = false;
    loop {
        match reader.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                if out.len() < limit {
                    let remaining = limit - out.len();
                    out.extend_from_slice(&buf[..n.min(remaining)]);
                    if n > remaining {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(_) => break,
        }
    }
    ReaderResult { bytes: out, truncated }
}

#[cfg(unix)]
fn kill_tree(pid: Option<u32>) {
    if let Some(pid) = pid {
        // The child is started in its own session/process group (setsid), so
        // killing the negative pid terminates the full process tree.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
}

#[cfg(not(unix))]
fn kill_tree(_pid: Option<u32>) {}

#[async_trait]
impl Runner for SystemRunner {
    async fn run_raw(&self, program: &Path, args: &[String], opts: RunOptions) -> AppResult<RawOutput> {
        if program.as_os_str().is_empty() {
            return Err(AppError::invalid_input("可执行文件路径为空。"));
        }
        if !program.exists() {
            return Err(AppError::new(
                "TOOL_MISSING",
                format!("未找到可执行文件：{}", program.display()),
            )
            .hint("请在 Settings 中设置工具路径或安装该工具"));
        }

        let started = Instant::now();
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(if opts.stdin.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(cwd) = &opts.cwd {
            cmd.current_dir(cwd);
        }
        for (key, value) in &opts.env {
            cmd.env(key, value);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            unsafe {
                cmd.pre_exec(|| {
                    libc::setsid();
                    Ok(())
                });
            }
        }

        let mut child = cmd.spawn().map_err(|err| {
            AppError::new("SPAWN_FAILED", format!("无法启动 {}：{err}", program.display()))
        })?;
        let pid = child.id();

        if let Some(input) = opts.stdin.clone() {
            if let Some(mut stdin) = child.stdin.take() {
                tokio::spawn(async move {
                    let _ = stdin.write_all(input.as_bytes()).await;
                    let _ = stdin.shutdown().await;
                });
            }
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let limit = opts.max_output_bytes;
        let out_task = tokio::spawn(async move {
            match stdout {
                Some(reader) => read_capped(reader, limit).await,
                None => ReaderResult { bytes: Vec::new(), truncated: false },
            }
        });
        let err_task = tokio::spawn(async move {
            match stderr {
                Some(reader) => read_capped(reader, limit).await,
                None => ReaderResult { bytes: Vec::new(), truncated: false },
            }
        });

        let timeout = opts.timeout_ms.map(Duration::from_millis);
        let mut timed_out = false;
        let mut cancelled = false;
        let status;
        loop {
            let wait_result = tokio::time::timeout(Duration::from_millis(100), child.wait()).await;
            match wait_result {
                Ok(Ok(exit)) => {
                    status = exit.code().unwrap_or(-1);
                    break;
                }
                Ok(Err(err)) => {
                    kill_tree(pid);
                    let _ = child.kill().await;
                    let _ = out_task.await;
                    let _ = err_task.await;
                    return Err(AppError::new("PROCESS_ERROR", err.to_string()));
                }
                Err(_) => {
                    let is_cancelled = opts
                        .cancel
                        .as_ref()
                        .map(|f| f.load(Ordering::SeqCst))
                        .unwrap_or(false);
                    let is_timeout = timeout.map(|t| started.elapsed() >= t).unwrap_or(false);
                    if is_cancelled || is_timeout {
                        cancelled = is_cancelled;
                        timed_out = is_timeout && !is_cancelled;
                        kill_tree(pid);
                        let _ = child.kill().await;
                        status = child
                            .wait()
                            .await
                            .ok()
                            .and_then(|s| s.code())
                            .unwrap_or(-1);
                        break;
                    }
                }
            }
        }

        let out_res = out_task.await.unwrap_or(ReaderResult { bytes: Vec::new(), truncated: false });
        let err_res = err_task.await.unwrap_or(ReaderResult { bytes: Vec::new(), truncated: false });

        Ok(RawOutput {
            status,
            stdout: out_res.bytes,
            stderr: err_res.bytes,
            timed_out,
            cancelled,
            truncated: out_res.truncated || err_res.truncated,
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub struct FakeRunner {
        pub calls: std::sync::Mutex<Vec<(String, Vec<String>)>>,
        pub responses: std::sync::Mutex<Vec<RawOutput>>,
    }

    impl FakeRunner {
        pub fn new(responses: Vec<RawOutput>) -> Self {
            Self {
                calls: std::sync::Mutex::new(Vec::new()),
                responses: std::sync::Mutex::new(responses),
            }
        }
        pub fn raw_ok(stdout: impl Into<Vec<u8>>) -> RawOutput {
            RawOutput {
                status: 0,
                stdout: stdout.into(),
                stderr: Vec::new(),
                timed_out: false,
                cancelled: false,
                truncated: false,
                duration_ms: 1,
            }
        }
        pub fn raw_fail(status: i32, output: impl Into<Vec<u8>>) -> RawOutput {
            RawOutput {
                status,
                stdout: Vec::new(),
                stderr: output.into(),
                timed_out: false,
                cancelled: false,
                truncated: false,
                duration_ms: 1,
            }
        }
        pub fn call_count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    #[async_trait]
    impl Runner for FakeRunner {
        async fn run_raw(&self, program: &Path, args: &[String], _opts: RunOptions) -> AppResult<RawOutput> {
            self.calls
                .lock()
                .unwrap()
                .push((program.to_string_lossy().to_string(), args.to_vec()));
            let mut responses = self.responses.lock().unwrap();
            if responses.is_empty() {
                return Ok(FakeRunner::raw_ok(Vec::new()));
            }
            Ok(responses.remove(0))
        }
    }

    #[tokio::test]
    async fn captures_output_and_status() {
        let runner = SystemRunner;
        let out = runner
            .run(Path::new("/bin/echo"), &["hello".to_string()], RunOptions::new())
            .await
            .unwrap();
        assert_eq!(out.status, 0);
        assert_eq!(out.stdout.trim(), "hello");
    }

    #[tokio::test]
    async fn enforces_timeout() {
        let runner = SystemRunner;
        let out = runner
            .run(
                Path::new("/bin/sleep"),
                &["5".to_string()],
                RunOptions::new().timeout_ms(200),
            )
            .await
            .unwrap();
        assert!(out.timed_out);
        assert!(out.duration_ms < 3000);
    }

    #[tokio::test]
    async fn reports_missing_program() {
        let runner = SystemRunner;
        let err = runner
            .run(Path::new("/nonexistent/tool-xyz"), &[], RunOptions::new())
            .await
            .unwrap_err();
        assert_eq!(err.code, "TOOL_MISSING");
    }

    #[tokio::test]
    async fn honors_cancel_flag() {
        let runner = SystemRunner;
        let flag = cancel_flag();
        let f2 = flag.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            f2.store(true, Ordering::SeqCst);
        });
        let out = runner
            .run(
                Path::new("/bin/sleep"),
                &["5".to_string()],
                RunOptions::new().cancel(flag),
            )
            .await
            .unwrap();
        assert!(out.cancelled);
    }
}
