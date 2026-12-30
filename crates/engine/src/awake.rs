//! Keeps the computer from going to sleep in the middle of a recording. The screen may still turn off.

pub struct Awake {
    #[cfg(target_os = "macos")]
    child: Option<std::process::Child>,
    // on Windows the request belongs to the thread that made it
    _thread: std::marker::PhantomData<*const ()>,
}

impl Awake {
    pub fn hold() -> Self {
        #[cfg(windows)]
        // SAFETY: only sets a flag for this thread
        unsafe {
            use windows::Win32::System::Power::*;
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        }
        #[cfg(target_os = "android")]
        crate::android::tell("hold", &[]);
        Self {
            #[cfg(target_os = "macos")]
            child: std::process::Command::new("/usr/bin/caffeinate")
                .args(["-i", "-w", &std::process::id().to_string()])
                .spawn()
                .ok(),
            _thread: std::marker::PhantomData,
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        #[cfg(windows)]
        // SAFETY: only clears the flag for this thread
        unsafe {
            use windows::Win32::System::Power::*;
            SetThreadExecutionState(ES_CONTINUOUS);
        }
        #[cfg(target_os = "android")]
        crate::android::tell("release", &[]);
        #[cfg(target_os = "macos")]
        if let Some(c) = &mut self.child {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
