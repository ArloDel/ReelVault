use std::{path::Path, process::Stdio, time::Duration};

use serde::Deserialize;
use tokio::process::Command;

use crate::error::{AppError, AppResult};

const LIMIT: Duration = Duration::from_secs(30);
/// Keeps a console window from flashing up for every file.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, PartialEq, Eq)]
pub struct ProbeInfo {
    pub container: Option<String>,
    pub duration_sec: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
}

/// Reads technical details of a video. `bin` is ffprobe. The file is only read.
pub async fn probe(bin: &Path, file: &Path) -> AppResult<ProbeInfo> {
    probe_within(bin, file, LIMIT).await
}

async fn probe_within(bin: &Path, file: &Path, limit: Duration) -> AppResult<ProbeInfo> {
    let output = Command::new(bin)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        // A playlist dressed up as a video must not reach the network.
        .args(["-protocol_whitelist", "file", "-i"])
        .arg(file)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .kill_on_drop(true)
        .output();
    let Ok(output) = tokio::time::timeout(limit, output).await else {
        return Err(AppError::Known {
            code: "PROBE_TIMEOUT",
            message: format!("Reading {} took too long", file.display()),
        });
    };
    let output = output?;
    if !output.status.success() {
        return Err(failed(file, &String::from_utf8_lossy(&output.stderr)));
    }
    parse(&output.stdout, file)
}

fn parse(json: &[u8], file: &Path) -> AppResult<ProbeInfo> {
    let output: Output =
        serde_json::from_slice(json).map_err(|error| failed(file, &error.to_string()))?;
    let video = output
        .streams
        .iter()
        .find(|s| s.codec_type == "video" && s.disposition.attached_pic == 0);
    let audio = output.streams.iter().find(|s| s.codec_type == "audio");
    let duration = output.format.duration.and_then(|d| d.parse::<f64>().ok());
    Ok(ProbeInfo {
        container: output
            .format
            .format_name
            .map(|names| container(&names, file)),
        duration_sec: duration.map(|seconds| seconds.round() as i64),
        width: video.and_then(|s| s.width),
        height: video.and_then(|s| s.height),
        video_codec: video.and_then(|s| s.codec_name.clone()),
        audio_codec: audio.and_then(|s| s.codec_name.clone()),
    })
}

/// ffprobe names every format a demuxer reads, e.g. `mov,mp4,m4a`. The extension picks one.
fn container(names: &str, file: &Path) -> String {
    let extension = file
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let mut names = names.split(',');
    let first = names.clone().next().unwrap_or_default();
    match names.find(|name| *name == extension) {
        Some(name) => name.to_owned(),
        None if first == "matroska" => "mkv".to_owned(),
        None => first.to_owned(),
    }
}

fn failed(file: &Path, reason: &str) -> AppError {
    AppError::Known {
        code: "PROBE_FAILED",
        message: format!("Cannot read {}: {}", file.display(), reason.trim()),
    }
}

#[derive(Deserialize)]
struct Output {
    #[serde(default)]
    streams: Vec<Stream>,
    format: Format,
}

#[derive(Deserialize)]
struct Format {
    format_name: Option<String>,
    duration: Option<String>,
}

#[derive(Deserialize)]
struct Stream {
    #[serde(default)]
    codec_type: String,
    codec_name: Option<String>,
    width: Option<i64>,
    height: Option<i64>,
    #[serde(default)]
    disposition: Disposition,
}

#[derive(Default, Deserialize)]
struct Disposition {
    /// 1 for cover art stored as a video stream.
    #[serde(default)]
    attached_pic: u8,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{io::AsyncReadExt, net::windows::named_pipe::ServerOptions};

    const BIN: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/binaries/ffprobe-x86_64-pc-windows-msvc.exe"
    );
    const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/clip.mkv");

    #[tokio::test]
    async fn reads_a_real_clip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Amélie 千 100%.mkv");
        std::fs::copy(CLIP, &file).unwrap();
        let expected = ProbeInfo {
            container: Some("mkv".into()),
            duration_sec: Some(1),
            width: Some(320),
            height: Some(240),
            video_codec: Some("vp9".into()),
            audio_codec: Some("opus".into()),
        };
        assert_eq!(probe(Path::new(BIN), &file).await.unwrap(), expected);
    }

    #[tokio::test]
    async fn file_that_is_not_a_video_fails() {
        let dir = tempfile::tempdir().unwrap();
        for content in ["just text", ""] {
            let file = dir.path().join("fake.mkv");
            std::fs::write(&file, content).unwrap();
            let error = probe(Path::new(BIN), &file).await.unwrap_err();
            assert_eq!(error.code(), "PROBE_FAILED");
            assert!(!error.to_string().is_empty());
        }
    }

    #[tokio::test]
    async fn stuck_probe_is_stopped() {
        // A pipe nobody writes to blocks ffprobe the way a dying disk does.
        let name = format!(r"\\.\pipe\reelvault-test-{}", uuid::Uuid::new_v4());
        let mut pipe = ServerOptions::new().create(&name).unwrap();
        let limit = Duration::from_secs(1);

        let error = probe_within(Path::new(BIN), Path::new(&name), limit)
            .await
            .unwrap_err();
        assert_eq!(error.code(), "PROBE_TIMEOUT");

        // The pipe breaks once ffprobe is gone.
        pipe.connect().await.ok();
        let read = tokio::time::timeout(Duration::from_secs(5), pipe.read(&mut [0; 1])).await;
        assert!(!matches!(read.expect("ffprobe still runs"), Ok(1..)));
    }

    #[test]
    fn cover_art_is_not_the_video() {
        let json = br#"{"streams": [
            {"codec_type": "video", "codec_name": "mjpeg", "width": 600, "height": 900, "disposition": {"attached_pic": 1}},
            {"codec_type": "video", "codec_name": "h264", "width": 1920, "height": 800, "disposition": {"attached_pic": 0}}
        ], "format": {"format_name": "mov,mp4,m4a,3gp,3g2,mj2", "duration": "8339.6"}}"#;
        let info = parse(json, Path::new("Dune.MP4")).unwrap();
        assert_eq!((info.width, info.height), (Some(1920), Some(800)));
        assert_eq!(info.video_codec.as_deref(), Some("h264"));
        assert_eq!(info.container.as_deref(), Some("mp4"));
        assert_eq!(info.duration_sec, Some(8340));
        assert_eq!(info.audio_codec, None);
    }

    #[test]
    fn missing_details_are_left_empty() {
        let info = parse(br#"{"streams": [], "format": {}}"#, Path::new("a.avi")).unwrap();
        assert_eq!(
            (info.container, info.duration_sec, info.width),
            (None, None, None)
        );
    }
}
