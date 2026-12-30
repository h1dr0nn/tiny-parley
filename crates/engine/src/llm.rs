//! Language models the user attaches: Anthropic, anything with an OpenAI-style API, or the Claude Code command.

use anyhow::{Context, Result, anyhow, bail};
use crossbeam_channel::RecvTimeoutError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Anthropic,
    OpenAi,
    Gemini,
    /// A server on this computer or elsewhere with an OpenAI-style API (Ollama, LM Studio, OpenRouter…).
    Custom,
    /// The `claude` command, with the account it is signed in to.
    ClaudeCode,
    /// The model this app downloads and runs itself; the engine fills in its address.
    Local,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Llm {
    pub provider: Provider,
    pub model: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(skip)]
    pub key: String,
}

const MAX_TOKENS: u32 = 16_000;
/// Context of the local model and the part of it kept for the answer, in tokens.
/// A phone reads slowly and has little memory, so a long transcript goes through in smaller parts there.
const PHONE: bool = cfg!(target_os = "android");
pub const LOCAL_CONTEXT: u32 = if PHONE { 8_192 } else { 32_768 };
const LOCAL_ANSWER: u32 = if PHONE { 2_000 } else { 5_000 };

impl Llm {
    fn base(&self) -> String {
        match self.provider {
            Provider::Anthropic => "https://api.anthropic.com/v1".into(),
            Provider::OpenAi => "https://api.openai.com/v1".into(),
            Provider::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai".into(),
            Provider::Custom | Provider::Local => self.base_url.trim_end_matches('/').to_string(),
            Provider::ClaudeCode => String::new(),
        }
    }

    /// Transcript characters that fit one request with room for the answer.
    pub fn room(&self) -> usize {
        match self.provider {
            Provider::Anthropic | Provider::ClaudeCode | Provider::Gemini => 400_000,
            Provider::OpenAi => 250_000,
            // local servers often run with small contexts
            Provider::Custom => 24_000,
            Provider::Local if PHONE => 9_000,
            // 27,000 tokens, with a margin for text that takes many of them
            Provider::Local => 45_000,
        }
    }

    fn own(&self) -> bool {
        matches!(self.provider, Provider::Custom | Provider::Local)
    }

    fn agent(&self) -> ureq::Agent {
        // a model on this computer may read a long transcript for many minutes before its first word
        let own = self.own();
        let mut c = ureq::Agent::config_builder();
        if ["http://127.0.0.1", "http://localhost"].iter().any(|h| self.base_url.starts_with(h)) && own {
            c = c.proxy(None);
        }
        c
            .tls_config(crate::tls())
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(if own { 3600 } else { 300 })))
            .http_status_as_error(false)
            .build()
            .into()
    }

    fn call(&self, path: &str, body: Option<Value>) -> Result<ureq::http::Response<ureq::Body>> {
        let url = format!("{}{path}", self.base());
        let auth: Vec<(&str, String)> = match self.provider {
            Provider::Anthropic => {
                vec![("x-api-key", self.key.clone()), ("anthropic-version", "2023-06-01".into())]
            }
            _ if self.key.is_empty() => vec![],
            _ => vec![("authorization", format!("Bearer {}", self.key))],
        };
        let a = self.agent();
        let mut r = match body {
            Some(b) => auth.iter().fold(a.post(&url), |r, (k, v)| r.header(*k, v)).send_json(b),
            None => auth.iter().fold(a.get(&url), |r, (k, v)| r.header(*k, v)).call(),
        }
        .with_context(|| format!("cannot reach {}", self.base()))?;
        let status = r.status().as_u16();
        if status >= 400 {
            let text = r.body_mut().read_to_string().unwrap_or_default();
            let detail = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| {
                    let v = if v.is_array() { v[0].clone() } else { v };
                    v["error"]["message"].as_str().or(v["error"].as_str()).map(String::from)
                })
                .unwrap_or_else(|| text.chars().take(200).collect());
            bail!("{status}: {detail}");
        }
        Ok(r)
    }

    pub fn models(&self) -> Result<Vec<String>> {
        if self.provider == Provider::ClaudeCode {
            return Ok(vec!["sonnet".into(), "opus".into(), "haiku".into()]);
        }
        let path = if self.provider == Provider::Anthropic { "/models?limit=100" } else { "/models" };
        let v: Value = self.call(path, None)?.body_mut().read_json()?;
        let mut m: Vec<String> = v["data"]
            .as_array()
            .context("the server did not list any models")?
            .iter()
            .filter_map(|m| m["id"].as_str())
            .map(|s| s.trim_start_matches("models/").to_string())
            .collect();
        if self.provider != Provider::Anthropic {
            m.sort();
        }
        Ok(m)
    }

    /// Runs a prompt; `delta` gets the text as it comes. Stops early when `cancel` is set.
    pub fn run(&self, system: &str, user: &str, cancel: &AtomicBool, delta: &mut dyn FnMut(&str)) -> Result<String> {
        if self.model.trim().is_empty() {
            bail!("no model selected");
        }
        if self.provider == Provider::ClaudeCode {
            return self.run_cli(system, user, cancel, delta);
        }
        let anthropic = self.provider == Provider::Anthropic;
        let (path, body) = if anthropic {
            (
                "/messages",
                json!({
                    "model": self.model, "max_tokens": MAX_TOKENS, "stream": true,
                    "system": system, "messages": [{"role": "user", "content": user}],
                }),
            )
        } else {
            let mut body = json!({
                "model": self.model, "stream": true,
                "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
            });
            if self.provider == Provider::Local {
                body["chat_template_kwargs"] = json!({"enable_thinking": false});
                body["temperature"] = json!(0.2);
                body["max_tokens"] = json!(LOCAL_ANSWER);
            }
            ("/chat/completions", body)
        };
        // asked elsewhere, so that Cancel works while the model is still reading or the connection hangs
        let (tx, rx) = crossbeam_channel::bounded::<Result<String>>(64);
        let me = self.clone();
        std::thread::spawn(move || {
            let r = match me.call(path, Some(body)) {
                Ok(r) => r,
                Err(e) => return drop(tx.send(Err(e))),
            };
            for line in BufReader::new(r.into_body().into_reader()).lines() {
                if tx.send(line.map_err(Into::into)).is_err() {
                    return;
                }
            }
        });
        let patience = Duration::from_secs(if self.own() { 3600 } else { 300 });
        let mut heard = Instant::now();
        let mut out = String::new();
        let mut complete = false;
        loop {
            if cancel.load(Ordering::Relaxed) {
                bail!("cancelled");
            }
            let line = match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(l) => l?,
                Err(RecvTimeoutError::Disconnected) => break,
                Err(_) if heard.elapsed() < patience => continue,
                Err(_) => bail!("the connection was interrupted"),
            };
            heard = Instant::now();
            let Some(data) = line.strip_prefix("data:").map(str::trim) else { continue };
            if data == "[DONE]" {
                complete = true;
                break;
            }
            let v: Value = serde_json::from_str(data).unwrap_or_default();
            if let Some(e) = v["error"]["message"].as_str() {
                bail!("{e}");
            }
            // some servers never send [DONE]
            complete |= v["type"] == "message_stop" || v["choices"][0]["finish_reason"].is_string();
            let t = if anthropic { &v["delta"]["text"] } else { &v["choices"][0]["delta"]["content"] };
            if let Some(t) = t.as_str() {
                out += t;
                delta(t);
            }
        }
        if !complete {
            bail!("the connection was interrupted");
        }
        let out = strip_thinking(&out);
        if out.is_empty() { Err(anyhow!("the model returned nothing")) } else { Ok(out) }
    }

    fn run_cli(&self, system: &str, user: &str, cancel: &AtomicBool, delta: &mut dyn FnMut(&str)) -> Result<String> {
        let exe = claude_path().context("Claude Code is not installed")?;
        let mut cmd = Command::new(exe);
        // an empty folder and no tools: the transcript is data, nothing in it may act on this computer
        let cwd = std::env::temp_dir().join("tiny-parley-claude");
        std::fs::create_dir_all(&cwd)?;
        cmd.args(["-p", "--output-format", "text", "--tools", "", "--strict-mcp-config"])
            .args(["--model", &self.model, "--system-prompt", system])
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        quiet(&mut cmd);
        let mut child = cmd.spawn()?;
        let mut stdin = child.stdin.take().unwrap();
        let text = user.to_string();
        std::thread::spawn(move || stdin.write_all(text.as_bytes()));
        let mut stdout = child.stdout.take().unwrap();
        let reader = std::thread::spawn(move || {
            let mut s = String::new();
            stdout.read_to_string(&mut s).map(|_| s)
        });
        let mut stderr = child.stderr.take().unwrap();
        let errors = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = stderr.read_to_string(&mut s);
            s
        });
        let status = loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                bail!("cancelled");
            }
            if let Some(s) = child.try_wait()? {
                break s;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let out = reader.join().map_err(|_| anyhow!("reader failed"))??;
        if !status.success() || out.trim().is_empty() {
            let e = errors.join().unwrap_or_default();
            let e = if e.trim().is_empty() { out } else { e };
            bail!("Claude Code: {}", e.trim().chars().take(300).collect::<String>());
        }
        let out = out.trim().to_string();
        delta(&out);
        Ok(out)
    }
}

fn strip_thinking(s: &str) -> String {
    match (s.trim_start().starts_with("<think>"), s.find("</think>")) {
        (true, Some(i)) => s[i + 8..].trim().to_string(),
        _ => s.trim().to_string(),
    }
}

/// No console window for child processes.
pub fn quiet(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let _ = cmd;
}

/// Signs in to Claude Code, which opens the browser. In a window of its own on Windows, as it may ask for a code.
/// Returns when the user is done.
pub fn claude_login() -> Result<()> {
    let mut cmd = std::process::Command::new(claude_path().context("Claude Code was not found")?);
    cmd.args(["auth", "login"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x10;
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }
    #[cfg(not(windows))]
    cmd.stdin(std::process::Stdio::null());
    if !cmd.status()?.success() {
        bail!("Claude Code: login was not completed");
    }
    Ok(())
}

pub fn claude_path() -> Option<std::path::PathBuf> {
    let name = if cfg!(windows) { "claude.exe" } else { "claude" };
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(std::path::PathBuf::from);
    // apps started from the Finder do not get the shell's PATH
    let extra = home.map(|h| h.join(".local/bin")).into_iter().chain(["/opt/homebrew/bin".into(), "/usr/local/bin".into()]);
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).chain(extra).map(|d| d.join(name)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn serve(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let reply = format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut head, mut len) = (String::new(), 0);
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
                head += &line;
            }
            let mut b = vec![0; len];
            r.read_exact(&mut b).unwrap();
            s.write_all(reply.as_bytes()).unwrap();
            head + &String::from_utf8(b).unwrap()
        });
        (url, h)
    }

    fn custom(base_url: String) -> Llm {
        Llm { provider: Provider::Custom, model: "m".into(), base_url, key: "k".into() }
    }

    #[test]
    fn streams_an_openai_style_answer() {
        let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"<think>x</think>Xin \"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"chào\"}}]}\n\ndata: [DONE]\n\n";
        let (url, h) = serve("200 OK", sse);
        let mut seen = String::new();
        let out = custom(url).run("sys", "hỏi", &AtomicBool::new(false), &mut |d| seen += d).unwrap();
        assert_eq!(out, "Xin chào");
        assert!(seen.ends_with("chào"));
        let req = h.join().unwrap();
        assert!(req.contains("Bearer k") && req.contains("hỏi") && req.starts_with("POST /chat/completions"));
    }

    #[test]
    fn reports_the_servers_own_error() {
        let (url, _h) = serve("401 Unauthorized", "{\"error\":{\"message\":\"bad key\"}}");
        let e = custom(url).run("s", "u", &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string();
        assert_eq!(e, "401: bad key");
    }
}
