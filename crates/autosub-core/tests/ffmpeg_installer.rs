use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use autosub_core::{
    CancellationToken, CoreError, FfmpegArchiveKind, FfmpegDownloadSpec, FfmpegInstaller,
    FfmpegMediaDecoder, ProgressEvent,
};

fn temp_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "autosub-ffmpeg-install-test-{}-{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn spawn_mock_http_server(payload: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut req_buf = [0u8; 1024];
            let _ = stream.read(&mut req_buf);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&payload);
            let _ = stream.flush();
        }
    });
    format!("http://{addr}/ffmpeg-archive")
}

fn build_zip_with_ffmpeg(binary_bytes: &[u8]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let options = zip::write::SimpleFileOptions::default();
        let entry_name = if cfg!(windows) {
            "ffmpeg-build/bin/ffmpeg.exe"
        } else {
            "ffmpeg-build/bin/ffmpeg"
        };
        writer.start_file(entry_name, options).unwrap();
        writer.write_all(binary_bytes).unwrap();
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

fn build_tar_xz_with_ffmpeg(binary_bytes: &[u8]) -> Vec<u8> {
    let mut tar_buf = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_buf);
        let mut header = tar::Header::new_gnu();
        header.set_size(binary_bytes.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        let entry_name = if cfg!(windows) {
            "ffmpeg-build/bin/ffmpeg.exe"
        } else {
            "ffmpeg-build/bin/ffmpeg"
        };
        builder
            .append_data(&mut header, entry_name, binary_bytes)
            .unwrap();
        builder.finish().unwrap();
    }
    let mut xz_buf = Vec::new();
    lzma_rs::xz_compress(&mut std::io::Cursor::new(tar_buf), &mut xz_buf).unwrap();
    xz_buf
}

#[test]
fn installer_downloads_extracts_zip_and_decoder_resolves_managed_binary() {
    let dir = temp_test_dir("zip");
    let expected_bin = b"#!/bin/sh\necho fake-ffmpeg\n".to_vec();
    let zip_bytes = build_zip_with_ffmpeg(&expected_bin);
    let url = spawn_mock_http_server(zip_bytes);

    let installer = FfmpegInstaller::with_bin_dir(dir.clone());
    let spec = FfmpegDownloadSpec {
        url,
        archive_kind: FfmpegArchiveKind::Zip,
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let events_cb = Arc::clone(&events);
    let cancel = CancellationToken::new();

    let installed = installer
        .install_from_spec(
            &spec,
            &cancel,
            Some(&move |ev| {
                events_cb.lock().unwrap().push(ev);
            }),
        )
        .expect("install from zip");

    assert_eq!(installed, installer.installed_path());
    assert_eq!(fs::read(&installed).unwrap(), expected_bin);
    assert!(!events.lock().unwrap().is_empty());
    assert!(events
        .lock()
        .unwrap()
        .iter()
        .all(|e| matches!(e, ProgressEvent::InstallingFfmpeg { .. })));

    // Verify FfmpegMediaDecoder discovers the managed binary when not on PATH.
    let decoder = FfmpegMediaDecoder::new(None);
    let resolved = decoder
        .resolve_executable_with_managed(Some(&installed))
        .expect("resolve managed ffmpeg");
    assert_eq!(resolved, installed);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn installer_extracts_tar_xz_archive_atomically() {
    let dir = temp_test_dir("tarxz");
    let expected_bin = b"#!/bin/sh\necho tarxz-ffmpeg\n".to_vec();
    let xz_bytes = build_tar_xz_with_ffmpeg(&expected_bin);
    let url = spawn_mock_http_server(xz_bytes);

    let installer = FfmpegInstaller::with_bin_dir(dir.clone());
    let spec = FfmpegDownloadSpec {
        url,
        archive_kind: FfmpegArchiveKind::TarXz,
    };
    let cancel = CancellationToken::new();
    let installed = installer
        .install_from_spec(&spec, &cancel, None)
        .expect("install from tar.xz");

    assert_eq!(fs::read(&installed).unwrap(), expected_bin);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn installer_cleans_up_temp_files_on_cancellation() {
    let dir = temp_test_dir("cancel");
    let installer = FfmpegInstaller::with_bin_dir(dir.clone());
    let spec = FfmpegDownloadSpec {
        url: "http://127.0.0.1:9/unreachable".to_string(),
        archive_kind: FfmpegArchiveKind::RawBinary,
    };
    let cancel = CancellationToken::new();
    cancel.cancel();

    let err = installer
        .install_from_spec(&spec, &cancel, None)
        .unwrap_err();
    assert!(matches!(err, CoreError::Cancelled));
    assert!(!installer.installed_path().exists());
    if dir.exists() {
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }

    let _ = fs::remove_dir_all(&dir);
}
