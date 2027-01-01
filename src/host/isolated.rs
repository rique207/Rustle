//! The high-level isolated Plugin puts editor RPCs and process_audio behind one
//! &mut Plugin. Use the same helper and its public wire types, but give the mixer
//! sole access to the shared-memory endpoint. No editor round trip on that lock.
use super::{block_limit, shell_class, N};
use crate::project::{err, Result};
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    Arc, Mutex,
};
use std::time::Duration;
use vst3_host::{
    midi::{MidiChannel, MidiEvent},
    parameters::Parameter,
    plugin::{PluginInfo, StateContext},
    process_isolation::{
        HelperProcessConfig, HostCommand as Cmd, HostResponse as Reply, PluginHostProcess,
        DEFAULT_SELF_HOSTED_HELPER_ARG,
    },
    realtime_ipc::{
        RealtimeAudioHost, RealtimeTransportConfig, SharedMidiEvent, SharedParamChange,
        MAX_RT_INPUT_MIDI, MAX_RT_INPUT_PARAMS,
    },
    transport::TransportState,
    AudioBuffers,
};

pub struct Live {
    pub audio: Mutex<Processor>,
    pub control: Arc<Mutex<Control>>,
    pub offline: Arc<AtomicBool>,
}

pub struct Control {
    process: PluginHostProcess,
    pub info: PluginInfo,
}

impl Live {
    pub fn load(path: &Path, hz: u32) -> Result<Self> {
        #[cfg(test)]
        let exe = Some(
            std::env::var_os("RUSTLE_TEST_EXE")
                .ok_or("Missing RUSTLE_TEST_EXE")?
                .into(),
        );
        #[cfg(not(test))]
        let exe = None;
        let config = HelperProcessConfig::self_hosted(
            exe,
            [DEFAULT_SELF_HOSTED_HELPER_ARG],
            Duration::from_secs(20),
        )
        .with_slow_command_timeout(Duration::from_secs(60));
        let mut process = PluginHostProcess::with_config(config).map_err(err)?;
        let (file, class_id) =
            shell_class(path).map_or((path, None), |(shell, id)| (shell, Some(id.to_owned())));
        let reply = process.send_command(Cmd::LoadPlugin {
            path: file.display().to_string(),
            class_id,
            sample_rate: hz as f64,
            block_size: N as u32,
            tempo: 120.,
            time_sig_numerator: 4,
            time_sig_denominator: 4,
        })?;
        let Reply::PluginInfo {
            vendor,
            name,
            category,
            version,
            uid,
            has_gui,
            audio_inputs,
            audio_outputs,
            has_midi_input,
            has_midi_output,
            ..
        } = reply
        else {
            return Err(unexpected(reply));
        };
        let info = PluginInfo {
            path: file.to_owned(),
            name,
            vendor,
            category,
            version,
            uid,
            has_gui,
            audio_inputs: audio_inputs as u32,
            audio_outputs: audio_outputs as u32,
            has_midi_input,
            has_midi_output,
        };
        let endpoint = attach(&mut process)?;
        let control = Arc::new(Mutex::new(Control { process, info }));
        let offline = Arc::new(AtomicBool::new(false));
        let audio = Processor {
            transport: match endpoint {
                Some(endpoint) => Transport::Shared(endpoint),
                None => Transport::Pipe(control.clone()),
            },
            midi: Vec::with_capacity(MAX_RT_INPUT_MIDI),
            params: Vec::with_capacity(MAX_RT_INPUT_PARAMS),
            offline: offline.clone(),
        };
        Ok(Self {
            audio: Mutex::new(audio),
            control,
            offline,
        })
    }
}

// A stereo Rustle block has a fixed shape, including for instruments and bus inserts.
fn attach(process: &mut PluginHostProcess) -> Result<Option<RealtimeAudioHost>> {
    if !process.supports_realtime_ipc() {
        return Ok(None);
    }
    let generation = process.generation().get();
    let mut config = RealtimeTransportConfig::for_plugin(2, 2, N);
    config.max_input_midi = MAX_RT_INPUT_MIDI as u32;
    config.max_input_params = MAX_RT_INPUT_PARAMS as u32;
    let Ok(audio) = RealtimeAudioHost::create(config, generation, block_limit()) else {
        return Ok(None);
    };
    match process.send_command(Cmd::AttachRealtimeTransport {
        descriptor: audio.descriptor().clone(),
        config,
        generation,
    })? {
        Reply::RealtimeTransportAttached { generation: ack } if ack == generation => {
            Ok(Some(audio))
        }
        Reply::UnsupportedCommand { .. } | Reply::Error { .. } => Ok(None),
        reply => Err(unexpected(reply)),
    }
}

fn unexpected(reply: Reply) -> String {
    match reply {
        Reply::Error { message }
        | Reply::Crashed { message }
        | Reply::UnsupportedCommand { message, .. }
        | Reply::TransientOverload { message, .. } => message,
        _ => "Unexpected VST3 helper response".into(),
    }
}

impl Control {
    pub fn isolation_pid(&self) -> Option<u32> {
        self.process
            .helper_pid()
            .filter(|_| self.process.is_alive())
    }
    fn send(&mut self, command: Cmd) -> Result<()> {
        match self.process.send_command(command)? {
            Reply::Success { .. } => Ok(()),
            reply => Err(unexpected(reply)),
        }
    }
    pub fn load_state(&mut self, bytes: &[u8]) -> Result<()> {
        self.send(Cmd::LoadState {
            data: bytes.to_vec(),
            context: StateContext::Project,
        })
    }
    pub fn save_state(&mut self) -> Result<Vec<u8>> {
        match self.process.send_command(Cmd::SaveState)? {
            Reply::State { data } => Ok(data),
            reply => Err(unexpected(reply)),
        }
    }
    pub fn start_processing(&mut self) -> Result<()> {
        self.send(Cmd::StartProcessing)
    }
    pub fn set_transport_state(&mut self, state: TransportState) -> Result<()> {
        self.send(Cmd::SetTransportState { state })
    }
    pub fn set_parameter(&mut self, id: u32, value: f64) -> Result<()> {
        self.send(Cmd::SetParameter { id, value })
    }
    pub fn get_parameters(&mut self) -> Result<Vec<Parameter>> {
        match self.process.send_command(Cmd::GetAllParameters)? {
            Reply::Parameters { params } => Ok(params),
            reply => Err(unexpected(reply)),
        }
    }
    // What the plug-in itself writes next to a control at this position.
    pub fn format_parameter(&mut self, id: u32, normalized: f64) -> Result<String> {
        match self.process.send_command(Cmd::FormatParameter { id, normalized })? {
            Reply::ParameterString { value } => Ok(value),
            reply => Err(unexpected(reply)),
        }
    }
    pub fn latency_samples(&mut self) -> Result<u32> {
        match self.process.send_command(Cmd::LatencySamples)? {
            Reply::LatencySamples { samples } => Ok(samples),
            reply => Err(unexpected(reply)),
        }
    }
    pub fn open_editor(&mut self) -> Result<()> {
        match self.process.send_command(Cmd::CreateGui)? {
            Reply::GuiCreated { .. } => Ok(()),
            reply => Err(unexpected(reply)),
        }
    }
    pub fn close_editor(&mut self) -> Result<()> {
        self.send(Cmd::CloseGui)
    }
    #[cfg(test)]
    pub fn get_editor_size(&mut self) -> Result<(i32, i32)> {
        match self.process.send_command(Cmd::QueryGuiState)? {
            Reply::GuiState { width, height, .. } => Ok((width, height)),
            reply => Err(unexpected(reply)),
        }
    }
    pub fn service(&mut self) -> Result<i32> {
        match self.process.send_command(Cmd::ServiceHostRequests)? {
            Reply::RestartFlags { bits } => Ok(bits),
            reply => Err(unexpected(reply)),
        }
    }
    pub fn last_edit(&mut self) -> Option<(u32, f32)> {
        let Reply::ParameterEdits { edits } =
            self.process.send_command(Cmd::TakeParameterEdits).ok()?
        else {
            return None;
        };
        edits
            .into_iter()
            .rev()
            .find_map(|e| Some((e.id, e.value? as f32)))
    }
}

enum Transport {
    Shared(RealtimeAudioHost),
    // Preserve the library's compatibility path if the mapping is unavailable.
    Pipe(Arc<Mutex<Control>>),
}

pub struct Processor {
    transport: Transport,
    midi: Vec<SharedMidiEvent>,
    params: Vec<SharedParamChange>,
    offline: Arc<AtomicBool>,
}

impl Processor {
    pub fn send_midi_event_at(&mut self, event: MidiEvent, offset: i32) -> Result<()> {
        if self.midi.len() == MAX_RT_INPUT_MIDI {
            // Reserve room for releases in an overloaded block. Never leave a stuck voice.
            if matches!(
                event,
                MidiEvent::NoteOff { .. }
                    | MidiEvent::ControlChange {
                        controller: 123,
                        ..
                    }
            ) {
                self.midi.clear();
                self.send_midi_cc(123, 0, MidiChannel::Ch1)?;
            }
            return Err("VST3 MIDI queue full".into());
        }
        self.midi
            .push(SharedMidiEvent::from_midi_event(event, offset));
        Ok(())
    }
    pub fn send_midi_event(&mut self, event: MidiEvent) -> Result<()> {
        self.send_midi_event_at(event, 0)
    }
    pub fn send_midi_cc(&mut self, controller: u8, value: u8, channel: MidiChannel) -> Result<()> {
        self.send_midi_event(MidiEvent::ControlChange {
            channel,
            controller,
            value,
        })
    }
    pub fn send_midi_note(&mut self, note: u8, velocity: u8, channel: MidiChannel) -> Result<()> {
        self.send_midi_event(MidiEvent::NoteOn {
            channel,
            note,
            velocity,
        })
    }
    pub fn send_midi_note_off(&mut self, note: u8, channel: MidiChannel) -> Result<()> {
        self.send_midi_event(MidiEvent::NoteOff {
            channel,
            note,
            velocity: 0,
        })
    }
    pub fn set_parameter_at(&mut self, id: u32, value: f64, sample_offset: i32) -> Result<()> {
        if self.params.len() == MAX_RT_INPUT_PARAMS || !value.is_finite() {
            return Err("Invalid VST3 automation block".into());
        }
        self.params.push(SharedParamChange {
            id,
            value,
            sample_offset,
        });
        Ok(())
    }
    pub fn process_audio(&mut self, buf: &mut AudioBuffers) -> Result<()> {
        let result = match &mut self.transport {
            Transport::Shared(endpoint) => {
                let report = endpoint.process_audio_buffers(
                    buf,
                    &self.midi,
                    &self.params,
                    &mut [],
                    &mut [],
                    0,
                );
                if endpoint.is_faulted() {
                    self.offline.store(true, Relaxed);
                }
                report.map(|_| ()).map_err(err)
            }
            Transport::Pipe(link) => process_pipe(link, buf, &self.midi, &self.params),
        };
        self.midi.clear();
        self.params.clear();
        result
    }
}

fn process_pipe(
    link: &Mutex<Control>,
    buf: &mut AudioBuffers,
    midi: &[SharedMidiEvent],
    params: &[SharedParamChange],
) -> Result<()> {
    let mut control = link.try_lock().map_err(err)?;
    for m in midi {
        if let Some(event) = m.to_midi_event() {
            control.send(Cmd::SendMidiAt {
                event,
                sample_offset: m.sample_offset,
            })?;
        }
    }
    for p in params {
        control.send(Cmd::SetParameterAt {
            id: p.id,
            value: p.value,
            offset: p.sample_offset,
        })?;
    }
    match control.process.send_command(Cmd::Process {
        inputs: buf.inputs.clone(),
        frames: N as u32,
    })? {
        Reply::AudioOutput { outputs, .. } => {
            for (i, dst) in buf.outputs.iter_mut().enumerate() {
                dst.fill(0.);
                if let Some(src) = outputs.get(i) {
                    let len = src.len().min(dst.len());
                    dst[..len].copy_from_slice(&src[..len]);
                }
            }
            Ok(())
        }
        reply => Err(unexpected(reply)),
    }
}
