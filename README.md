# Rustle

**A free, open source music studio for Windows, with the plugins already inside.**

Rustle is a digital audio workstation (DAW) inspired by programs like FL Studio and BandLab. You get patterns, a Piano Roll, a Playlist and a mixer, plus instruments and effects to finish a song without hunting for external plugins. It is free for anyone to use, and all of its code is here.

### [Download for Windows x64](https://github.com/rique207/Rustle/releases/latest/download/Rustle-Setup-x64.exe)

[All releases and what changed](https://github.com/rique207/Rustle/releases)

![The Playlist and the mixer in Rustle](Playlist.png)

## Why Rustle

- **Free and open source.** No paid version, no trial and no locked features. The code is under the MIT License: use it, change it and share it.
- **Ready when you install it.** 29 effects, a synthesizer and a sampler come built in, all with their own windows and presets.
- **Your plugins still work.** Rustle also loads VST3 instruments and effects. Each one runs in its own process, so a plugin that crashes does not have to take your song with it. Compatibility varies between plugins.

## What you can do

**Write**
- Click beats in the Channel Rack, or drop your own samples on it.
- Play and draw notes in the Piano Roll, with chords, quantize, strum, arpeggio, chop and more.
- Ask Ideas for melodies, chords, bass and drums in 47 styles, from funk, samba and piseiro to Afrobeats, trap, house and jazz. Each idea is worked out at that moment, not picked from a list. It runs on your computer, without internet.

**Arrange**
- Build the song in the Playlist with patterns, audio and automation clips.
- Right-click any knob or fader to automate it.
- Tune vocals note by note in the Pitch Editor.

**Mix and finish**
- Mix with sends, sidechain, track folders and track presets.
- Let Auto Mix balance the tracks and Auto Master set the final loudness. They use your own plug-ins first when they know them, such as FabFilter, Valhalla and Auto-Tune, and the built-in effects for the rest. You can compare before and after, and undo it all at once.
- Export to WAV, MP3, FLAC, OGG and more. Formats other than WAV use FFmpeg.

**Make it yours**
- Choose one of 15 themes, any accent color, or your own picture as the background.
- Change the keyboard shortcuts.

## Built-in plugins

![Choosing a built-in effect in Rustle](Plugins.png)

| | |
|---|---|
| **Instruments** | Flux (synthesizer with ready sounds you can edit), Vault (sampler with 117 instruments and drum kits, your own samples and SFZ files) |
| **EQ and filter** | Parametric EQ with up to 16 dynamic bands, Tube EQ, Motion Filter |
| **Dynamics** | Compressor, Opto Leveler, FET Punch, Bus Glue, Multiband, Limiter, Noise Gate, Transient Punch |
| **Voice** | Voice Tune, De-esser, Vocoder |
| **Color and distortion** | Soft Clip, Glow, Overdrive, Tape Machine, Bit Crusher |
| **Space** | Reverb, Echo Delay, Stereo Width |
| **Movement** | Chorus, Flanger, Phaser, Orbit, Tremolo & Pan, Frequency Shifter |
| **Rhythm** | Beat Warp |

## Installing and updating

1. Download the installer above and run it. You need 64-bit Windows.
2. The installer has no Windows certificate, so Windows may show a warning the first time. See the [code signing policy](CODE_SIGNING.md), which also covers privacy.
3. New versions appear under **Updates** inside Rustle. Each one is checked against a signature, and nothing is installed until you click.

Back up important projects before you update. A project that uses newer effects needs that version of Rustle, or a later one, to sound the same.

## Contributing

Bug reports, ideas and code are welcome in [Issues](https://github.com/rique207/Rustle/issues) and pull requests. Rustle is written in Rust. [BUILDING.md](BUILDING.md) explains how to build, test and package it.

## License

Rustle is open source under the [MIT License](LICENSE). Bundled components keep their own licenses: see [Licenses.txt](Licenses.txt) and [PortAudio-License.txt](PortAudio-License.txt).

Rustle is an independent project. It is not affiliated with or endorsed by Image-Line (FL Studio) or BandLab.
