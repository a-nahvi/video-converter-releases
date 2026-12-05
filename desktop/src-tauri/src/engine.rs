use crate::language::Language;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::thread;
use std::time::Duration;

pub(crate) const PLAYLIST: &str = "playlist.m3u8";
pub(crate) const STAGED_KEY: &str = "key.bin";
pub const DEFAULT_MAX_WIDTH: u32 = 1024;
const HLS_EXTENSIONS: &str = "3gp,aac,ac3,avi,bin,eac3,flac,key,m4a,m4s,m4v,mkv,mov,mp2,mp3,mp4,mpeg,mpegts,mpg,oga,ogg,ogv,m3u8,ts,vob,wav";

#[derive(Clone, Copy)]
pub(crate) struct ConversionContext<'a> {
    pub(crate) cancel: &'a AtomicBool,
    pub(crate) language: Language,
}

impl ConversionContext<'_> {
    fn check_cancelled(self) -> Result<(), String> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(self
                .language
                .text("تبدیل لغو شد.", "Conversion was cancelled.")
                .into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Hls,
    Mp4,
    Webm,
}

impl Format {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Hls => "m3u8",
            Self::Mp4 => "mp4",
            Self::Webm => "webm",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    Compact,
    Balanced,
    High,
}

impl Quality {
    fn crf(self, format: Format) -> &'static str {
        match (self, format) {
            (Self::Compact, Format::Webm) => "39",
            (Self::Balanced, Format::Webm) => "32",
            (Self::High, Format::Webm) => "24",
            (Self::Compact, _) => "28",
            (Self::Balanced, _) => "23",
            (Self::High, _) => "18",
        }
    }

    fn audio_bitrate(self) -> u32 {
        match self {
            Self::Compact => 96_000,
            Self::Balanced => 128_000,
            Self::High => 192_000,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub format: Format,
    pub zip: bool,
    pub quality: Quality,
    pub max_height: Option<u32>,
    #[serde(default)]
    pub max_width: Option<u32>,
    pub segment_seconds: u8,
    pub encrypt: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            format: Format::Hls,
            zip: true,
            quality: Quality::Balanced,
            max_height: None,
            max_width: Some(DEFAULT_MAX_WIDTH),
            segment_seconds: 10,
            encrypt: true,
        }
    }
}

impl Settings {
    pub(crate) fn validate_hls(&self, language: Language) -> Result<(), String> {
        if self.format == Format::Hls && !(2..=30).contains(&self.segment_seconds) {
            return Err(language
                .text(
                    "مدت هر قطعهٔ HLS باید بین ۲ تا ۳۰ ثانیه باشد.",
                    "HLS segments must be between 2 and 30 seconds long.",
                )
                .into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub frame_rate: Option<f64>,
    pub video_bitrate: Option<u64>,
    pub has_audio: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SizeEstimate {
    pub minimum_bytes: u64,
    pub maximum_bytes: u64,
}

pub fn estimate_output_size(
    video: &VideoInfo,
    input_bytes: u64,
    settings: &Settings,
) -> Option<SizeEstimate> {
    if !video.duration.is_finite() || video.duration <= 0.0 || video.width == 0 || video.height == 0
    {
        return None;
    }
    let (width, height) = (f64::from(video.width), f64::from(video.height));
    let limit_width = settings.max_width.map_or(1.0, |cap| f64::from(cap) / width);
    let limit_height = settings
        .max_height
        .map_or(1.0, |cap| f64::from(cap) / height);
    let scale = limit_width.min(limit_height).min(1.0);
    let fps = video.frame_rate.unwrap_or(30.0).clamp(1.0, 144.0);
    let quality = match settings.quality {
        Quality::High => 1.55,
        Quality::Balanced => 1.0,
        Quality::Compact => 0.66,
    };
    let codec = if settings.format == Format::Webm {
        0.76
    } else {
        1.0
    };
    let nominal = width * height * scale.powi(2) * fps * 0.045;
    let source = video
        .video_bitrate
        .map(|rate| rate as f64)
        .unwrap_or_else(|| {
            let rate = input_bytes as f64 * 8.0 / video.duration;
            if video.has_audio { rate * 0.85 } else { rate }
        });
    // Use source density as a signal about the material rather than assuming CRF gives a fixed bitrate.
    let scaled_source = (source * scale.powf(1.4)).clamp(nominal * 0.18, nominal * 5.0);
    let picture_rate = nominal.powf(0.58) * scaled_source.powf(0.42) * quality * codec;
    let audio_rate = if video.has_audio {
        f64::from(settings.quality.audio_bitrate())
    } else {
        0.0
    };
    let container_overhead = if settings.format == Format::Hls {
        1.06
    } else {
        1.02
    };
    let bytes = |picture_multiple| {
        (video.duration * (picture_rate * picture_multiple + audio_rate) * container_overhead / 8.0
            + 4096.0) as u64
    };
    Some(SizeEstimate {
        minimum_bytes: bytes(0.62),
        maximum_bytes: bytes(1.62),
    })
}

#[cfg(test)]
#[test]
fn estimates_follow_width_and_quality_and_allow_unknown_duration() {
    let mut video = VideoInfo {
        duration: 90.0,
        width: 1920,
        height: 1080,
        frame_rate: Some(30.0),
        video_bitrate: Some(2_500_000),
        has_audio: true,
    };
    let default = Settings::default();
    let bounded = estimate_output_size(&video, 0, &default).unwrap();
    assert!(bounded.minimum_bytes < bounded.maximum_bytes);
    let original = Settings {
        max_width: None,
        ..default.clone()
    };
    assert!(
        bounded.maximum_bytes
            < estimate_output_size(&video, 0, &original)
                .unwrap()
                .maximum_bytes
    );
    let high = Settings {
        quality: Quality::High,
        ..default
    };
    assert!(
        bounded.maximum_bytes
            < estimate_output_size(&video, 0, &high)
                .unwrap()
                .maximum_bytes
    );
    video.duration = 0.0;
    assert!(estimate_output_size(&video, 0, &high).is_none());
}

#[derive(Deserialize)]
struct Probe {
    streams: Vec<Stream>,
    format: Option<Container>,
}

#[derive(Deserialize)]
struct Container {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct Stream {
    codec_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    duration: Option<String>,
    avg_frame_rate: Option<String>,
    bit_rate: Option<String>,
    disposition: Option<StreamDisposition>,
    #[serde(default)]
    side_data_list: Vec<StreamSideData>,
}

#[derive(Deserialize)]
struct StreamDisposition {
    attached_pic: Option<u8>,
}

#[derive(Deserialize)]
struct StreamSideData {
    rotation: Option<i32>,
}

fn tool(executable: &Path) -> Command {
    let mut command = Command::new(executable);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command.stdin(Stdio::null());
    command
}

fn probe_command(ffprobe: &Path, input: &Path) -> Command {
    let mut command = tool(ffprobe);
    command.args([
        "-v",
        "error",
        "-show_entries",
        "stream=codec_type,width,height,duration,avg_frame_rate,bit_rate:stream_disposition=attached_pic:stream_side_data=rotation:format=duration",
        "-of",
        "json",
    ]);
    configure_input(&mut command, input);
    command
}

pub fn probe(ffprobe: &Path, input: &Path, language: Language) -> Result<VideoInfo, String> {
    let output = probe_command(ffprobe, input).output().map_err(|error| {
        language.detail(
            "اجرای FFprobe ممکن نبود.",
            "Could not start FFprobe.",
            error,
        )
    })?;
    parse_probe(output, language)
}

pub fn probe_cancellable(
    ffprobe: &Path,
    input: &Path,
    context: ConversionContext<'_>,
) -> Result<VideoInfo, String> {
    context.check_cancelled()?;
    let language = context.language;
    let mut child = probe_command(ffprobe, input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            language.detail(
                "اجرای FFprobe ممکن نبود.",
                "Could not start FFprobe.",
                error,
            )
        })?;
    let stdout = child.stdout.take().expect("FFprobe uses piped stdout");
    let stderr = child.stderr.take().expect("FFprobe uses piped stderr");
    let output = thread::scope(|scope| {
        let read_stdout = scope.spawn(|| read_probe_pipe(stdout, language));
        let read_stderr = scope.spawn(|| read_probe_pipe(stderr, language));
        let status = wait_cancellable(&mut child, context, || {})?;
        // Drain both streams while the child runs so an error cannot fill a pipe and stall it.
        let stdout = read_stdout
            .join()
            .expect("FFprobe stdout reader panicked")?;
        let stderr = read_stderr
            .join()
            .expect("FFprobe stderr reader panicked")?;
        Ok::<Output, String>(Output {
            status,
            stdout,
            stderr,
        })
    })?;
    context.check_cancelled()?;
    parse_probe(output, language)
}

fn read_probe_pipe(mut pipe: impl Read, language: Language) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    pipe.read_to_end(&mut bytes).map_err(|error| {
        language.detail(
            "خواندن اطلاعات ویدیو ممکن نبود.",
            "Could not read video information.",
            error,
        )
    })?;
    Ok(bytes)
}

fn parse_probe(output: Output, language: Language) -> Result<VideoInfo, String> {
    if !output.status.success() {
        return Err(language.detail(
            "خواندن فایل ویدیو ممکن نبود.",
            "Could not read the video file.",
            String::from_utf8_lossy(&output.stderr).trim(),
        ));
    }

    let details: Probe = serde_json::from_slice(&output.stdout).map_err(|error| {
        language.detail(
            "خواندن اطلاعات ویدیو ممکن نبود.",
            "Could not read video information.",
            error,
        )
    })?;
    let (stream, width, height) = details
        .streams
        .iter()
        .find(|stream| {
            stream.codec_type.as_deref() == Some("video")
                && stream
                    .disposition
                    .as_ref()
                    .and_then(|disposition| disposition.attached_pic)
                    != Some(1)
        })
        .and_then(|stream| Some((stream, stream.width?, stream.height?)))
        .filter(|(_, width, height)| *width > 0 && *height > 0)
        .ok_or(language.text(
            "این فایل تصویر ویدیویی قابل تبدیل ندارد.",
            "This file has no video track to convert.",
        ))?;
    let duration = [
        details
            .format
            .as_ref()
            .and_then(|details| details.duration.as_deref()),
        stream.duration.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter_map(|value| value.parse::<f64>().ok())
    .find(|value| value.is_finite() && *value > 0.0)
    .unwrap_or(0.0);

    let rotation = stream.side_data_list.iter().find_map(|data| data.rotation);
    let (width, height) = match rotation.map(|angle| angle.rem_euclid(180)) {
        Some(90) => (height, width),
        _ => (width, height),
    };
    let frame_rate = stream
        .avg_frame_rate
        .as_deref()
        .and_then(|rate| rate.split_once('/'))
        .and_then(|(numerator, denominator)| {
            Some(numerator.parse::<f64>().ok()? / denominator.parse::<f64>().ok()?)
        })
        .filter(|rate| rate.is_finite() && *rate > 0.0);
    Ok(VideoInfo {
        duration,
        width,
        height,
        frame_rate,
        video_bitrate: stream
            .bit_rate
            .as_deref()
            .and_then(|rate| rate.parse().ok()),
        has_audio: details
            .streams
            .iter()
            .any(|stream| stream.codec_type.as_deref() == Some("audio")),
    })
}

fn candidate_names(stem: &str) -> impl Iterator<Item = String> + '_ {
    (1_u64..).map(move |index| {
        if index == 1 {
            stem.to_owned()
        } else {
            format!("{stem}-{index}")
        }
    })
}

fn output_variants(base: &Path, name: &str, settings: &Settings) -> [PathBuf; 2] {
    let zip = base.join(format!("{name}.zip"));
    let direct = if settings.format == Format::Hls {
        base.join(name)
    } else {
        base.join(format!("{name}.{}", settings.format.extension()))
    };
    if settings.zip {
        [zip, direct]
    } else {
        [direct, zip]
    }
}

fn available(paths: &[PathBuf; 2], is_reserved: impl Fn(&Path) -> bool) -> bool {
    // Keep the corresponding ZIP and unwrapped output names available for safe extraction.
    paths
        .iter()
        .all(|path| !is_reserved(path) && fs::symlink_metadata(path).is_err())
}

pub fn preview_reserved(
    base: &Path,
    stem: &str,
    settings: &Settings,
    is_reserved: impl Fn(&Path) -> bool,
) -> PathBuf {
    let [target, _] = candidate_names(stem)
        .map(|name| output_variants(base, &name, settings))
        .find(|paths| available(paths, &is_reserved))
        .expect("output candidates are unbounded");
    target
}

pub(crate) fn output_path(target: PathBuf, settings: &Settings) -> PathBuf {
    if settings.format == Format::Hls && !settings.zip {
        target.join(PLAYLIST)
    } else {
        target
    }
}

pub(crate) struct StagingDirectory(PathBuf);

impl StagingDirectory {
    pub(crate) fn create(base: &Path, language: Language) -> Result<Self, String> {
        loop {
            let mut random = [0u8; 12];
            getrandom::fill(&mut random).map_err(|error| {
                language.detail(
                    "ساخت پوشهٔ موقت ممکن نبود.",
                    "Could not create the temporary folder.",
                    error,
                )
            })?;
            let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
            let directory = base.join(format!(".video-converter-{suffix}"));
            match fs::create_dir(&directory) {
                Ok(()) => return Ok(Self(directory)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(language.detail(
                        "نوشتن در پوشهٔ خروجی ممکن نبود.",
                        "Could not write to the output folder.",
                        error,
                    ));
                }
            }
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for StagingDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.path());
    }
}

pub fn convert(
    ffmpeg: &Path,
    input: &Path,
    destination_directory: &Path,
    stem: &str,
    settings: &Settings,
    duration: f64,
    context: ConversionContext<'_>,
    progress: impl Fn(u8),
) -> Result<PathBuf, String> {
    context.check_cancelled()?;
    let language = context.language;
    settings.validate_hls(language)?;
    let input = std::path::absolute(input).map_err(|error| {
        language.detail(
            "مسیر ورودی نامعتبر است.",
            "The input path is invalid.",
            error,
        )
    })?;
    let ffmpeg = std::path::absolute(ffmpeg).map_err(|error| {
        language.detail(
            "مسیر FFmpeg نامعتبر است.",
            "The FFmpeg path is invalid.",
            error,
        )
    })?;
    fs::create_dir_all(destination_directory).map_err(|error| {
        language.detail(
            "ساخت پوشهٔ خروجی ممکن نبود.",
            "Could not create the output folder.",
            error,
        )
    })?;
    let staging = StagingDirectory::create(destination_directory, language)?;

    let (relative_output, artifact) = match settings.format {
        Format::Hls => {
            let directory = staging.path().join("hls");
            fs::create_dir(&directory).map_err(|error| {
                language.detail(
                    "ساخت پوشهٔ موقت HLS ممکن نبود.",
                    "Could not create the temporary HLS folder.",
                    error,
                )
            })?;
            (Path::new("hls").join(PLAYLIST), directory)
        }
        format => {
            let file = PathBuf::from(format!("result.{}", format.extension()));
            let artifact = staging.path().join(&file);
            (file, artifact)
        }
    };

    let mut command = tool(&ffmpeg);
    command.current_dir(staging.path());
    configure(&mut command, &input, &relative_output, settings);
    if settings.format == Format::Hls && settings.encrypt {
        prepare_encryption(staging.path(), language)?;
    }

    let log = staging.path().join("ffmpeg.log");
    context.check_cancelled()?;
    run(&mut command, &log, duration, context, &progress)?;
    context.check_cancelled()?;
    let final_path = publish(
        &staging.path().join("output.zip"),
        &artifact,
        destination_directory,
        stem,
        settings,
        context,
    )?;
    progress(100);
    Ok(final_path)
}

fn configure(command: &mut Command, input: &Path, output: &Path, settings: &Settings) {
    command.args([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-progress",
        "pipe:1",
        "-nostats",
        "-n",
    ]);
    configure_input(command, input).args([
        "-map",
        "0:V:0",
        "-map",
        "0:a:0?",
        "-pix_fmt",
        "yuv420p",
        "-b:a",
        &settings.quality.audio_bitrate().to_string(),
    ]);

    // Keep the displayed aspect ratio and ensure dimensions fit 4:2:0 chroma.
    let scale = if let Some(width) = settings.max_width {
        format!("scale='max(2,trunc(min(iw,{width})/2)*2)':-2")
    } else if let Some(height) = settings.max_height {
        format!("scale=-2:'max(2,trunc(min(ih,{height})/2)*2)'")
    } else {
        "scale='max(2,trunc(iw/2)*2)':'max(2,trunc(ih/2)*2)'".to_owned()
    };
    command.args(["-vf", &scale, "-crf", settings.quality.crf(settings.format)]);

    match settings.format {
        Format::Hls | Format::Mp4 => {
            command.args(["-c:v", "libx264", "-preset", "medium", "-c:a", "aac"]);
        }
        Format::Webm => {
            command.args([
                "-c:v",
                "libvpx-vp9",
                "-b:v",
                "0",
                "-row-mt",
                "1",
                "-cpu-used",
                "3",
                "-c:a",
                "libopus",
            ]);
        }
    }

    match settings.format {
        Format::Hls => {
            let seconds = settings.segment_seconds.to_string();
            let keyframes = format!("expr:gte(t,n_forced*{seconds})");
            command.args([
                "-flags",
                "+cgop",
                "-force_key_frames",
                &keyframes,
                "-f",
                "hls",
                "-hls_time",
                &seconds,
                "-hls_playlist_type",
                "vod",
                "-hls_flags",
                "independent_segments",
                "-hls_segment_filename",
                "hls/segment-%05d.ts",
            ]);
            if settings.encrypt {
                command.args(["-hls_key_info_file", "key-info.txt"]);
            }
        }
        Format::Mp4 => {
            command.args(["-movflags", "+faststart"]);
        }
        Format::Webm => {}
    }
    command.arg(output);
}

fn configure_input<'a>(command: &'a mut Command, input: &Path) -> &'a mut Command {
    command.args(["-protocol_whitelist", "file,crypto,data"]);
    if input
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("m3u8"))
    {
        command.args(["-allowed_extensions", HLS_EXTENSIONS]);
    }
    command.arg("-i").arg(input)
}

fn prepare_encryption(staging: &Path, language: Language) -> Result<(), String> {
    let mut key = [0u8; 16];
    getrandom::fill(&mut key).map_err(|error| {
        language.detail(
            "ساخت کلید HLS ممکن نبود.",
            "Could not generate the HLS key.",
            error,
        )
    })?;
    fs::write(staging.join("hls").join(STAGED_KEY), key)
        .and_then(|()| {
            fs::write(
                staging.join("key-info.txt"),
                format!("{STAGED_KEY}\nhls/{STAGED_KEY}\n"),
            )
        })
        .map_err(|error| {
            language.detail(
                "ذخیرهٔ کلید HLS ممکن نبود.",
                "Could not save the HLS key.",
                error,
            )
        })
}

pub(crate) fn is_hls_segment(name: &str) -> bool {
    name.strip_prefix("segment-")
        .and_then(|name| name.strip_suffix(".ts"))
        .is_some_and(|number| {
            !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
        })
}

fn run(
    command: &mut Command,
    log: &Path,
    duration: f64,
    context: ConversionContext<'_>,
    progress: &impl Fn(u8),
) -> Result<(), String> {
    let language = context.language;
    let stderr = File::create(log).map_err(|error| {
        language.detail(
            "نوشتن گزارش تبدیل ممکن نبود.",
            "Could not write the conversion log.",
            error,
        )
    })?;
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(stderr)
        .spawn()
        .map_err(|error| {
            language.detail("اجرای FFmpeg ممکن نبود.", "Could not start FFmpeg.", error)
        })?;
    let stdout = child
        .stdout
        .take()
        .expect("FFmpeg progress uses piped stdout");
    let current = AtomicU8::new(0);

    let result = thread::scope(|scope| {
        scope.spawn(|| read_progress(stdout, duration, &current));
        let mut last = 0;
        wait_cancellable(&mut child, context, || {
            let value = current.load(Ordering::Relaxed);
            if value > last {
                progress(value);
                last = value;
            }
        })
    })?;

    if !result.success() {
        let details = log_tail(log).unwrap_or_default();
        return Err(language.detail(
            "تبدیل ویدیو انجام نشد.",
            "Video conversion failed.",
            details.trim(),
        ));
    }
    Ok(())
}

fn wait_cancellable(
    child: &mut Child,
    context: ConversionContext<'_>,
    mut poll: impl FnMut(),
) -> Result<ExitStatus, String> {
    let result = loop {
        if let Err(error) = context.check_cancelled() {
            break Err(error);
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(error) => {
                break Err(context.language.detail(
                    "بررسی وضعیت پردازش ممکن نبود.",
                    "Could not check the process status.",
                    error,
                ));
            }
        }
        poll();
        thread::sleep(Duration::from_millis(100));
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn read_progress(stdout: impl Read, duration: f64, current: &AtomicU8) {
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let Some(microseconds) = line
            .strip_prefix("out_time_us=")
            .and_then(|time| time.parse::<i64>().ok())
        else {
            continue;
        };
        if duration.is_finite() && duration > 0.0 {
            let percentage = (microseconds as f64 / 10_000.0 / duration).clamp(0.0, 99.0);
            current.fetch_max(percentage as u8, Ordering::Relaxed);
        }
    }
}

fn log_tail(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(4096)))?;
    let mut contents = Vec::new();
    file.take(4096).read_to_end(&mut contents)?;
    Ok(String::from_utf8_lossy(&contents).into_owned())
}

fn publish(
    zip: &Path,
    artifact: &Path,
    base: &Path,
    stem: &str,
    settings: &Settings,
    context: ConversionContext<'_>,
) -> Result<PathBuf, String> {
    let language = context.language;
    let mut staged_key = STAGED_KEY.to_owned();
    for name in candidate_names(stem) {
        context.check_cancelled()?;
        let paths = output_variants(base, &name, settings);
        if !available(&paths, |_| false) {
            continue;
        }
        let [destination, _] = paths;
        let source = if settings.zip {
            crate::archive::pack(zip, artifact, &name, settings, context).map_err(|error| {
                language.detail(
                    "ساخت فایل ZIP ممکن نبود.",
                    "Could not create the ZIP file.",
                    error,
                )
            })?;
            zip
        } else {
            if settings.format == Format::Hls && settings.encrypt {
                let key = crate::archive::key_name(&name);
                crate::archive::rename_hls_key(artifact, &staged_key, &key, language).map_err(
                    |error| {
                        language.detail(
                            "آماده‌سازی کلید خروجی HLS ممکن نبود.",
                            "Could not prepare the HLS output key.",
                            error,
                        )
                    },
                )?;
                staged_key = key;
            }
            artifact
        };
        context.check_cancelled()?;
        match move_without_overwrite(source, &destination) {
            Ok(()) => return Ok(output_path(destination, settings)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(language.detail(
                    "ذخیرهٔ خروجی ممکن نبود.",
                    "Could not save the output.",
                    error,
                ));
            }
        }
    }
    unreachable!("output candidates are unbounded")
}

#[cfg(windows)]
fn move_without_overwrite(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileW(existing: *const u16, new: *const u16) -> i32;
    }

    let source = fs::canonicalize(source)?;
    let parent = fs::canonicalize(destination.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let target = parent.join(destination.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    let source_utf16: Vec<_> = source.as_os_str().encode_wide().chain([0]).collect();
    let target_utf16: Vec<_> = target.as_os_str().encode_wide().chain([0]).collect();
    // MoveFileW publishes atomically on the same volume and rejects an existing target.
    // The canonicalized paths support extended-length Unicode paths and both buffers are null terminated.
    if unsafe { MoveFileW(source_utf16.as_ptr(), target_utf16.as_ptr()) } != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if fs::symlink_metadata(&target).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    Err(error)
}

#[cfg(target_os = "linux")]
fn move_without_overwrite(source: &Path, destination: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;

    if !source.is_dir() {
        return fs::hard_link(source, destination);
    }
    match renameat_with(CWD, source, CWD, destination, RenameFlags::NOREPLACE) {
        Ok(()) => return Ok(()),
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => {}
        Err(error) => return Err(error.into()),
    }

    // Reserve an empty target on filesystems without the no-replace flag.
    fs::create_dir(destination)?;
    let result = fs::rename(source, destination);
    if result.is_err() {
        let _ = fs::remove_dir(destination);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_never_recommends_overwriting_a_file_or_hls_folder() {
        let directory = StagingDirectory::create(&std::env::temp_dir(), Language::Fa).unwrap();
        fs::create_dir(directory.path().join("lesson")).unwrap();
        fs::write(directory.path().join("lesson.mp4"), "original").unwrap();
        assert_eq!(
            preview_reserved(directory.path(), "lesson", &Settings::default(), |_| false),
            directory.path().join("lesson-2.zip")
        );
        let mp4 = Settings {
            format: Format::Mp4,
            ..Settings::default()
        };
        assert_eq!(
            preview_reserved(directory.path(), "lesson", &mp4, |path| {
                path.file_name().is_some_and(|name| name == "lesson-2.zip")
            }),
            directory.path().join("lesson-3.zip")
        );
    }

    #[test]
    fn publishes_unwrapped_hls_with_the_key_matching_its_available_folder() {
        let directory = StagingDirectory::create(&std::env::temp_dir(), Language::En).unwrap();
        let root = directory.path();
        let staging = StagingDirectory::create(root, Language::En).unwrap();
        let hls = staging.path().join("hls");
        fs::create_dir(&hls).unwrap();
        fs::create_dir(root.join("lesson")).unwrap();
        fs::write(root.join("lesson-2.zip"), "earlier output").unwrap();
        fs::write(
            hls.join(PLAYLIST),
            format!("#EXT-X-KEY:METHOD=AES-128,URI=\"{STAGED_KEY}\"\nsegment-00000.ts\n"),
        )
        .unwrap();
        fs::write(hls.join(STAGED_KEY), [17; 16]).unwrap();
        fs::write(hls.join("segment-00000.ts"), b"segment").unwrap();
        let settings = Settings {
            zip: false,
            ..Settings::default()
        };
        let context = ConversionContext {
            cancel: &AtomicBool::new(false),
            language: Language::En,
        };

        assert_eq!(
            preview_reserved(root, "lesson", &settings, |_| false),
            root.join("lesson-3")
        );
        let playlist = publish(
            &staging.path().join("output.zip"),
            &hls,
            root,
            "lesson",
            &settings,
            context,
        )
        .unwrap();
        assert_eq!(playlist, root.join("lesson-3").join(PLAYLIST));
        assert!(
            fs::read_to_string(&playlist)
                .unwrap()
                .contains("\"lesson-3.key\"")
        );
        let published = playlist.parent().unwrap();
        assert_eq!(fs::read(published.join("lesson-3.key")).unwrap(), [17; 16]);
        assert!(published.join("segment-00000.ts").is_file());
        assert!(!published.join(STAGED_KEY).exists());
        assert!(root.join("lesson").is_dir());
        assert_eq!(
            fs::read_to_string(root.join("lesson-2.zip")).unwrap(),
            "earlier output"
        );
    }

    #[test]
    fn publishing_a_directory_does_not_replace_an_existing_empty_directory() {
        let temporary = StagingDirectory::create(&std::env::temp_dir(), Language::En).unwrap();
        let source = temporary.path().join("staging");
        let destination = temporary.path().join("output");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&destination).unwrap();
        fs::write(source.join(PLAYLIST), b"staged").unwrap();
        let error = move_without_overwrite(&source, &destination).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert!(source.join(PLAYLIST).is_file());
        assert!(!destination.join(PLAYLIST).exists());
    }

    #[test]
    fn progress_uses_microseconds_and_reserves_100_for_published_output() {
        let current = AtomicU8::new(0);
        read_progress(
            &b"out_time_us=500000\nout_time_us=1000000\n"[..],
            2.0,
            &current,
        );
        assert_eq!(current.load(Ordering::Relaxed), 50);
        read_progress(
            &b"out_time_us=2000000\nout_time_us=N/A\n"[..],
            2.0,
            &current,
        );
        assert_eq!(current.load(Ordering::Relaxed), 99);
    }

    #[test]
    fn cancelled_probe_exits_before_trying_to_start_the_subprocess() {
        let cancel = AtomicBool::new(true);
        let result = probe_cancellable(
            Path::new("nonexistent.exe"),
            Path::new("video.mp4"),
            ConversionContext {
                cancel: &cancel,
                language: Language::En,
            },
        );
        assert!(matches!(result, Err(error) if error == "Conversion was cancelled."));
    }
}
