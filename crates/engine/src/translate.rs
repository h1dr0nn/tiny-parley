//! Offline translation with Hy-MT3 1.8B.

use crate::{asr::Lang, llama};
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::{path::Path, sync::atomic::AtomicBool, time::Duration};

/// Sentences translated at the same time. A phone has no power to spare for a second one.
pub const AT_ONCE: usize = if cfg!(target_os = "android") { 1 } else { 4 };

pub struct Translator {
    server: llama::Server,
    http: ureq::Agent,
}

impl Translator {
    /// `folder`: where llama.cpp is; `model`: the GGUF file.
    pub fn start(folder: &Path, model: &Path) -> Result<Self> {
        let t = Self {
            server: llama::Server::start(folder, model, 2048, AT_ONCE as u32, &AtomicBool::new(false))?,
            http: llama::agent(Duration::from_secs(60)),
        };
        // the first request compiles GPU programs, which takes seconds: get it out of the way
        t.translate("Xin chào mọi người, chúng ta bắt đầu nhé.", Lang::En, &[])?;
        t.translate("Hello everyone, let's get started.", Lang::Vi, &[])?;
        Ok(t)
    }

    /// `context`: what was said just before, for pronouns and topic.
    pub fn translate(&self, text: &str, to: Lang, context: &[String]) -> Result<String> {
        match self.ask(text, to, context) {
            // once more, without what may have led it astray
            Err(_) if !context.is_empty() => self.ask(text, to, &[]),
            r => r,
        }
    }

    fn ask(&self, text: &str, to: Lang, context: &[String]) -> Result<String> {
        let prompt = if context.is_empty() {
            format!(
                "Translate the following text into {}. Note that you should only output the translated result without any additional explanation:\n\n{text}",
                to.name()
            )
        } else {
            format!(
                "[Background Information]\n{}\n\nPlease translate the following text into {}, taking the provided background information into consideration.\n\n[Source Text]\n{text}",
                context.join("\n"),
                to.name()
            )
        };
        let body = json!({
            "messages": [{"role": "user", "content": prompt}],
            "temperature": 0.0, "repeat_penalty": 1.05, "cache_prompt": true,
            "max_tokens": 64 + text.len() * 2,
        });
        let v: Value = self
            .http
            .post(format!("{}/v1/chat/completions", self.server.url))
            .header("authorization", format!("Bearer {}", self.server.key))
            .send_json(body)?
            .body_mut()
            .read_json()?;
        let s = v["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string();
        if s.is_empty() {
            bail!("empty translation");
        }
        if v["choices"][0]["finish_reason"] == "length" || strays(text, &s) {
            bail!("the translation makes no sense");
        }
        Ok(s.replace('\n', " "))
    }
}

/// Whether a translation to Vietnamese or English has letters of another script that were not in the original. Small
/// models slip into Chinese when something goes wrong.
fn strays(text: &str, translation: &str) -> bool {
    let latin = |c: char| c < '\u{250}' || ('\u{300}'..'\u{370}').contains(&c) || ('\u{1e00}'..'\u{1f00}').contains(&c);
    translation.chars().any(|c| c.is_alphabetic() && !latin(c) && !text.contains(c))
}

#[cfg(test)]
mod tests {
    use super::strays;

    #[test]
    fn notices_another_script() {
        assert!(strays("Rõ ràng không thiếu đội muốn mua Bruno.", "忧愁忧愁忧愁"));
        assert!(!strays("Rõ ràng.", "Clearly, there’s no shortage of teams… café 100%"));
        assert!(!strays("Clearly", "Rõ ràng là không thiếu đội bóng ở châu Âu"));
        assert!(!strays("Tên anh ấy là 王.", "His name is 王."));
    }
}
