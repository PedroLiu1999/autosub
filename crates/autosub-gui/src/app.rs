use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, Color32, ColorImage, CornerRadius, FontId, RichText, Stroke, Vec2};

use crate::controller::{DefaultLocalBackend, GuiController, SUPPORTED_LANGUAGES};
use crate::file_dialog::{
    is_wsl, normalize_user_path, should_use_builtin_picker, BuiltInFilePicker, FilePickerPurpose,
};
use crate::settings::GuiModelPreset;

const APP_ICON_PNG: &[u8] =
    include_bytes!("../../../design/logo/kit/exports/symbol/autosub-symbol-app-icon-512.png");
const HORIZONTAL_LOCKUP_PNG: &[u8] =
    include_bytes!("../../../design/logo/kit/exports/horizontal/autosub-horizontal-white-1200.png");

const CARBON_INK: Color32 = Color32::from_rgb(17, 19, 24);
const ELEVATED_SURFACE: Color32 = Color32::from_rgb(26, 30, 39);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(46, 52, 68);
const ELECTRIC_COBALT: Color32 = Color32::from_rgb(36, 84, 255);
const COBALT_GLOW: Color32 = Color32::from_rgb(94, 130, 255);
const PURE_WHITE: Color32 = Color32::from_rgb(255, 255, 255);
const MUTED_TEXT: Color32 = Color32::from_rgb(165, 174, 192);

/// Decodes the embedded PNG app icon tile into `egui::IconData`.
pub fn load_app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

/// `eframe::App` wrapping `GuiController` with Autosub's branded dark UI.
pub struct AutosubApp {
    controller: GuiController,
    lockup_texture: Option<egui::TextureHandle>,
    file_picker: Option<BuiltInFilePicker>,
    manual_path_input: String,
}

impl AutosubApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_brand_theme(&cc.egui_ctx);
        let lockup_texture = load_lockup_texture(&cc.egui_ctx);
        Self {
            controller: GuiController::new(),
            lockup_texture,
            file_picker: None,
            manual_path_input: String::new(),
        }
    }
}

impl eframe::App for AutosubApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.controller.poll_worker();
        if self.controller.is_running || self.controller.is_installing_ffmpeg {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        // Accept drag-and-drop Media Sources anywhere on the window.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.controller.add_media_sources(dropped);
        }

        egui::TopBottomPanel::top("brand_header")
            .frame(
                egui::Frame::new()
                    .fill(CARBON_INK)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.lockup_texture {
                        let size = tex.size_vec2();
                        let target_width = 148.0_f32.max(96.0);
                        let target_height = target_width * (size.y / size.x.max(1.0));
                        ui.add(egui::Image::new((
                            tex.id(),
                            Vec2::new(target_width, target_height),
                        )));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new("Local Cohere Transcribe 2.0")
                                .color(MUTED_TEXT)
                                .size(12.5),
                        );
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(CARBON_INK)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                ui.columns(2, |cols| {
                    self.render_controls_column(&mut cols[0]);
                    self.render_preview_column(ctx, &mut cols[1]);
                });
            });

        self.render_overwrite_modal(ctx);
        self.render_ffmpeg_missing_modal(ctx);
        self.render_file_picker_modal(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.controller.save_settings();
    }
}

impl AutosubApp {
    fn render_controls_column(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading(RichText::new("Media Sources").color(PURE_WHITE));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Add Files...").clicked() {
                    self.trigger_file_picker(FilePickerPurpose::AddMediaSources);
                }
                if ui
                    .add_enabled(
                        !self.controller.queue.is_empty(),
                        egui::Button::new("Clear"),
                    )
                    .clicked()
                {
                    self.controller.clear_queue();
                }
                ui.label(RichText::new("or drag & drop files here").color(MUTED_TEXT));
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let hint = if is_wsl() {
                    "Paste path (/mnt/c/... or C:\\...)"
                } else {
                    "Paste file path..."
                };
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.manual_path_input)
                        .hint_text(hint)
                        .desired_width(240.0),
                );
                let enter_pressed =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("Add Path").clicked() || enter_pressed)
                    && !self.manual_path_input.trim().is_empty()
                {
                    if let Some(path) = normalize_user_path(&self.manual_path_input, is_wsl()) {
                        self.controller.add_media_sources([path]);
                        self.manual_path_input.clear();
                    }
                }
            });

            ui.add_space(6.0);
            egui::Frame::new()
                .fill(ELEVATED_SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    if self.controller.queue.is_empty() {
                        ui.label(RichText::new("No Media Sources queued.").color(MUTED_TEXT));
                    } else {
                        let mut remove_idx = None;
                        for (idx, path) in self.controller.queue.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let name =
                                    path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
                                ui.label(RichText::new(name).color(PURE_WHITE));
                                if ui.small_button("x").clicked() {
                                    remove_idx = Some(idx);
                                }
                            });
                        }
                        if let Some(idx) = remove_idx {
                            self.controller.remove_media_source(idx);
                        }
                    }
                });

            ui.add_space(12.0);
            ui.heading(RichText::new("Transcription").color(PURE_WHITE));
            ui.add_space(4.0);

            egui::Grid::new("transcription_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Model Preset");
                    egui::ComboBox::from_id_salt("model_preset")
                        .selected_text(match self.controller.settings.model_preset {
                            GuiModelPreset::Nano => "cohere-transcribe-2.0-nano (450M)",
                            GuiModelPreset::Standard => "cohere-transcribe-2.0 (2B)",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.controller.settings.model_preset,
                                GuiModelPreset::Nano,
                                "cohere-transcribe-2.0-nano (450M)",
                            );
                            ui.selectable_value(
                                &mut self.controller.settings.model_preset,
                                GuiModelPreset::Standard,
                                "cohere-transcribe-2.0 (2B)",
                            );
                        });
                    ui.end_row();

                    ui.label("Local GGUF");
                    ui.horizontal(|ui| {
                        let mut text = self
                            .controller
                            .settings
                            .model_path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default();
                        if ui.text_edit_singleline(&mut text).changed() {
                            self.controller.settings.model_path = if text.trim().is_empty() {
                                None
                            } else {
                                Some(PathBuf::from(text))
                            };
                        }
                        if ui.button("Browse...").clicked() {
                            self.trigger_file_picker(FilePickerPurpose::PickModelGguf);
                        }
                    });
                    ui.end_row();

                    ui.label("Language");
                    let current_label = SUPPORTED_LANGUAGES
                        .iter()
                        .find(|(_, code)| *code == self.controller.settings.language.as_deref())
                        .map(|(label, _)| *label)
                        .unwrap_or("Auto-detect");
                    egui::ComboBox::from_id_salt("language_combo")
                        .selected_text(current_label)
                        .show_ui(ui, |ui| {
                            for &(label, code) in SUPPORTED_LANGUAGES {
                                let selected = self.controller.settings.language.as_deref() == code;
                                if ui.selectable_label(selected, label).clicked() {
                                    self.controller.settings.language = code.map(str::to_string);
                                }
                            }
                        });
                    ui.end_row();

                    ui.label("Transcript Style");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.controller.settings.verbatim, false, "Clean");
                        ui.radio_value(&mut self.controller.settings.verbatim, true, "Verbatim");
                    });
                    ui.end_row();

                    ui.label("Audio Stream");
                    ui.add(
                        egui::DragValue::new(&mut self.controller.settings.audio_track)
                            .range(0..=32),
                    );
                    ui.end_row();

                    ui.label("ffmpeg Path");
                    ui.horizontal(|ui| {
                        let mut text = self
                            .controller
                            .settings
                            .ffmpeg_path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default();
                        if ui.text_edit_singleline(&mut text).changed() {
                            self.controller.settings.ffmpeg_path = if text.trim().is_empty() {
                                None
                            } else {
                                Some(PathBuf::from(text))
                            };
                        }
                        if ui.button("Browse...").clicked() {
                            self.trigger_file_picker(FilePickerPurpose::PickFfmpeg);
                        }
                    });
                    ui.end_row();
                });

            ui.add_space(12.0);
            ui.heading(RichText::new("Outputs & Cue Limits").color(PURE_WHITE));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.controller.settings.format_srt, "SRT (.srt)");
                ui.checkbox(&mut self.controller.settings.format_vtt, "WebVTT (.vtt)");
                ui.checkbox(
                    &mut self.controller.settings.format_txt,
                    "Transcript Mode (.txt)",
                );
            });
            ui.add_enabled(
                self.controller.settings.format_txt,
                egui::Checkbox::new(
                    &mut self.controller.settings.txt_timestamps,
                    "Prefix paragraphs with [HH:MM:SS]",
                ),
            );
            ui.horizontal(|ui| {
                ui.label("Max line cols:");
                ui.add(
                    egui::DragValue::new(&mut self.controller.settings.max_line_chars)
                        .range(10..=120),
                );
                ui.label("Max cue secs:");
                ui.add(
                    egui::DragValue::new(&mut self.controller.settings.max_cue_duration_secs)
                        .speed(0.5)
                        .range(1.0..=30.0),
                );
            });

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let start_btn = egui::Button::new(
                    RichText::new("Start Transcription")
                        .color(PURE_WHITE)
                        .strong(),
                )
                .fill(ELECTRIC_COBALT);
                if ui
                    .add_enabled(!self.controller.is_running, start_btn)
                    .clicked()
                {
                    self.controller.start();
                }
                if ui
                    .add_enabled(self.controller.is_running, egui::Button::new("Cancel"))
                    .clicked()
                {
                    self.controller.cancel_job();
                }
            });

            ui.add_space(8.0);
            ui.add(
                egui::ProgressBar::new(self.controller.progress)
                    .fill(COBALT_GLOW)
                    .show_percentage(),
            );
            ui.label(RichText::new(&self.controller.status_text).color(MUTED_TEXT));
        });
    }

    fn render_preview_column(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(RichText::new("Output Preview").color(PURE_WHITE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.controller.preview_text.is_empty(),
                        egui::Button::new("Save As..."),
                    )
                    .clicked()
                {
                    self.trigger_file_picker(FilePickerPurpose::SavePreview);
                }
                if ui
                    .add_enabled(
                        !self.controller.preview_text.is_empty(),
                        egui::Button::new("Copy"),
                    )
                    .clicked()
                {
                    ctx.copy_text(self.controller.preview_text.clone());
                }
            });
        });

        ui.add_space(6.0);
        let mut preview = self.controller.preview_text.clone();
        egui::ScrollArea::vertical()
            .id_salt("preview_scroll")
            .show(ui, |ui| {
                ui.add_sized(
                    ui.available_size(),
                    egui::TextEdit::multiline(&mut preview)
                        .font(FontId::monospace(13.0))
                        .interactive(false),
                );
            });
    }

    fn render_overwrite_modal(&mut self, ctx: &egui::Context) {
        let Some(prompt) = self.controller.overwrite_prompt.clone() else {
            return;
        };
        egui::Window::new("Confirm Overwrite")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("The following output file(s) already exist:");
                ui.add_space(4.0);
                for path in &prompt.existing_paths {
                    ui.label(
                        RichText::new(path.display().to_string())
                            .font(FontId::monospace(12.0))
                            .color(COBALT_GLOW),
                    );
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Overwrite").color(PURE_WHITE))
                                .fill(ELECTRIC_COBALT),
                        )
                        .clicked()
                    {
                        self.controller
                            .confirm_overwrite(Arc::new(DefaultLocalBackend));
                    }
                    if ui.button("Cancel").clicked() {
                        self.controller.cancel_overwrite();
                    }
                });
            });
    }

    fn render_ffmpeg_missing_modal(&mut self, ctx: &egui::Context) {
        if !self.controller.ffmpeg_missing_prompt {
            return;
        }
        egui::Window::new("ffmpeg Required")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("ffmpeg was not found on your system.");
                ui.label(
                    RichText::new(
                        "Autosub uses ffmpeg to extract audio from video and audio files.",
                    )
                    .color(MUTED_TEXT),
                );
                ui.add_space(8.0);
                if self.controller.is_installing_ffmpeg {
                    ui.add(
                        egui::ProgressBar::new(self.controller.progress)
                            .fill(COBALT_GLOW)
                            .show_percentage(),
                    );
                    ui.label(RichText::new(&self.controller.status_text).color(MUTED_TEXT));
                    ui.add_space(6.0);
                    if ui.button("Cancel").clicked() {
                        self.controller.cancel_job();
                    }
                } else {
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Install ffmpeg").color(PURE_WHITE).strong(),
                                )
                                .fill(ELECTRIC_COBALT),
                            )
                            .clicked()
                        {
                            self.controller.start_install_ffmpeg();
                        }
                        if ui.button("Locate Existing...").clicked() {
                            self.trigger_file_picker(FilePickerPurpose::PickFfmpeg);
                        }
                        if ui.button("Later").clicked() {
                            self.controller.dismiss_ffmpeg_prompt();
                        }
                    });
                }
            });
    }

    fn trigger_file_picker(&mut self, purpose: FilePickerPurpose) {
        if should_use_builtin_picker() {
            let start = self
                .controller
                .queue
                .last()
                .and_then(|p| p.parent().map(PathBuf::from));
            self.file_picker = Some(BuiltInFilePicker::open(purpose, start));
            return;
        }

        match purpose {
            FilePickerPurpose::AddMediaSources => {
                if let Some(paths) = rfd::FileDialog::new()
                    .add_filter(
                        "Media",
                        &["mp4", "mkv", "mov", "webm", "mp3", "m4a", "wav", "flac"],
                    )
                    .pick_files()
                {
                    self.controller.add_media_sources(paths);
                }
            }
            FilePickerPurpose::PickModelGguf => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("GGUF", &["gguf"])
                    .pick_file()
                {
                    self.controller.settings.model_path = Some(p);
                }
            }
            FilePickerPurpose::PickFfmpeg => {
                if let Some(p) = rfd::FileDialog::new().pick_file() {
                    self.controller.set_ffmpeg_path(Some(p));
                }
            }
            FilePickerPurpose::SavePreview => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("subtitles.srt")
                    .save_file()
                {
                    let _ = self.controller.save_preview_to(&path);
                }
            }
        }
    }

    fn render_file_picker_modal(&mut self, ctx: &egui::Context) {
        let Some(mut picker) = self.file_picker.take() else {
            return;
        };

        let mut keep_open = true;
        let mut confirmed_paths: Option<Vec<PathBuf>> = None;

        egui::Window::new(picker.purpose.title())
            .collapsible(false)
            .resizable(true)
            .default_width(540.0)
            .default_height(400.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Up (..)").clicked() {
                        picker.go_up();
                    }
                    if let Some(home) =
                        directories::UserDirs::new().map(|u| u.home_dir().to_path_buf())
                    {
                        if ui.button("Home").clicked() {
                            picker.navigate_to(home);
                        }
                    }
                    let mnt_c = PathBuf::from("/mnt/c");
                    if mnt_c.is_dir() && ui.button("C:\\ (/mnt/c)").clicked() {
                        picker.navigate_to(mnt_c);
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Dir:");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut picker.dir_input)
                            .desired_width(ui.available_width() - 56.0),
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("Go").clicked() || enter {
                        if let Some(target) = normalize_user_path(&picker.dir_input, is_wsl()) {
                            picker.navigate_to(target);
                        }
                    }
                });

                if !picker.purpose.extensions().is_empty()
                    && ui
                        .checkbox(&mut picker.show_all_files, "Show all files")
                        .changed()
                {
                    picker.refresh();
                }

                if let Some(err) = &picker.error {
                    ui.label(RichText::new(err).color(Color32::from_rgb(255, 110, 110)));
                }

                ui.add_space(4.0);
                let mut nav_dir: Option<PathBuf> = None;
                let mut clicked_file: Option<(PathBuf, bool)> = None;

                egui::Frame::new()
                    .fill(CARBON_INK)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("builtin_file_picker_list")
                            .max_height(240.0)
                            .show(ui, |ui| {
                                if picker.entries.is_empty() {
                                    ui.label(
                                        RichText::new("(No matching files in this directory)")
                                            .color(MUTED_TEXT),
                                    );
                                }
                                for entry in &picker.entries {
                                    let is_selected = picker.selected.contains(&entry.path);
                                    let label = if entry.is_dir {
                                        format!("[DIR] {}", entry.name)
                                    } else {
                                        entry.name.clone()
                                    };
                                    let resp = ui.selectable_label(
                                        is_selected,
                                        RichText::new(label).color(if entry.is_dir {
                                            COBALT_GLOW
                                        } else {
                                            PURE_WHITE
                                        }),
                                    );
                                    if resp.double_clicked() {
                                        if entry.is_dir {
                                            nav_dir = Some(entry.path.clone());
                                        } else {
                                            clicked_file = Some((entry.path.clone(), true));
                                        }
                                    } else if resp.clicked() {
                                        if entry.is_dir {
                                            nav_dir = Some(entry.path.clone());
                                        } else {
                                            clicked_file = Some((entry.path.clone(), false));
                                        }
                                    }
                                }
                            });
                    });

                if let Some(dir) = nav_dir {
                    picker.navigate_to(dir);
                }
                if let Some((path, double_clicked)) = clicked_file {
                    picker.toggle_select(path);
                    if double_clicked && !picker.purpose.is_multi_select() {
                        confirmed_paths = picker.confirm();
                        keep_open = false;
                    }
                }

                if picker.purpose.is_save() {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("File name:");
                        ui.text_edit_singleline(&mut picker.save_filename);
                    });
                } else if !picker.selected.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("Selected: {} file(s)", picker.selected.len()))
                            .color(MUTED_TEXT),
                    );
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let confirm_label = if picker.purpose.is_save() {
                        "Save"
                    } else {
                        "Open"
                    };
                    let can_confirm = picker.confirm().is_some();
                    if ui
                        .add_enabled(
                            can_confirm,
                            egui::Button::new(RichText::new(confirm_label).color(PURE_WHITE))
                                .fill(ELECTRIC_COBALT),
                        )
                        .clicked()
                    {
                        confirmed_paths = picker.confirm();
                        keep_open = false;
                    }
                    if ui.button("Cancel").clicked() {
                        keep_open = false;
                    }
                });
            });

        if let Some(paths) = confirmed_paths {
            match picker.purpose {
                FilePickerPurpose::AddMediaSources => {
                    self.controller.add_media_sources(paths);
                }
                FilePickerPurpose::PickModelGguf => {
                    self.controller.settings.model_path = paths.into_iter().next();
                }
                FilePickerPurpose::PickFfmpeg => {
                    self.controller.set_ffmpeg_path(paths.into_iter().next());
                }
                FilePickerPurpose::SavePreview => {
                    if let Some(path) = paths.into_iter().next() {
                        let _ = self.controller.save_preview_to(&path);
                    }
                }
            }
        } else if keep_open {
            self.file_picker = Some(picker);
        }
    }
}

fn load_lockup_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(HORIZONTAL_LOCKUP_PNG)
        .ok()?
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("autosub-horizontal-lockup", color_image, Default::default()))
}

fn apply_brand_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = CARBON_INK;
    visuals.window_fill = ELEVATED_SURFACE;
    visuals.extreme_bg_color = ELEVATED_SURFACE;
    visuals.selection.bg_fill = ELECTRIC_COBALT;
    visuals.selection.stroke = Stroke::new(1.0_f32, COBALT_GLOW);
    visuals.widgets.noninteractive.bg_fill = ELEVATED_SURFACE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, PURE_WHITE);
    visuals.widgets.inactive.bg_fill = ELEVATED_SURFACE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, PURE_WHITE);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 45, 62);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, COBALT_GLOW);
    visuals.widgets.active.bg_fill = ELECTRIC_COBALT;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, PURE_WHITE);
    ctx.set_visuals(visuals);
}
