//! The instrument (MIDI notes in, audio out): parameters, the editor, and
//! the calls into `core::instrument`. Notes are handled on their exact
//! sample: the block is rendered in pieces between note events.

use blank_device_core::instrument::{Note, Synth};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui, widgets, EguiState};
use std::sync::Arc;

pub struct BlankInstrument {
    params: Arc<BlankInstrumentParams>,
    synth: Option<Synth>,
    /// One smoothed gain value per sample, preallocated in `initialize`.
    gain_buf: Vec<f32>,
}

#[derive(Params)]
struct BlankInstrumentParams {
    #[persist = "editor-state"]
    editor_state: Arc<EguiState>,
    /// Output level. The `id` is stored in users' Live sets: never change
    /// or reuse it once a version has been released.
    #[id = "gain"]
    gain: FloatParam,
}

impl Default for BlankInstrumentParams {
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

impl Default for BlankInstrument {
    fn default() -> Self {
        Self {
            params: Arc::new(BlankInstrumentParams::default()),
            synth: None,
            gain_buf: Vec::new(),
        }
    }
}

impl Plugin for BlankInstrument {
    const NAME: &'static str = "Blank Instrument";
    /// Shown in Live's plugin browser, which groups plugins by vendor.
    const VENDOR: &'static str = "Your Name";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // No audio input; stereo out.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;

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

    // Can be called more than once (sample-rate or buffer-size change).
    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.synth = Some(Synth::new(buffer_config.sample_rate));
        self.gain_buf = vec![1.0; buffer_config.max_buffer_size as usize];
        true
    }

    // Live: stop, start, jump, before export. Audio-thread rules apply.
    fn reset(&mut self) {
        if let Some(synth) = self.synth.as_mut() {
            synth.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let n = buffer.samples();
        let Some(synth) = self.synth.as_mut() else {
            return ProcessStatus::Normal;
        };
        if n > self.gain_buf.len() {
            return ProcessStatus::Normal; // the host broke its max-block promise
        }
        let gain = &mut self.gain_buf[..n];
        self.params.gain.smoothed.next_block(gain, n);
        let channels = buffer.as_slice();

        // Render up to each event's sample, apply it, carry on.
        let mut pos = 0;
        while let Some(event) = context.next_event() {
            let at = (event.timing() as usize).clamp(pos, n);
            synth.render(channels, pos..at, gain);
            pos = at;
            match event {
                NoteEvent::NoteOn { note, velocity, .. } => {
                    synth.handle(Note::On { note, velocity })
                }
                NoteEvent::NoteOff { note, .. } | NoteEvent::Choke { note, .. } => {
                    synth.handle(Note::Off { note })
                }
                _ => {}
            }
        }
        synth.render(channels, pos..n, gain);
        ProcessStatus::KeepAlive
    }
}

impl Vst3Plugin for BlankInstrument {
    // Live tells plugins apart by this ID: every plugin needs its own.
    // `cargo xtask rename` generates a random one. Never change it after a
    // release, or saved Live sets lose the plugin.
    const VST3_CLASS_ID: [u8; 16] = *b"BlankInstrument1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}
