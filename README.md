# Rustle 1.4.0

[Windows x64 installer](https://github.com/rique207/Rustle/releases/latest/download/Rustle-Setup-x64.exe) · [Releases](https://github.com/rique207/Rustle/releases)

**New in 1.4.0** · A new start screen that shows your song as a small Playlist, and a playhead that uncovers a project when it opens. Nine more effects: Flanger, Orbit (in the spirit of Flangus), Motion Filter, Tremolo & Pan, Frequency Shifter, Multiband, Overdrive, Transient Punch and Vocoder. Presets in every effect, with your own beside them, and 27 more sounds in Flux. The Inspector is a floating window: double-click an audio clip or a track. In the EQ, the wheel over a band changes its width. The Piano Roll has strum, arpeggio, chop, glue, humanize and flip, and shows the notes of other channels. Tap tempo, a CPU meter, and a much lighter audio engine. Projects that use the new effects need 1.4.0 or later to sound the same.

![Rustle Playlist and Mixer](Playlist.png)

A Windows x64 digital audio workstation written in Rust. This is the stable release. Back up important sessions before opening them. Projects with VST3 instruments use RUSTLE06 and cannot be opened in 0.6.2.

- Channel Rack: add a sampler or a synthesizer per channel, click steps, or drop samples on it.
- Piano Roll with the full keyboard, a velocity lane, chords, quantize, legato, strum, arpeggio, chop and flip.
- Automation clips live in the Playlist. Right-click any knob or fader and choose Create automation clip.
- Shift + Up/Down moves the selected clips or notes to another track. Tracks left empty are removed.
- Project notes with pages, headings, lists, to-dos and quotes, saved as a Markdown text file next to the project.
- One window for updates, with the release notes. Nothing is installed until you click.
- Twenty-nine built-in effects with presets, from a 16-band dynamic EQ to a Multiband, a Vocoder, Voice Tune and Beat Warp. No plugins to install.
- Fifteen color themes, each with any main color you like.
- Reverb with seven spaces, shimmer and freeze, and a delay with clean, tape, analog, lo-fi and reverse repeats.
- Pitch editor for vocals with tuning, center, variation and transition.
- Track presets: save a track with its instrument and effects as `.rst` and drag it onto another track.
- Your own picture as the background of the whole program, with blur, transparency and glass.
- Auto Mix balances your tracks and Auto Master sets the final loudness. Both compare before and after, and one Undo takes them back.
- Ideas writes melodies, chords, bass, drums and arpeggios in many styles, on your computer and without internet.
- The mouse wheel turns any knob. Hold Shift for fine steps.
- Drag tracks and effects to reorder them. Shortcuts can be changed in Settings.
- Flux, a preset synthesizer with keys, bass, lead, pad, pluck and more. Every sound can be edited.
- Vault, a sampler with 21 instruments. It also maps your own samples and opens SFZ files.
- Export window with format cards, a size estimate, real progress and cancel.
- Faster playback, saving and export, and animated windows, menus and panels.
- Projects that use the built-in effects or Flux need 0.8.0 or later to sound the same.
- Fixed waveform jitter, staged backup writes and session recovery.
- Audio backends: WASAPI, DirectSound, WaveOut, and silent Dummy Audio. ASIO requires an optional compatible ASIO-enabled PortAudio library that is not bundled. Capture with the new drivers has not been validated against physical inputs.
- Redesigned Settings, export dialog, mixer, automation clips, Piano Roll, Channel Rack, sample replacement, timeline and online sound suggestions.
- Separate VST3 instrument and mixer effect paths. Plugin compatibility varies.
- Multiple audio formats with four quality presets; MP4 export requires a loaded video. Formats other than WAV use FFmpeg.

## Building
Install Rust for Windows x64 (GNU toolchain with MinGW-w64 and windres, or MSVC with Windows build tools). From the source directory run:

```powershell
cargo build --release --locked
cargo test --release --locked -- --test-threads=1
```

For tests, set LOCALAPPDATA to an isolated disposable profile, never to a live profile. Some tests require optional local drivers, plugins and FFmpeg and are ignored by default.

### Checking a VST3 editor on Windows

The editor and audio processor still live in one isolated helper per instance. The mixer sends stereo blocks, MIDI and automation together over shared memory. The editor uses a separate control channel to deliver queued VST3 messages even while Rustle is in the background. The helper requests 1 ms Windows timer resolution while its editor is visible.

After building the release executable, run these checks in a fresh PowerShell session. Adjust the VST3 paths for the installed plugins.

```powershell
$env:LOCALAPPDATA = Join-Path $env:TEMP ("RustleTest-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $env:LOCALAPPDATA | Out-Null
$env:RUSTLE_TEST_EXE = (Resolve-Path .\target\release\rustle.exe).Path
$fx = 'C:\Program Files\Common Files\VST3\FabFilter'
$env:RUSTLE_TEST_FX = Join-Path $fx 'FabFilter Pro-Q 4.vst3'
cargo test --locked --release host::window_moves -- --ignored --nocapture --test-threads=1
cargo test --locked --release host::audio_runs_while_editor_control_is_busy -- --ignored --test-threads=1
cargo test --locked --release host::reopen_real -- --ignored --test-threads=1
$env:RUSTLE_TEST_CHAIN = ('Pro-Q 4','Pro-C 3','Saturn 2','Pro-L 2' | ForEach-Object { Join-Path $fx "FabFilter $_.vst3" }) -join ';'
cargo test --locked --release tests::realtime_insert_chain -- --ignored --nocapture --test-threads=1
```

The first test feeds a changing signal directly into the plugin for 14 seconds without sending it to the speakers. In Pro-Q, enable Pre or Post and leave bypass off. Watch the spectrum peak move and the output meters change with the editor both focused and unfocused. For an instrument, set `RUSTLE_TEST_FX` to its path and set `RUSTLE_TEST_INSTRUMENT=1` to send notes instead. The timing report counts blocks exceeding 5.33 ms at 48 kHz and 256 frames. Device dropouts depend on the driver and the rest of the session as well.

For packaging, place the release executable one directory above the source/package directory. Provide the plain Windows x64 PortAudio DLL named libportaudio64bit.dll and its license alongside setup.nsi. Run NSIS makensis with /DVERSION=1.4.0 setup.nsi. See Licenses.txt and PortAudio-License.txt. The detached update signature is produced only by the publisher using its private signing key, which is not included. The public verification key is included.

## License
Rustle is open source under the [MIT License](LICENSE). Anyone can use, change and share it, and contributions are welcome. Bundled third-party components keep their own licenses: see Licenses.txt and PortAudio-License.txt.
