use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

use autosub_cli::{run_batch_with_ffmpeg, CliArgs, CliError};
use autosub_core::{
    CancellationToken, CoreError, FfmpegInstaller, FfmpegMediaDecoder, LocalTranscriber,
    ModelManager, ProgressEvent,
};
use clap::Parser;

fn print_progress(event: ProgressEvent) {
    match event {
        ProgressEvent::InstallingFfmpeg {
            downloaded_bytes,
            total_bytes,
        } => match total_bytes {
            Some(total) if total > 0 => {
                let pct = (downloaded_bytes * 100) / total;
                eprintln!("[ffmpeg] {pct}% ({downloaded_bytes}/{total} bytes)");
            }
            _ => eprintln!("[ffmpeg] {downloaded_bytes} bytes"),
        },
        ProgressEvent::DownloadingModel {
            model,
            downloaded_bytes,
            total_bytes,
        } => match total_bytes {
            Some(total) if total > 0 => {
                let pct = (downloaded_bytes * 100) / total;
                eprintln!("[download] {model}: {pct}% ({downloaded_bytes}/{total} bytes)");
            }
            _ => eprintln!("[download] {model}: {downloaded_bytes} bytes"),
        },
        ProgressEvent::ExtractingAudio { source } => {
            eprintln!("[extract] {}", source.display());
        }
        ProgressEvent::TranscribingChunk {
            source,
            chunk_index,
            total_chunks,
        } => {
            eprintln!(
                "[transcribe] {} (Speech Chunk {chunk_index}/{total_chunks})",
                source.display()
            );
        }
        ProgressEvent::WritingOutputs {
            source,
            output_count,
        } => {
            eprintln!("[write] {} ({output_count} file(s))", source.display());
        }
        ProgressEvent::Completed { source } => {
            eprintln!("[done] {}", source.display());
        }
    }
}

fn main() -> ExitCode {
    let parsed = match CliArgs::try_parse() {
        Ok(args) => args,
        Err(err) => {
            return if err.use_stderr() {
                eprint!("{err}");
                ExitCode::FAILURE
            } else {
                print!("{err}");
                ExitCode::SUCCESS
            };
        }
    };

    let cancel = CancellationToken::new();
    let handler_cancel = cancel.clone();
    let _ = ctrlc::set_handler(move || {
        handler_cancel.cancel();
    });

    if let Err(err) = ensure_ffmpeg_available(&parsed, &cancel) {
        eprintln!("error: {err}");
        return ExitCode::FAILURE;
    }

    let manager = match ModelManager::default_for_app() {
        Ok(m) => m,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::FAILURE;
        }
    };
    let model_path =
        match manager.resolve_model(&parsed.model_spec(), &cancel, Some(&print_progress)) {
            Ok(p) => p,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::FAILURE;
            }
        };
    let transcriber = match LocalTranscriber::load(&model_path) {
        Ok(t) => t,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::FAILURE;
        }
    };

    match run_batch_with_ffmpeg(
        std::env::args_os(),
        &transcriber,
        &cancel,
        Some(&print_progress),
    ) {
        Ok(report) => {
            let mut ok_count = 0usize;
            let mut fail_count = 0usize;
            for item in &report.outcomes {
                match &item.result {
                    Ok(outcome) => {
                        ok_count += 1;
                        let paths: Vec<String> = outcome
                            .outputs
                            .iter()
                            .map(|(_, p)| p.display().to_string())
                            .collect();
                        println!(
                            "OK: {} -> {}",
                            item.source.path().display(),
                            paths.join(", ")
                        );
                    }
                    Err(err) => {
                        fail_count += 1;
                        eprintln!("FAILED: {}: {err}", item.source.path().display());
                    }
                }
            }
            if report.outcomes.len() > 1 {
                eprintln!("Summary: {ok_count} succeeded, {fail_count} failed");
            }
            if fail_count == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(CliError::Clap(err)) => {
            if err.use_stderr() {
                eprint!("{err}");
                ExitCode::FAILURE
            } else {
                print!("{err}");
                ExitCode::SUCCESS
            }
        }
        Err(CliError::Core(err)) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn ensure_ffmpeg_available(parsed: &CliArgs, cancel: &CancellationToken) -> Result<(), CoreError> {
    let decoder = FfmpegMediaDecoder::new(parsed.ffmpeg_path.clone());
    let err = match decoder.resolve_executable() {
        Ok(_) => return Ok(()),
        Err(err) => err,
    };

    if parsed.ffmpeg_path.is_some() {
        return Err(err);
    }

    let installer = FfmpegInstaller::default_for_app()?;
    let should_install = if parsed.install_ffmpeg {
        true
    } else if io::stdin().is_terminal() {
        eprint!(
            "ffmpeg was not found. Download and install ffmpeg locally into {} now? [Y/n] ",
            installer.installed_path().display()
        );
        let _ = io::stderr().flush();
        let mut line = String::new();
        io::stdin()
            .read_line(&mut line)
            .map(|_| {
                let trimmed = line.trim();
                trimmed.is_empty()
                    || trimmed.eq_ignore_ascii_case("y")
                    || trimmed.eq_ignore_ascii_case("yes")
            })
            .unwrap_or(false)
    } else {
        false
    };

    if should_install {
        let installed = installer.install(cancel, Some(&print_progress))?;
        eprintln!("Installed ffmpeg to {}", installed.display());
        Ok(())
    } else {
        Err(err)
    }
}
