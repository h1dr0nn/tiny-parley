//! Files on disk: crash-safe WAV while recording, one M4A when done.

#[cfg(windows)]
use super::HI;
#[cfg(not(target_os = "android"))]
use anyhow::ensure;
use anyhow::{Context, Result};
use std::{fs::File, io::BufWriter, path::Path};

/// WAV writer whose header is kept valid, so a crash loses at most a few seconds.
pub struct Wav {
    w: hound::WavWriter<BufWriter<File>>,
    unflushed: usize,
    every: usize,
}

impl Wav {
    pub fn create(path: &Path, rate: usize) -> Result<Self> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: rate as u32,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let w = hound::WavWriter::create(path, spec).with_context(|| path.display().to_string())?;
        Ok(Self { w, unflushed: 0, every: rate * 3 })
    }

    pub fn write(&mut self, x: &[f32]) -> Result<()> {
        for v in x {
            self.w.write_sample((v.clamp(-1.0, 1.0) * 32767.0) as i16)?;
        }
        self.unflushed += x.len();
        if self.unflushed >= self.every {
            self.unflushed = 0;
            self.w.flush()?;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<()> {
        Ok(self.w.finalize()?)
    }
}

/// The loudest sample of each of `n` equal parts, on a scale that keeps quiet speech visible.
pub fn peaks(wav: &Path, n: usize) -> Result<Vec<u8>> {
    let mut r = hound::WavReader::open(wav)?;
    let total = r.duration() as usize;
    if total == 0 {
        return Ok(vec![]);
    }
    let mut out = vec![0u16; n.min(total)];
    let len = out.len();
    for (i, s) in r.samples::<i16>().enumerate() {
        let p = &mut out[i * len / total];
        *p = (*p).max(s?.unsigned_abs());
    }
    Ok(out.into_iter().map(|p| ((f32::from(p) / 32768.0).sqrt() * 255.0) as u8).collect())
}

pub fn read_wav(path: &Path) -> Result<Vec<f32>> {
    let mut r = hound::WavReader::open(path).with_context(|| path.display().to_string())?;
    Ok(r.samples::<i16>().map_while(|s| s.ok()).map(|s| s as f32 / 32768.0).collect())
}

/// Encodes a 48 kHz mono WAV as AAC in an M4A file. `out` appears only when it is complete.
pub fn to_m4a(wav: &Path, out: &Path) -> Result<()> {
    let tmp = out.with_extension("part.m4a");
    encode(wav, &tmp).and_then(|_| Ok(std::fs::rename(&tmp, out)?)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(target_os = "macos")]
fn encode(wav: &Path, out: &Path) -> Result<()> {
    let r = std::process::Command::new("/usr/bin/afconvert")
        .args(["-f", "m4af", "-d", "aac", "-b", "96000"])
        .arg(wav)
        .arg(out)
        .output()?;
    ensure!(r.status.success(), "afconvert: {}", String::from_utf8_lossy(&r.stderr));
    Ok(())
}

#[cfg(target_os = "android")]
fn encode(wav: &Path, out: &Path) -> Result<()> {
    crate::android::call("encode", &[&wav.to_string_lossy(), &out.to_string_lossy()]).map(drop)
}

#[cfg(windows)]
fn encode(wav: &Path, out: &Path) -> Result<()> {
    use windows::{
        Win32::{Media::MediaFoundation::*, System::Com::*},
        core::HSTRING,
    };
    let mut r = hound::WavReader::open(wav)?;
    ensure!(r.spec().sample_rate as usize == HI && r.spec().channels == 1, "unexpected recording format");
    let wav_samples = r.samples::<i16>();
    // SAFETY: Media Foundation calls on objects owned here; buffers are locked for exactly the bytes written
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let result = (|| -> Result<()> {
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(out.as_os_str()), None, None)?;
            let kind = |sub: &windows::core::GUID| -> windows::core::Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, HI as u32)?;
                t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                Ok(t)
            };
            let aac = kind(&MFAudioFormat_AAC)?;
            aac.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 12_000)?;
            let stream = writer.AddStream(&aac)?;
            let pcm = kind(&MFAudioFormat_PCM)?;
            pcm.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2)?;
            pcm.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, HI as u32 * 2)?;
            writer.SetInputMediaType(stream, &pcm, None)?;
            writer.BeginWriting()?;
            let mut at = 0i64;
            let mut block: Vec<i16> = Vec::with_capacity(HI);
            let mut samples = wav_samples.map_while(|s| s.ok()).peekable();
            while samples.peek().is_some() {
                block.clear();
                block.extend(samples.by_ref().take(HI));
                let bytes = block.len() * 2;
                let buf = MFCreateMemoryBuffer(bytes as u32)?;
                let mut p = std::ptr::null_mut();
                buf.Lock(&mut p, None, None)?;
                std::ptr::copy_nonoverlapping(block.as_ptr().cast::<u8>(), p, bytes);
                buf.Unlock()?;
                buf.SetCurrentLength(bytes as u32)?;
                let s = MFCreateSample()?;
                s.AddBuffer(&buf)?;
                let len = block.len() as i64 * 10_000_000 / HI as i64;
                s.SetSampleTime(at)?;
                s.SetSampleDuration(len)?;
                writer.WriteSample(stream, &s)?;
                at += len;
            }
            writer.Finalize()?;
            Ok(())
        })();
        let _ = MFShutdown();
        result
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn m4a_is_written_and_small() {
        let dir = std::env::temp_dir().join("tiny-parley-archive-test");
        std::fs::create_dir_all(&dir).unwrap();
        let (wav, m4a) = (dir.join("a.wav"), dir.join("Âm thanh.m4a"));
        let mut w = Wav::create(&wav, HI).unwrap();
        let x: Vec<f32> = (0..HI * 5).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        w.write(&x).unwrap();
        w.finish().unwrap();
        to_m4a(&wav, &m4a).unwrap();
        let n = std::fs::metadata(&m4a).unwrap().len();
        assert!((20_000..120_000).contains(&n), "{n}");
        assert_eq!(&std::fs::read(&m4a).unwrap()[4..8], b"ftyp");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
