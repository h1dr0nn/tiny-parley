//! A llama.cpp server on this computer, reachable only from this process, that lives as long as somebody uses it.

use crate::llm::quiet;
use anyhow::{Context, Result, bail};
use std::{
    net::TcpListener,
    path::Path,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub struct Server {
    child: Child,
    pub url: String,
    pub key: String,
    #[cfg(windows)]
    _job: Option<job::Job>,
}

impl Server {
    /// `folder`: where llama.cpp is; `model`: the GGUF file; `context`: tokens.
    pub fn start(folder: &Path, model: &Path, context: u32, cancel: &AtomicBool) -> Result<Self> {
        let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let key: String = {
            use std::hash::{BuildHasher, Hasher};
            let r = || std::collections::hash_map::RandomState::new().build_hasher().finish();
            format!("{:016x}{:016x}", r(), r())
        };
        let exe = folder.join(match std::env::consts::OS {
            "windows" => "llama-server.exe",
            // programs can only run from the app's library folder, where every file is called lib*.so
            "android" => "libllama-server.so",
            _ => "llama-server",
        });
        let mut cmd = Command::new(&exe);
        cmd.arg("-m")
            .arg(model)
            .args(["--host", "127.0.0.1", "--port", &port.to_string(), "-c", &context.to_string(), "--parallel", "1"])
            .args(["--no-webui", "--log-disable", "--jinja"])
            .env("LLAMA_API_KEY", &key)
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // the big cores of a phone; the small ones only slow the others down
        #[cfg(target_os = "android")]
        cmd.args(["-t", "4"]).env("LD_LIBRARY_PATH", folder);
        quiet(&mut cmd);
        let child = cmd.spawn().with_context(|| exe.display().to_string())?;
        #[cfg(windows)]
        let _job = job::Job::hold(&child);
        let mut s = Self {
            child,
            url: format!("http://127.0.0.1:{port}"),
            key,
            #[cfg(windows)]
            _job,
        };
        let http = agent(Duration::from_secs(5));
        let began = Instant::now();
        while http.get(format!("{}/health", s.url)).call().is_err() {
            if let Some(code) = s.child.try_wait()? {
                bail!("the local model engine stopped ({code})");
            }
            if cancel.load(Ordering::Relaxed) {
                bail!("cancelled");
            }
            if began.elapsed() > Duration::from_secs(120) {
                bail!("the local model engine did not start in time");
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        Ok(s)
    }
}

/// HTTP to this computer: never through a proxy.
pub fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).proxy(None).build().into()
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Ties the server to this process, so a crash does not leave it running.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::JobObjects::*,
    };

    pub struct Job(HANDLE);
    // SAFETY: a job handle can be used from any thread
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn hold(child: &std::process::Child) -> Option<Job> {
            // SAFETY: the info struct matches its class and size; the child handle is open
            unsafe {
                let job = Job(CreateJobObjectW(None, None).ok()?);
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&info).cast(),
                    size_of_val(&info) as u32,
                )
                .ok()?;
                AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
                Some(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is owned
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}
