# Rustle · 0.4.0

A Windows x64 digital audio workstation written in Rust. This is a development release. Back up important sessions before opening them. Rustle reads earlier projects and automatically saves in the new RUSTLE04 format.

[Windows installer](https://github.com/rique207/Rustle/releases/latest/download/Rustle-Setup-x64.exe) · [Releases](https://github.com/rique207/Rustle/releases)

![Playlist and Mixer](Playlist.png)

## First session

Choose New project and pick a folder. Rustle creates an empty project and a Samples folder. Audio is embedded in the project and archived as stereo float WAV. Changes are saved every four seconds outside recording and dragging. The previous save is kept as a .bak file. Recording is held in memory until you stop.

Pin folders with Library → Local → +. The × button forgets the folder without deleting files. Click to preview, then drag onto the desired track and time. Drop below the tracks to create a track. The online tab searches Openverse for Freesound MP3 previews marked CC0. Check each source and license before use. Splice and Pixabay are external links.

Use the + beside Playlist for audio, child, instrument and group tracks. Select an instrument and open the Inspector to choose a Rustle Prism patch. F6 opens the Channel Rack, F7 the Piano Roll, F9 the Mixer and F10 Settings. Drag a panel handle to detach it. The lower editors share a window.

## Playlist

| Gesture | Action |
| --- | --- |
| Space | Start or return to playback start |
| Ctrl + R | Start or stop recording to the selected track |
| Right drag | Loop a range and export just that range |
| Right-click ruler | Clear the range |
| Ctrl + drag | Select multiple clips |
| Ctrl + B / Delete | Duplicate or delete selected clips |
| Click track name, then Delete | Delete that track with its clips and effects |
| Right-click track name | Rename, inspect, add a child, duplicate or delete |
| Ctrl + wheel / Shift + wheel | Zoom at pointer / scroll horizontally |
| Middle drag | Pan |
| P, C, D, B | Draw, slice, delete, paint |
| Ctrl + E | Export a WAV file |

Use the upper clip handles for fades, the middle fade points for shared curvature and the lower handle for gain. Pitch changes use overlapping grains to preserve timing. Extreme shifts may sound grainy.

## Mixing

Click a source channel name. Click the arrow under a destination to toggle a send. Right-click it for exclusive parent routing, a parallel send, sidechain ducking or disconnection. Sidechain drives an internal gain detector. Third-party auxiliary inputs are unsupported. The + under the selected track creates a child. FX toggles effects. Routing loops are rejected. Complex parallel paths may require manual timing adjustments.

Click an empty slot or press F8 to find native Rustle processors or installed stereo VST3 effects. The native processors have a fixed order. Only load plugins from trusted sources. Reopen dimmed slots to reactivate them after loading a session. Right-click a slot to move, replace or remove it. Select Parameters and automation and right-click a parameter slider to create an automation curve. Automation uses linear interpolation at block boundaries.

## Compatibility

- Shared WASAPI input and output. Choose audio devices in Settings. No ASIO or exclusive mode. MIDI input supports note and velocity messages, with optional recording during playback. Live MIDI monitoring uses a direct preview path.
- WAV, MP3, FLAC, Ogg Vorbis and standard MIDI import. WAV export supports 16/24-bit PCM and 32-bit float. A loop selection excludes tails.
- Experimental FLP import makes a new Rustle copy. The importer reads a subset of tempo, playlist, pattern and note events, looks for samples beside the project and in pinned folders and substitutes Prism when needed. It cannot restore FL Studio plugin state, mixer settings, automation, all edits or proprietary instruments.
- Isolated stereo VST3 effects with WaveShell discovery. Compatibility varies by plugin, version, license and hardware. No VST2, VST instruments, CLAP or AAX. Some plugin graphics may update slowly.
- Windows dialogs use the system language. The Rustle interface is in English.

## Updates

The app checks GitHub Releases on startup and every five minutes. It verifies an Ed25519 signature before offering an update. A saved, stopped, idle session can restart automatically after 30 seconds. Settings → Updates lets you require a click. The installer does not include a Windows Authenticode certificate. This repository distributes binaries and documentation.



