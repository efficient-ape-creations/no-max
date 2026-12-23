//! The MIDI effect (MIDI in, MIDI out; silent audio): parameters, the
//! editor, and the calls into `core::midi`.
//!
//! Live has no slot for third-party MIDI effects, so this loads like an
//! instrument on a MIDI track. To play its output, make a second MIDI track
//! with an instrument, set its "MIDI From" to the first track (and this
//! plugin in the menu below it), and set Monitor to "In".

use blank_device_core::midi::Transposer;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui, widgets, EguiState};
use std::sync::Arc;

pub struct BlankMidi {
    params: Arc<BlankMidiParams>,
    transposer: Transposer,
    /// Set by `reset` (which can't send MIDI); the next `process` releases
    /// every note still sounding so nothing hangs after Live stops.
    release_pending: bool,
}

#[derive(Params)]
struct BlankMidiParams {
    #[persist = "editor-state"]
    editor_state: Arc<EguiState>,
    /// The `id` is stored in users' Live sets: never change or reuse it
    /// once a version has been released.
    #[id = "transpose"]
    transpose: IntParam,
}

impl Default for BlankMidiParams {
    fn default() -> Self {
        Self {
            editor_state: EguiState::from_size(320, 140),
            transpose: IntParam::new("Transpose", 0, IntRange::Linear { min: -24, max: 24 })
                .with_unit(" st"),
        }
    }
}

impl Default for BlankMidi {
    fn default() -> Self {
        Self {
            params: Arc::new(BlankMidiParams::default()),
            transposer: Transposer::new(),
            release_pending: false,
        }
    }
}

impl Plugin for BlankMidi {
    const NAME: &'static str = "Blank MIDI";
    /// Shown in Live's plugin browser, which groups plugins by vendor.
    const VENDOR: &'static str = "Your Name";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Live expects an instrument to have an audio output; it stays silent.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    // MidiCCs so controllers and pitch bend pass through too.
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;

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
                        ui.label("Transpose");
                        ui.add(widgets::ParamSlider::for_param(&params.transpose, setter));
                    });
                });
            },
        )
    }

    // Live: stop, start, jump, before export. Audio-thread rules apply.
    fn reset(&mut self) {
        self.release_pending = true;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        if self.release_pending {
            self.release_pending = false;
            self.transposer.release_all(|channel, note| {
                context.send_event(NoteEvent::NoteOff {
                    timing: 0,
                    voice_id: None,
                    channel,
                    note,
                    velocity: 0.0,
                })
            });
        }
        let semitones = self.params.transpose.value();
        while let Some(event) = context.next_event() {
            match event {
                NoteEvent::NoteOn {
                    timing,
                    channel,
                    note,
                    velocity,
                    ..
                } => {
                    let r = self.transposer.note_on(channel, note, semitones);
                    if let Some(old) = r.release_first {
                        context.send_event(NoteEvent::NoteOff {
                            timing,
                            voice_id: None,
                            channel,
                            note: old,
                            velocity: 0.0,
                        });
                    }
                    if let Some(note) = r.play {
                        context.send_event(NoteEvent::NoteOn {
                            timing,
                            voice_id: None,
                            channel,
                            note,
                            velocity,
                        });
                    }
                }
                NoteEvent::NoteOff {
                    timing,
                    channel,
                    note,
                    velocity,
                    ..
                } => {
                    if let Some(note) = self.transposer.note_off(channel, note) {
                        context.send_event(NoteEvent::NoteOff {
                            timing,
                            voice_id: None,
                            channel,
                            note,
                            velocity,
                        });
                    }
                }
                // Everything else (CCs, pitch bend, pressure) passes through.
                other => context.send_event(other),
            }
        }
        for ch in buffer.as_slice() {
            ch.fill(0.0);
        }
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for BlankMidi {
    // Live tells plugins apart by this ID: every plugin needs its own.
    // `cargo xtask rename` generates a random one. Never change it after a
    // release, or saved Live sets lose the plugin.
    const VST3_CLASS_ID: [u8; 16] = *b"BlankMidi0000001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}
