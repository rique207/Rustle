# Rustle 1.1.0

[Windows x64 installer](https://github.com/rique207/Rustle/releases/latest/download/Rustle-Setup-x64.exe) · [Releases](https://github.com/rique207/Rustle/releases)

![Rustle Playlist and Mixer](Playlist.png)

A Windows x64 digital audio workstation written in Rust. This is the stable release. Back up important sessions before opening them. Projects with VST3 instruments use RUSTLE06 and cannot be opened in 0.6.2.

- Channel Rack: add a sampler or a synthesizer per channel, click steps, or drop samples on it.
- Piano Roll with the full keyboard, a velocity lane, chords, quantize and legato.
- Automation clips live in the Playlist. Right-click any knob or fader and choose Create automation clip.
- Shift + Up/Down moves the selected clips or notes to another track. Tracks left empty are removed.
- Project notes with pages, headings, lists, to-dos and quotes, saved as a Markdown text file next to the project.
- One window for updates, with the release notes. Nothing is installed until you click.
- Twenty built-in effects, from a 16-band dynamic EQ to a De-esser, Voice Tune and Beat Warp. No plugins to install.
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

For packaging, place the release executable one directory above the source/package directory. Provide the plain Windows x64 PortAudio DLL named libportaudio64bit.dll and its license alongside setup.nsi. Run NSIS makensis with /DVERSION=1.0.0 setup.nsi. See Licenses.txt and PortAudio-License.txt. The detached update signature is produced only by the publisher using its private signing key, which is not included. The public verification key is included.

## License
Rustle is open source under the [MIT License](LICENSE). Anyone can use, change and share it, and contributions are welcome. Bundled third-party components keep their own licenses: see Licenses.txt and PortAudio-License.txt.
