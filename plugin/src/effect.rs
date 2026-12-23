//! The audio effect (audio in, audio out): parameters, the editor, and the
//! call into `core::effect` from `process`. Keep DSP in the core crate,
//! where it can be tested and probed without a DAW.

use blank_device_core::effect::AudioSide;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui, widgets, EguiState};
use std::sync::Arc;

pub struct BlankDevice {
    params: Arc<BlankDeviceParams>,
    audio: Option<AudioSide>,
    /// One smoothed gain value per sample, preallocated in `initialize`.
    gain_buf: Vec<f32>,
}

#[derive(Params)]
struct BlankDeviceParams {
    #[persist = "editor-state"]
    editor_state: Arc<EguiState>,
    /// Example parameter: automatable, saved with the Live set, smoothed so
    /// moving it doesn't click. Copy this pattern for new parameters.
    /// The `id` is stored in users' Live sets: never change or reuse it
    /// once a version has been released.
    #[id = "gain"]
    gain: FloatParam,
}

impl Default for BlankDeviceParams {
    fn default() -> Self {
        Self {
            editor_state: EguiState::from_size(320, 140),
            gain: FloatParam::new(
                "Gain",
                util::db_to_gain(0.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-60.0),
                    max: util::db_to_gain(12.0),
                    factor: FloatRange::gain_skew_factor(-60.0, 12.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(20.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
        }
    }
}

impl Default for BlankDevice {
    fn default() -> Self {
        Self {
            params: Arc::new(BlankDeviceParams::default()),
            audio: None,
            gain_buf: Vec::new(),
        }
    }
}

impl Plugin for BlankDevice {
    const NAME: &'static str = "Blank Device";
    /// Shown in Live's plugin browser, which groups plugins by vendor.
    const VENDOR: &'static str = "Your Name";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let params = self.params.clone();
        create_egui_editor(
            self.params.editor_state.clone(),
            (),
            |_, _| {},
            move |egui_ctx, setter, _state| {
                egui::CentralPanel::default().show(egui_ctx, |ui| {
                    ui.heading(Self::NAME);
                    ui.horizontal(|ui| {
                        ui.label("Gain");
                        ui.add(widgets::ParamSlider::for_param(&params.gain, setter));
                    });
                });
            },
        )
    }

    // Can be called more than once (sample-rate or buffer-size change):
    // rebuild everything here, never assume one call.
    fn initialize(
        &mut self,
        layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        let channels = layout.main_output_channels.map_or(0, |c| c.get() as usize);
        self.audio = Some(AudioSide::new(buffer_config.sample_rate, channels));
        self.gain_buf = vec![1.0; buffer_config.max_buffer_size as usize];
        true
    }

    // Live calls this when playback stops, starts or jumps, and before an
    // export; nih-plug also calls it after `initialize`. It runs on the
    // audio thread, so the same rules as `process` apply.
    fn reset(&mut self) {
        if let Some(audio) = self.audio.as_mut() {
            audio.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let n = buffer.samples();
        let Some(audio) = self.audio.as_mut() else {
            return ProcessStatus::Normal;
        };
        if n > self.gain_buf.len() {
            return ProcessStatus::Normal; // the host broke its max-block promise
        }
        let gain = &mut self.gain_buf[..n];
        self.params.gain.smoothed.next_block(gain, n);
        audio.process(buffer.as_slice(), gain);
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for BlankDevice {
    // Live tells plugins apart by this ID: every plugin needs its own.
    // `cargo xtask rename` generates a random one. Never change it after a
    // release, or saved Live sets lose the plugin.
    const VST3_CLASS_ID: [u8; 16] = *b"BlankDevice00001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}
