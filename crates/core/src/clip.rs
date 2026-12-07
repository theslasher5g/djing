//! Clip Builder: phone video plus the rekordbox WAV into a 9:16 reel (1080 × 1920) with ffmpeg.
//!
//! The phone video gives the picture and the clip length; the sound comes from the WAV, starting
//! at "clip start" plus "audio offset" seconds. An optional title shows for the first 2 seconds,
//! optional subtitles come from a plain text file with timestamps. ffmpeg is started as a separate
//! program with an argument list (no shell). It only reads the two inputs and writes a new file
//! that does not exist yet; it never overwrites anything.

use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::clock::fmt_length;
use crate::config::ReelsConfig;
use crate::error::{Error, Result};
use crate::loudness::wav_error;

pub const WIDTH: u32 = 1080;
pub const HEIGHT: u32 = 1920;
/// The title is shown this long.
pub const TITLE_S: f64 = 2.0;
/// A subtitle without an end time is shown until the next one, at most this long.
pub const CAPTION_MAX_S: f64 = 4.0;
/// Name of the captions file in the temporary work folder.
const CAPTIONS_FILE: &str = "captions.ass";

/// Reads seconds as typed: `0.42`, `-0,2`, `1832`, `30:32`, `1:02:03.5`.
pub fn parse_seconds(text: &str, name: &str) -> Result<f64> {
    let t = text.trim().replace(',', ".");
    if t.is_empty() {
        return Err(Error::Input(format!("Enter a value for {name}.")));
    }
    let bad = || {
        Error::Input(format!(
            "{name} must be seconds (for example 1832 or 0.42) or a time like 30:32."
        ))
    };
    let (neg, body) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t.strip_prefix('+').unwrap_or(&t)),
    };
    let parts: Vec<&str> = body.split(':').collect();
    if parts.len() > 3 || parts.iter().any(|p| p.is_empty()) {
        return Err(bad());
    }
    let mut total = 0.0;
    for (i, p) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        let v: f64 = p.parse().map_err(|_| bad())?;
        if !v.is_finite() || v < 0.0 || (!last && p.contains('.')) {
            return Err(bad());
        }
        if i > 0 && v >= 60.0 {
            return Err(bad());
        }
        total = total * 60.0 + v;
    }
    Ok(if neg { -total } else { total })
}

/// One subtitle, in seconds from the start of the clip.
#[derive(Debug, Clone, PartialEq)]
pub struct Caption {
    pub start_s: f64,
    pub end_s: f64,
    pub text: String,
}

/// Parses a subtitle file: one subtitle per line, `0:05 Text` or `0:05-0:08 Text`. Times count
/// from the start of the clip. Empty lines and lines starting with `#` are skipped. Without an end
/// time a subtitle lasts until the next one, at most [`CAPTION_MAX_S`].
pub fn parse_subtitles(text: &str) -> Result<Vec<Caption>> {
    let mut out: Vec<(usize, f64, Option<f64>, String)> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line_no = n + 1;
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (time, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let err = |what: &str| Error::Input(format!("Subtitles, line {line_no}: {what}"));
        let (a, b) = match time.split_once('-') {
            Some((a, b)) if !a.is_empty() => (a, Some(b)),
            _ => (time, None),
        };
        let start = parse_seconds(a, "the time")
            .ok()
            .filter(|v| *v >= 0.0)
            .ok_or_else(|| {
                err(&format!(
                    "\"{line}\" does not start with a time like 0:05 or 0:05-0:08."
                ))
            })?;
        let end = match b {
            Some(b) => Some(
                parse_seconds(b, "the end time")
                    .ok()
                    .filter(|e| *e > start)
                    .ok_or_else(|| err("the end time must be a time after the start."))?,
            ),
            None => None,
        };
        let text = rest.trim();
        if text.is_empty() {
            return Err(err("there is no text after the time."));
        }
        out.push((line_no, start, end, text.to_string()));
    }
    out.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let starts: Vec<f64> = out.iter().map(|c| c.1).collect();
    Ok(out
        .into_iter()
        .enumerate()
        .map(|(i, (_, start, end, text))| {
            let end = end.unwrap_or_else(|| {
                let next = starts
                    .iter()
                    .skip(i + 1)
                    .copied()
                    .find(|s| *s > start)
                    .unwrap_or(f64::INFINITY);
                (start + CAPTION_MAX_S).min(next)
            });
            Caption {
                start_s: start,
                end_s: end,
                text,
            }
        })
        .collect())
}

/// ASS time: `0:00:02.00`.
fn ass_time(s: f64) -> String {
    let cs = (s.max(0.0) * 100.0).round() as u64;
    format!(
        "{}:{:02}:{:02}.{:02}",
        cs / 360_000,
        (cs / 6000) % 60,
        (cs / 100) % 60,
        cs % 100
    )
}

/// Text for an ASS line: braces and backslashes would start style codes, so they are replaced.
fn ass_text(s: &str) -> String {
    s.replace('\\', "/").replace('{', "(").replace('}', ")")
}

/// The captions file (Advanced SubStation Alpha) for the title and the subtitles.
pub fn ass_document(title: &str, captions: &[Caption]) -> String {
    let mut out = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {WIDTH}\nPlayResY: {HEIGHT}\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Title,Arial,92,&H00FFFFFF,&H00FFFFFF,&H00000000,&H80000000,-1,0,0,0,100,100,0,0,1,6,0,8,90,90,380,1\n\
         Style: Caption,Arial,64,&H00FFFFFF,&H00FFFFFF,&H00000000,&H80000000,-1,0,0,0,100,100,0,0,1,5,0,2,90,90,360,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    );
    let title = title.trim();
    if !title.is_empty() {
        out.push_str(&format!(
            "Dialogue: 1,{},{},Title,,0,0,0,,{{\\fad(150,250)}}{}\n",
            ass_time(0.0),
            ass_time(TITLE_S),
            ass_text(title)
        ));
    }
    for c in captions {
        out.push_str(&format!(
            "Dialogue: 0,{},{},Caption,,0,0,0,,{}\n",
            ass_time(c.start_s),
            ass_time(c.end_s),
            ass_text(&c.text)
        ));
    }
    out
}

/// What to build.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipRequest {
    pub video: PathBuf,
    pub audio: PathBuf,
    /// Added to `start_s`; positive if the sound of the phone video is late.
    pub offset_s: f64,
    /// Where the phone video starts in the recording, in seconds.
    pub start_s: f64,
    pub title: String,
    pub subtitles: Option<PathBuf>,
    /// Output file; by default `<video name>-reel.mp4` next to the video.
    pub out: Option<PathBuf>,
}

impl ClipRequest {
    /// Reads the form fields of the page.
    pub fn from_fields(
        video: &str,
        audio: &str,
        offset: &str,
        start: &str,
        title: &str,
        subtitles: &str,
    ) -> Result<Self> {
        let path = |s: &str, what: &str| -> Result<PathBuf> {
            let s = s.trim().trim_matches('"');
            if s.is_empty() {
                Err(Error::Input(format!("Choose the {what} first.")))
            } else {
                Ok(PathBuf::from(s))
            }
        };
        let offset = if offset.trim().is_empty() {
            0.0
        } else {
            parse_seconds(offset, "Audio offset")?
        };
        let subs = subtitles.trim().trim_matches('"');
        Ok(Self {
            video: path(video, "phone video")?,
            audio: path(audio, "recording (WAV)")?,
            offset_s: offset,
            start_s: parse_seconds(start, "Clip start")?,
            title: title.trim().to_string(),
            subtitles: (!subs.is_empty()).then(|| PathBuf::from(subs)),
            out: None,
        })
    }

    /// Where the sound starts in the recording.
    pub fn audio_start(&self) -> f64 {
        self.start_s + self.offset_s
    }
}

/// `<stem>-reel.mp4` next to the video; `-reel-2.mp4`, `-reel-3.mp4`, … if that exists.
pub fn default_output(video: &Path) -> PathBuf {
    let stem = video
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clip".into());
    let dir = video.parent().unwrap_or(Path::new("."));
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{stem}-reel.mp4")
        } else {
            format!("{stem}-reel-{n}.mp4")
        };
        let p = dir.join(name);
        if !p.exists() {
            return p;
        }
        n += 1;
    }
}

/// Checks the request and returns the output path, the captions file content (if any) and the
/// recording length in seconds.
pub fn prepare(req: &ClipRequest) -> Result<(PathBuf, Option<String>, f64)> {
    if !req.video.is_file() {
        return Err(Error::Input(format!(
            "The phone video {} does not exist.",
            req.video.display()
        )));
    }
    if !req.audio.is_file() {
        return Err(Error::Input(format!(
            "The recording {} does not exist.",
            req.audio.display()
        )));
    }
    let reader = hound::WavReader::open(&req.audio).map_err(|e| wav_error(&req.audio, e))?;
    let spec = reader.spec();
    let length = f64::from(reader.duration()) / f64::from(spec.sample_rate.max(1));
    let start = req.audio_start();
    if start < 0.0 {
        return Err(Error::Input(
            "Clip start plus audio offset is below 0. Use a later clip start or a smaller offset."
                .into(),
        ));
    }
    if start >= length {
        return Err(Error::Input(format!(
            "Clip start ({}) is after the end of the recording ({}).",
            fmt_length(start),
            fmt_length(length)
        )));
    }
    let captions = match &req.subtitles {
        Some(p) => {
            let text = std::fs::read_to_string(p).map_err(|e| Error::Read {
                path: p.clone(),
                source: e,
            })?;
            parse_subtitles(&text)?
        }
        None => Vec::new(),
    };
    let ass = (!req.title.trim().is_empty() || !captions.is_empty())
        .then(|| ass_document(&req.title, &captions));
    let out = match &req.out {
        Some(o) => {
            if o.exists() {
                return Err(Error::Input(format!(
                    "{} already exists. Choose another name; the Clip Builder never overwrites files.",
                    o.display()
                )));
            }
            o.clone()
        }
        None => default_output(&req.video),
    };
    let same = |a: &Path, b: &Path| match (std::path::absolute(a), std::path::absolute(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    if same(&out, &req.video) || same(&out, &req.audio) {
        return Err(Error::Input(
            "The output file must not be one of the input files.".into(),
        ));
    }
    let ext_ok = out
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mp4"));
    if !ext_ok {
        return Err(Error::Input("The output file must end in .mp4.".into()));
    }
    Ok((out, ass, length))
}

/// The ffmpeg arguments. Paths must be absolute when ffmpeg runs in the captions folder.
pub fn ffmpeg_args(req: &ClipRequest, out: &Path, captions: bool) -> Vec<OsString> {
    let mut vf = format!(
        "scale={WIDTH}:{HEIGHT}:force_original_aspect_ratio=increase,crop={WIDTH}:{HEIGHT},setsar=1"
    );
    if captions {
        vf.push_str(&format!(",subtitles={CAPTIONS_FILE}"));
    }
    let mut a: Vec<OsString> = Vec::new();
    let mut s = |v: &str| a.push(v.into());
    for v in ["-hide_banner", "-nostdin", "-n", "-i"] {
        s(v);
    }
    a.push(req.video.clone().into_os_string());
    a.push("-ss".into());
    a.push(format!("{:.3}", req.audio_start()).into());
    a.push("-i".into());
    a.push(req.audio.clone().into_os_string());
    for v in [
        "-map",
        "0:v:0",
        "-map",
        "1:a:0",
        "-vf",
        &vf,
        "-c:v",
        "libx264",
        "-preset",
        "medium",
        "-crf",
        "20",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-b:a",
        "256k",
        "-ar",
        "48000",
        "-shortest",
        "-movflags",
        "+faststart",
        "-progress",
        "pipe:1",
        "-nostats",
    ] {
        a.push(v.into());
    }
    a.push(out.as_os_str().to_owned());
    a
}

fn command(program: &OsString) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        // No console window flashing up when started from the app.
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Finds ffmpeg: `[reels] ffmpeg` in dj.toml, else `ffmpeg(.exe)` next to the program, else PATH.
pub fn find_ffmpeg(cfg: &ReelsConfig) -> Result<OsString> {
    let mut tries: Vec<OsString> = Vec::new();
    if cfg.ffmpeg.trim() != "ffmpeg" && !cfg.ffmpeg.trim().is_empty() {
        tries.push(cfg.ffmpeg.trim().into());
    } else {
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
        {
            let local = dir.join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            });
            if local.is_file() {
                tries.push(local.into_os_string());
            }
        }
        tries.push("ffmpeg".into());
    }
    for p in &tries {
        if let Ok(o) = command(p).arg("-version").stdin(Stdio::null()).output()
            && o.status.success()
        {
            return Ok(p.clone());
        }
    }
    Err(Error::Input(format!(
        "ffmpeg was not found ({}). Install it (on Windows: `winget install Gyan.FFmpeg`, then restart the toolbox) or set the full path in dj.toml under [reels] ffmpeg = \"C:\\\\ffmpeg\\\\bin\\\\ffmpeg.exe\".",
        tries
            .iter()
            .map(|t| t.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(", ")
    )))
}

/// Reads "Duration: 00:00:15.23" from an ffmpeg log line.
fn parse_duration(line: &str) -> Option<f64> {
    let rest = line.trim().strip_prefix("Duration:")?.trim();
    let time = rest.split(',').next()?.trim();
    parse_seconds(time, "Duration").ok()
}

/// Temporary work folder, removed when dropped.
struct WorkDir(PathBuf);

impl WorkDir {
    fn new() -> Result<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!("kovar-reel-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p).map_err(|e| Error::Write {
            path: p.clone(),
            source: e,
        })?;
        Ok(Self(p))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        // Best effort: a leftover folder in the temp directory is harmless.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Builds the clip and returns the output file. `progress` gets the share done (0.0–1.0).
pub fn build(
    req: &ClipRequest,
    cfg: &ReelsConfig,
    progress: &mut dyn FnMut(f32),
) -> Result<PathBuf> {
    let (out, ass, _) = prepare(req)?;
    let ffmpeg = find_ffmpeg(cfg)?;
    let abs = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let req_abs = ClipRequest {
        video: abs(&req.video),
        audio: abs(&req.audio),
        ..req.clone()
    };
    let out = abs(&out);
    let work = WorkDir::new()?;
    if let Some(ass) = &ass {
        let p = work.0.join(CAPTIONS_FILE);
        std::fs::write(&p, ass).map_err(|e| Error::Write { path: p, source: e })?;
    }
    let mut child = command(&ffmpeg)
        .args(ffmpeg_args(&req_abs, &out, ass.is_some()))
        .current_dir(&work.0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Input(format!("Could not start ffmpeg: {e}")))?;

    // ffmpeg logs to stderr (the input durations and errors) and reports progress on stdout.
    let duration: Arc<Mutex<Option<f64>>> = Arc::new(Mutex::new(None));
    let log: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let reader = child.stderr.take().map(|stderr| {
        let (duration, log) = (Arc::clone(&duration), Arc::clone(&log));
        std::thread::spawn(move || {
            for line in BufReader::new(stderr)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if let Ok(mut d) = duration.lock()
                    && d.is_none()
                {
                    *d = parse_duration(&line);
                }
                if let Ok(mut l) = log.lock() {
                    l.push(line);
                    if l.len() > 40 {
                        l.remove(0);
                    }
                }
            }
        })
    });
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout)
            .lines()
            .map_while(std::result::Result::ok)
        {
            let us = line
                .strip_prefix("out_time_us=")
                .or_else(|| line.strip_prefix("out_time_ms="))
                .and_then(|v| v.trim().parse::<f64>().ok());
            let total = duration.lock().ok().and_then(|d| *d);
            if let (Some(us), Some(total)) = (us, total)
                && total > 0.0
            {
                progress(((us / 1_000_000.0) / total).clamp(0.0, 1.0) as f32);
            }
        }
    }
    let status = child
        .wait()
        .map_err(|e| Error::Input(format!("ffmpeg did not finish: {e}")))?;
    if let Some(r) = reader {
        let _ = r.join();
    }
    if !status.success() {
        let lines = log.lock().map(|l| l.clone()).unwrap_or_default();
        let detail = lines
            .iter()
            .rev()
            .map(|l| l.trim())
            .find(|l| {
                !l.is_empty() && !l.starts_with("[out#") && !l.starts_with("Conversion failed")
            })
            .unwrap_or("no details");
        return Err(Error::Input(format!(
            "ffmpeg could not build the clip: {detail}"
        )));
    }
    progress(1.0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds() {
        assert_eq!(parse_seconds("0.42", "x").unwrap(), 0.42);
        assert_eq!(parse_seconds("-0,2", "x").unwrap(), -0.2);
        assert_eq!(parse_seconds("1832", "x").unwrap(), 1832.0);
        assert_eq!(parse_seconds("30:32", "x").unwrap(), 1832.0);
        assert_eq!(parse_seconds("1:02:03.5", "x").unwrap(), 3723.5);
        assert!(parse_seconds("30:75", "x").is_err());
        assert!(parse_seconds("1.5:00", "x").is_err());
        assert!(parse_seconds("abc", "x").is_err());
        assert!(parse_seconds("1::2", "x").is_err());
        let e = parse_seconds(" ", "Clip start").unwrap_err().to_string();
        assert!(e.contains("Enter a value for Clip start"), "{e}");
    }

    #[test]
    fn subtitles() {
        let c = parse_subtitles(
            "\u{feff}# my clip\n0:01 Bass swap\n\n0:03-0:04.5 On the drop\n0:10 Last one\n",
        )
        .unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!((c[0].start_s, c[0].end_s), (1.0, 3.0), "until the next one");
        assert_eq!((c[1].start_s, c[1].end_s), (3.0, 4.5));
        assert_eq!((c[2].start_s, c[2].end_s), (10.0, 14.0), "at most 4 s");
        assert_eq!(c[2].text, "Last one");

        let e = parse_subtitles("0:01 ok\nhello there")
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("line 2") && e.contains("does not start with a time"),
            "{e}"
        );
        let e = parse_subtitles("0:05-0:02 back").unwrap_err().to_string();
        assert!(e.contains("end time"), "{e}");
        let e = parse_subtitles("0:05").unwrap_err().to_string();
        assert!(e.contains("no text"), "{e}");
        assert!(parse_subtitles("").unwrap().is_empty());
    }

    #[test]
    fn captions_file() {
        let doc = ass_document(
            "Bass swap {on} the drop",
            &[Caption {
                start_s: 61.5,
                end_s: 63.0,
                text: "a\\b".into(),
            }],
        );
        assert!(doc.contains("PlayResX: 1080\nPlayResY: 1920"));
        assert!(doc.contains(
            "Dialogue: 1,0:00:00.00,0:00:02.00,Title,,0,0,0,,{\\fad(150,250)}Bass swap (on) the drop"
        ));
        assert!(doc.contains("Dialogue: 0,0:01:01.50,0:01:03.00,Caption,,0,0,0,,a/b"));
        assert!(!ass_document("  ", &[]).contains("Dialogue"));
    }

    fn wav(path: &Path, secs: u32) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for _ in 0..secs * 8000 {
            w.write_sample(0_i16).unwrap();
        }
        w.finalize().unwrap();
    }

    #[test]
    fn requests_are_checked() {
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("PXL_clip.mp4");
        std::fs::write(&video, b"not really a video").unwrap();
        let audio = dir.path().join("set.wav");
        wav(&audio, 10);
        let v = video.to_string_lossy().into_owned();
        let a = audio.to_string_lossy().into_owned();

        let req = ClipRequest::from_fields(&v, &a, "0.42", "5", " Drop ", "").unwrap();
        assert_eq!(req.title, "Drop");
        assert!((req.audio_start() - 5.42).abs() < 1e-9);
        let (out, ass, len) = prepare(&req).unwrap();
        assert_eq!(out, dir.path().join("PXL_clip-reel.mp4"));
        assert!(ass.unwrap().contains("Drop"));
        assert_eq!(len, 10.0);

        // An existing output gets the next free name.
        std::fs::write(&out, b"x").unwrap();
        assert_eq!(
            default_output(&video),
            dir.path().join("PXL_clip-reel-2.mp4")
        );

        let args = ffmpeg_args(&req, &out, true);
        let args: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"-n".to_string()), "never overwrite");
        let ss = args.iter().position(|a| a == "-ss").unwrap();
        assert_eq!(args[ss + 1], "5.420");
        assert_eq!(args[ss + 3], a);
        assert!(
            args.iter()
                .any(|a| a.contains("crop=1080:1920") && a.ends_with("subtitles=captions.ass"))
        );

        let no_title = ClipRequest::from_fields(&v, &a, "", "0:05", "", "").unwrap();
        assert!(prepare(&no_title).unwrap().1.is_none());

        let err = |r: Result<ClipRequest>| match r.and_then(|r| prepare(&r).map(|_| ())) {
            Err(e) => e.to_string(),
            Ok(()) => String::new(),
        };
        assert!(err(ClipRequest::from_fields("", &a, "", "1", "", "")).contains("phone video"));
        assert!(err(ClipRequest::from_fields(&v, &a, "", "12", "", "")).contains("after the end"));
        assert!(err(ClipRequest::from_fields(&v, &a, "-2", "1", "", "")).contains("below 0"));
        let missing = dir.path().join("nope.wav").to_string_lossy().into_owned();
        assert!(
            err(ClipRequest::from_fields(&v, &missing, "", "1", "", "")).contains("does not exist")
        );
        let mut r = ClipRequest::from_fields(&v, &a, "", "1", "", "").unwrap();
        r.out = Some(audio.clone());
        assert!(
            prepare(&r)
                .unwrap_err()
                .to_string()
                .contains("already exists")
        );
        r.out = Some(dir.path().join("x.mov"));
        assert!(prepare(&r).unwrap_err().to_string().contains(".mp4"));

        // A broken subtitle file names the line.
        let subs = dir.path().join("subs.txt");
        std::fs::write(&subs, "0:01 fine\noops\n").unwrap();
        let s = subs.to_string_lossy().into_owned();
        assert!(err(ClipRequest::from_fields(&v, &a, "", "1", "", &s)).contains("line 2"));
    }

    #[test]
    fn duration_line() {
        assert_eq!(
            parse_duration("  Duration: 00:00:15.23, start: 0.000000, bitrate: 17000 kb/s"),
            Some(15.23)
        );
        assert_eq!(parse_duration("Stream #0:0"), None);
    }

    #[test]
    fn missing_ffmpeg_is_explained() {
        let cfg = ReelsConfig {
            ffmpeg: "/no/such/ffmpeg-binary".into(),
            ..ReelsConfig::default()
        };
        let e = find_ffmpeg(&cfg).unwrap_err().to_string();
        assert!(
            e.contains("ffmpeg was not found") && e.contains("winget"),
            "{e}"
        );
    }

    /// End to end with a real ffmpeg; skipped where ffmpeg is not installed.
    #[test]
    fn builds_a_clip_with_ffmpeg() {
        let cfg = ReelsConfig::default();
        let Ok(ffmpeg) = find_ffmpeg(&cfg) else {
            eprintln!("ffmpeg not installed, skipping");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("phone clip.mp4");
        let made = Command::new(&ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=size=640x360:rate=30:duration=3")
            .args(["-pix_fmt", "yuv420p"])
            .arg(&video)
            .status()
            .unwrap();
        assert!(made.success());
        let audio = dir.path().join("set.wav");
        wav(&audio, 20);
        let subs = dir.path().join("subs.txt");
        std::fs::write(&subs, "0:01 Bass swap\n").unwrap();
        let req = ClipRequest::from_fields(
            &video.to_string_lossy(),
            &audio.to_string_lossy(),
            "0.5",
            "4",
            "On the drop",
            &subs.to_string_lossy(),
        )
        .unwrap();
        let mut last = 0.0;
        let out = build(&req, &cfg, &mut |f| last = f).unwrap();
        assert_eq!(last, 1.0);
        assert!(out.is_file());
        assert!(out.ends_with("phone clip-reel.mp4"));
        // Check size and length with ffmpeg's own report.
        let probe = Command::new(&ffmpeg).arg("-i").arg(&out).output().unwrap();
        let log = String::from_utf8_lossy(&probe.stderr);
        assert!(log.contains("1080x1920"), "{log}");
        let d = log.lines().find_map(parse_duration).unwrap();
        assert!((d - 3.0).abs() < 0.2, "{d}");
        // Inputs are unchanged and the output is never overwritten.
        let second = build(&req, &cfg, &mut |_| {}).unwrap();
        assert!(second.ends_with("phone clip-reel-2.mp4"));
    }
}
