# Rustle · 0.6.2

A Windows x64 digital audio workstation written in Rust. This is a development release. Back up important sessions before opening them. Rustle reads earlier projects and automatically saves in the new RUSTLE05 format.

[Windows installer](https://github.com/rique207/Rustle/releases/latest/download/Rustle-Setup-x64.exe) · [Releases](https://github.com/rique207/Rustle/releases)

![Playlist and Mixer](Playlist.png)

## First session

Choose New project and pick a folder. Rustle creates an empty project and a Samples folder. Audio is embedded in the project and archived as stereo float WAV. Changes are saved every four seconds outside recording and dragging. The previous save is kept as a .bak file. Recording is held in memory until you stop.

Pin folders with Library → Local → +. The × button forgets the folder without deleting files. Click to preview, then drag onto the desired track and time. Drop below the tracks to create a track. The online tab searches Openverse for Freesound MP3 previews marked CC0. Scroll to load additional pages within the provider’s limits. Check each source and license before use. Link downloaded sounds adds a local folder, including samples already downloaded from Splice or Pixabay. There is no direct search of either catalog.

Use the + beside Playlist for audio, child, instrument and group tracks. Select an instrument and open the Inspector to choose a Rustle Prism patch. F6 opens the Channel Rack, F7 the Piano Roll, F9 the Mixer and F10 Settings. Drag a panel handle to detach it. The lower editors share a window.

## Playlist

| Gesture | Action |
| --- | --- |
| Space | Start or return to playback start |
| Ctrl + R | Start or stop recording to the selected track |
| Right drag | Loop a range and export just that range |
| Right-click ruler | Clear the range |
| Ctrl + drag | Select multiple clips or piano roll notes |
| Ctrl + C / X / V | Copy, cut and paste at the mouse position on the grid, or at the playback cursor outside the grid |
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

Click an empty slot or press F8 to find native Rustle processors or installed stereo VST3 effects. The native processors have a fixed order. Only load plugins from trusted sources. When opening a trusted session, Rustle automatically loads scanned effects from the standard Program Files VST3 directory. Click dimmed slots to reactivate other effects manually. Right-click a slot to move, replace or remove it. Select Parameters and automation and right-click a parameter slider to create an automation curve. Automation uses linear interpolation at block boundaries.

## New in 0.6.2

- Drag clips between tracks and preview a new lane before dropping.
- Record separate takes on child tracks. Mute earlier takes to hear just the newest one.
- Edit automation points directly in the playlist and drag the clip header to move them.
- Slimmer mixer strips, continuous meters, curved sends and simplified waveforms.

[Release notes and signed updater files](https://github.com/rique207/Rustle/releases/tag/v0.6.2)

## New in 0.6.1

- Video monitor uses the source resolution and frame timestamps. Use 1:1 for native pixel sizing. Large videos may skip frames on slower systems.
- Video export copies the full video stream without recompression, including frames beyond the end of the audio.
- Audio clips have translucent bodies, colored headers and matching waveforms. The playlist ruler and grid adapt to the zoom level independently of snap.

## New in 0.6.0

- Two-row workspace with project menus, view switches, transport, master level and export. Use F6, F7 and F9 to switch between Channel Rack, Piano Roll and Mixer.
- The full-height Browser includes a Project tab with channels, patterns and effects. Folders and Online retain library access.
- Adjust track volume and pan in the Playlist. Drag the pan control up or down. Double-click either control to reset. M and S toggle mute and solo.
- Piano Roll has a dedicated tool panel with velocity, transposition, chord, quantize and octave controls, plus a beat ruler.
- Mixer channels now have tinted strips, colored labels and level meters with separate signal, warning and peak colors.

## New in 0.5.2

- Centered transport, large time readout, track numbers, solid clips and separate pan and width controls above each mixer fader.
- Click a disconnected insert to reload the last saved state. Right-click for manual reload. Changes since the snapshot may be lost.
- Pick an MP4 directly from View → Video monitor.

## New in 0.5.1

- Choose an audio clip in the Inspector and open Pitch editor. Press Space or Solo clip to audition the clip without mixer processing or other tracks. Click the ruler to set the starting point. Loop repeats the clip. Switch between Original and Tuned to check pitch changes. Closing the editor stops the preview.
- Each mixer strip starts with ten slots. Scroll to the bottom of Inserts and press + for one more. Empty extensions are temporary. Occupied slots above ten are saved with the project.

## New in 0.5.0

- File opens the demo in memory. Changes to the demo are discarded. Saved projects take their display name from the parent folder. Back up your work before upgrading.
- Click a triangle beside a track name to fold its children. The routing lines follow the selected mixer strip. The Channel Rack adds samples, Prism patches and track effects.
- In the Inspector, select an audio clip and open Pitch editor. Drag detected segments up or down. This experimental tool is for dry, forward-playing solo vocals. It writes the Pitch automation lane across the track. Overlapping clips are affected.
- Right-click Rustle dials to create automation in the Automation editor. External controls are accessible through the host parameter list. Automation is not a movable Playlist object. Rustle EQ has seven adjustable bell filters in addition to the tone controls. Pulse in Space applies a rhythmic gate.
- View → Project notes opens a floating text window. Notes use a .rustle.notes.txt sidecar. View → Video monitor opens the video picker directly. Unless already configured, the first video offers a one-time verified FFmpeg download (39 MB, imageio-ffmpeg via PyPI) for offline playback. Uncheck Mute video for reference audio during playback. This sound is excluded from exports. Preview is RGB8 at source dimensions and follows frame timestamps. Full-session WAV export can also write an MKV with the original video stream and the mix as PCM, keeping both streams at full duration. Video is not copied into the project. Reopen it for each session.
- Audio settings can advance a take by a measured number of milliseconds. This trims the start of the recorded take. Leave it at zero until you have measured your own setup.
- Processing history is carried across compatible live edits. Undo history is limited to 30 changes. The startup notification follows Windows sound settings.

## Compatibility

- Shared WASAPI input and output. Choose audio devices in Settings. No ASIO or exclusive mode. MIDI input supports note and velocity messages, with optional recording during playback. Live MIDI monitoring uses a direct preview path.
- WAV, MP3, FLAC, Ogg Vorbis and standard MIDI import. WAV export supports 16/24-bit PCM and 32-bit float. A loop selection excludes tails.
- Experimental FLP import makes a new Rustle copy. The importer reads a subset of tempo, playlist, pattern and note events, looks for samples beside the project and in pinned folders and substitutes Prism when needed. It cannot restore FL Studio plugin state, mixer settings, automation, all edits or proprietary instruments.
- Isolated stereo VST3 effects with WaveShell discovery. Compatibility varies by plugin, version, license and hardware. No VST2, VST instruments, CLAP or AAX. Some plugin graphics may update slowly.
- Windows dialogs use the system language. The Rustle interface is in English.

## Updates

The app checks GitHub Releases on startup and every five minutes. It verifies an Ed25519 signature before offering an update. A saved, stopped, idle session can restart automatically after 30 seconds. Settings → Updates lets you require a click. The installer does not include a Windows Authenticode certificate. This repository distributes binaries and documentation.



