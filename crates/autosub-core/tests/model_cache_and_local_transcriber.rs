use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use autosub_core::{
    CancellationToken, CoreError, LocalTranscriber, ModelManager, ModelPreset, ModelSourceSpec,
    ProgressEvent,
};

fn temp_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "autosub-model-test-{}-{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

fn spawn_mock_http_server(
    payload: Vec<u8>,
    truncate_after: Option<usize>,
) -> (String, Arc<AtomicUsize>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock http");
    let addr = listener.local_addr().expect("local addr");
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);

    let handle = thread::spawn(move || {
        for stream in listener.incoming().take(2) {
            let Ok(mut stream) = stream else {
                break;
            };
            hits_clone.fetch_add(1, Ordering::SeqCst);
            let mut req_buf = [0u8; 1024];
            let _ = stream.read(&mut req_buf);

            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(header.as_bytes());
            if let Some(limit) = truncate_after {
                let _ = stream.write_all(&payload[..limit.min(payload.len())]);
                // Drop connection early to simulate interrupted download!
            } else {
                let _ = stream.write_all(&payload);
            }
            let _ = stream.flush();
            if truncate_after.is_none() {
                break;
            }
        }
    });

    (format!("http://{addr}/model.gguf"), hits, handle)
}

#[test]
fn model_preset_urls_and_filenames_match_cohere_transcribe_2_0() {
    assert_eq!(ModelPreset::Nano.id(), "cohere-transcribe-2.0-nano");
    assert_eq!(
        ModelPreset::Nano.filename(),
        "cohere-transcribe-2.0-nano-Q8_0.gguf"
    );
    assert!(ModelPreset::Nano.download_url().contains(
        "cohere-transcribe-2.0-nano-gguf/resolve/main/cohere-transcribe-2.0-nano-Q8_0.gguf"
    ));

    assert_eq!(ModelPreset::Standard.id(), "cohere-transcribe-2.0");
    assert_eq!(
        ModelPreset::Standard.filename(),
        "cohere-transcribe-2.0-Q8_0.gguf"
    );
    assert!(ModelPreset::Standard
        .download_url()
        .contains("cohere-transcribe-2.0-gguf/resolve/main/cohere-transcribe-2.0-Q8_0.gguf"));
}

#[test]
fn model_download_streams_progress_commits_atomically_and_hits_cache() {
    let dir = temp_test_dir("download-cache-hit");
    let cache_dir = dir.join("cache");
    let payload = b"GGUF_FAKE_MODEL_BYTES_1234567890".to_vec();

    let (url, hits, handle) = spawn_mock_http_server(payload.clone(), None);
    let manager = ModelManager::with_cache_dir(&cache_dir);
    let token = CancellationToken::new();

    let events = Arc::new(Mutex::new(Vec::new()));
    let events_ref = Arc::clone(&events);
    let cb = move |ev: ProgressEvent| {
        events_ref.lock().unwrap().push(ev);
    };

    let target = cache_dir.join(ModelPreset::Nano.filename());
    let first_path = manager
        .ensure_cached_from_url(&url, &target, ModelPreset::Nano.id(), &token, Some(&cb))
        .expect("download succeeds");
    assert_eq!(first_path, target);
    assert_eq!(fs::read(&target).unwrap(), payload);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert!(!events.lock().unwrap().is_empty());

    // Second call must hit cache without making an HTTP request.
    let second_path = manager
        .ensure_cached_from_url(&url, &target, ModelPreset::Nano.id(), &token, None)
        .expect("cache hit succeeds");
    assert_eq!(second_path, target);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // No leftover temp files in cache_dir.
    let entries: Vec<String> = fs::read_dir(&cache_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec![ModelPreset::Nano.filename()]);

    let _ = handle.join();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn interrupted_download_cleans_up_temp_file_without_corrupting_cache() {
    let dir = temp_test_dir("interrupted-download");
    let cache_dir = dir.join("cache");
    let payload = vec![b'A'; 4096];

    // Server declares Content-Length: 4096 but closes after 512 bytes.
    let (url, _hits, _handle) = spawn_mock_http_server(payload, Some(512));
    let manager = ModelManager::with_cache_dir(&cache_dir);
    let token = CancellationToken::new();
    let target = cache_dir.join(ModelPreset::Nano.filename());

    let err = manager
        .ensure_cached_from_url(&url, &target, ModelPreset::Nano.id(), &token, None)
        .unwrap_err();
    assert!(matches!(err, CoreError::ModelDownload(_)));
    assert!(!target.exists(), "partial model must not be committed");

    let entries: Vec<String> = fs::read_dir(&cache_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(entries.is_empty(), "leftover temp files: {entries:?}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn local_model_path_resolves_without_network_access() {
    let dir = temp_test_dir("local-path");
    let model_file = dir.join("custom.gguf");
    fs::write(&model_file, b"custom gguf").unwrap();

    let manager = ModelManager::with_cache_dir(dir.join("unused-cache"));
    let token = CancellationToken::new();
    let resolved = manager
        .resolve_model(
            &ModelSourceSpec::LocalPath(model_file.clone()),
            &token,
            None,
        )
        .expect("local model resolves");
    assert_eq!(resolved, model_file);

    let missing = dir.join("missing.gguf");
    let err = manager
        .resolve_model(&ModelSourceSpec::LocalPath(missing), &token, None)
        .unwrap_err();
    assert!(matches!(err, CoreError::ModelNotFound(_)));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "requires local cohere-transcribe-2.0-nano-Q8_0.gguf weights in cache"]
fn smoke_test_local_transcriber_with_nano_weights() {
    use autosub_core::{SpeechChunk, TranscribeOptions, Transcriber, TranscriptStyle};
    use std::time::Duration;

    let manager = ModelManager::default_for_app().expect("cache dir");
    let token = CancellationToken::new();
    let model_path = manager
        .resolve_model(&ModelSourceSpec::Preset(ModelPreset::Nano), &token, None)
        .expect("model available");

    let transcriber = LocalTranscriber::load(&model_path).expect("load model");
    let chunk = SpeechChunk {
        samples: vec![0.0; 16_000],
        sample_rate: 16_000,
        start_offset: Duration::ZERO,
    };
    let opts = TranscribeOptions {
        language: None,
        style: TranscriptStyle::Clean,
    };
    let transcript = transcriber.transcribe(&chunk, &opts).expect("transcribe");
    assert_eq!(transcript.style, TranscriptStyle::Clean);
}
