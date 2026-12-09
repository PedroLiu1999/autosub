use std::fs;
use std::path::PathBuf;

use autosub_core::{CoreError, FfmpegMediaDecoder, MediaDecoder, MediaSource};

fn temp_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "autosub-ffmpeg-test-{}-{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[cfg(unix)]
static SCRIPT_EXEC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(unix)]
fn write_executable_script(dir: &std::path::Path, name: &str, body: &str) -> PathBuf {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let tmp_path = dir.join(format!(".{name}.tmp.{}", std::process::id()));
    let path = dir.join(name);
    {
        let mut file = fs::File::create(&tmp_path).expect("create temp script");
        file.write_all(body.as_bytes()).expect("write script");
        file.sync_all().expect("sync script");
    }
    let mut perms = fs::metadata(&tmp_path).expect("metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&tmp_path, perms).expect("chmod +x");
    fs::rename(&tmp_path, &path).expect("rename script");
    path
}

#[test]
fn missing_explicit_ffmpeg_path_returns_actionable_error() {
    let dir = temp_test_dir("missing-explicit");
    let media = dir.join("clip.mp4");
    fs::write(&media, b"fake").expect("write media");

    let missing_ffmpeg = dir.join("no-such-ffmpeg");
    let decoder = FfmpegMediaDecoder::new(Some(missing_ffmpeg));
    let err = decoder.decode(&MediaSource::new(&media), 0).unwrap_err();

    match err {
        CoreError::FfmpegNotFound(msg) => {
            assert!(
                msg.contains("--ffmpeg-path"),
                "missing --ffmpeg-path hint: {msg}"
            );
            assert!(msg.contains("ffmpeg"), "missing ffmpeg mention: {msg}");
        }
        other => panic!("expected FfmpegNotFound, got {other:?}"),
    }

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn explicit_ffmpeg_decodes_16khz_mono_f32_pcm_and_passes_audio_track() {
    let _guard = SCRIPT_EXEC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("fake-ffmpeg-pcm");
    let media = dir.join("multi_track.mkv");
    fs::write(&media, b"fake").expect("write media");

    // Fake ffmpeg script: verifies `-map 0:a:1`, `-ac 1`, `-ar 16000`, `-f f32le` and emits 2 f32 samples.
    let script = write_executable_script(
        &dir,
        "fake-ffmpeg",
        r#"#!/bin/sh
args="$*"
case "$args" in
  *"-map 0:a:1"*"-ac 1"*"-ar 16000"*"-f f32le"*)
    printf '\000\000\200\077\000\000\000\300'
    exit 0
    ;;
  *)
    echo "unexpected args: $args" >&2
    exit 1
    ;;
esac
"#,
    );

    let decoder = FfmpegMediaDecoder::new(Some(script));
    let stream = decoder
        .decode(&MediaSource::new(&media), 1)
        .expect("decode succeeds");
    assert_eq!(stream.sample_rate, 16_000);
    assert_eq!(stream.stream_index, 1);
    assert_eq!(stream.samples, vec![1.0_f32, -2.0_f32]);

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn invalid_audio_track_surfaces_clear_stream_index_error() {
    let _guard = SCRIPT_EXEC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_test_dir("invalid-track");
    let media = dir.join("single_track.mp4");
    fs::write(&media, b"fake").expect("write media");

    let script = write_executable_script(
        &dir,
        "fake-ffmpeg-bad-stream",
        r#"#!/bin/sh
echo "Stream map '0:a:5' matches no streams." >&2
exit 1
"#,
    );

    let decoder = FfmpegMediaDecoder::new(Some(script));
    let err = decoder.decode(&MediaSource::new(&media), 5).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("5"),
        "error should mention stream index 5: {msg}"
    );
    assert!(
        msg.contains("--audio-track"),
        "error should hint --audio-track: {msg}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "requires local ffmpeg binary installed on PATH"]
fn smoke_test_real_ffmpeg_decodes_generated_wav() {
    let dir = temp_test_dir("real-ffmpeg-smoke");
    let wav = dir.join("tone.wav");

    // Generate a 0.2s 440Hz sine wave using ffmpeg itself.
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=0.2",
            wav.to_str().unwrap(),
        ])
        .status()
        .expect("run ffmpeg to generate fixture");
    assert!(status.success());

    let decoder = FfmpegMediaDecoder::new(None);
    let stream = decoder
        .decode(&MediaSource::new(&wav), 0)
        .expect("real ffmpeg decode");
    assert_eq!(stream.sample_rate, 16_000);
    assert_eq!(stream.stream_index, 0);
    assert!(stream.samples.len() >= 3_000);

    let _ = fs::remove_dir_all(&dir);
}
