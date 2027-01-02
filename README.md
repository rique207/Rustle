# Rustle

**A free, open source music studio for Windows, with the plugins already inside. It is a DAW that AI can work in: an MCP server is built in.**

Rustle is a digital audio workstation (DAW) inspired by programs like FL Studio and BandLab. You get patterns, a Piano Roll, a Playlist and a mixer, plus instruments and effects to finish a song without hunting for external plugins. It is free for anyone to use, and all of its code is here.

### [Download for Windows x64](https://github.com/rique207/Rustle/releases/latest/download/Rustle-Setup-x64.exe)

[All releases and what changed](https://github.com/rique207/Rustle/releases)

![The Playlist and the mixer in Rustle](Playlist.png)

## Why Rustle

- **Free and open source.** No paid version, no trial and no locked features. The code is under the MIT License: use it, change it and share it.
- **Ready when you install it.** 29 effects, a synthesizer and a sampler come built in, all with their own windows and presets.
- **Made for AI too.** Rustle is a DAW with MCP (Model Context Protocol) built in. Connect Claude, ChatGPT Codex, Cursor or any other AI app that supports MCP, and it can write, arrange, mix and export in the song you have open. [How it works](#ai-control-with-mcp).
- **Your plugins still work.** Rustle also loads VST3 instruments and effects. Each one runs in its own process, so a plugin that crashes does not have to take your song with it. Compatibility varies between plugins.

## What you can do

**Write**
- Click beats in the Channel Rack, or drop your own samples on it.
- Search more than 13,000 free sounds in the **Online** tab of the browser: drums, instruments, voices and effects from over 50 public domain (CC0) collections, without a search limit. Results from [Lots of Sounds](https://www.lotsofsounds.com) and [Freesound](https://freesound.org) (through [Openverse](https://openverse.org)) are added. Search in English or with common Portuguese words.
- Play and draw notes in the Piano Roll, with chords, quantize, strum, arpeggio, chop and more.
- Ask Ideas for melodies, chords, bass and drums in 47 styles, from funk, samba and piseiro to Afrobeats, trap, house and jazz. Each idea is worked out at that moment, not picked from a list. It runs on your computer, without internet.

**Arrange**
- Build the song in the Playlist with patterns, audio and automation clips.
- Right-click any knob or fader to automate it.
- Tune vocals note by note in the Pitch Editor. It keeps the natural movement of the voice.

**Mix and finish**
- Mix with sends, sidechain, track folders and track presets.
- Let Auto Mix balance the tracks and Auto Master set the final loudness. They use your own plug-ins first when they know them, such as FabFilter, Valhalla and Auto-Tune, and the built-in effects for the rest. You can compare before and after, and undo it all at once.
- Export to WAV, MP3, FLAC, OGG and more. Formats other than WAV use FFmpeg.

**Make it yours**
- Choose one of 15 themes, any accent color, or your own picture as the background.
- Change the keyboard shortcuts.
- Choose the language of the interface in Settings > Appearance. More languages can be added without a new version, and you can make your own translation.

## Built-in plugins

![Choosing a built-in effect in Rustle](Plugins.png)

| | |
|---|---|
| **Instruments** | Flux (synthesizer with ready sounds you can edit), Vault (sampler with 117 instruments and drum kits, six of them with recorded drums, your own samples and SFZ files) |
| **EQ and filter** | Parametric EQ with up to 16 dynamic bands, Tube EQ, Motion Filter |
| **Dynamics** | Compressor, Opto Leveler, FET Punch, Bus Glue, Multiband, Limiter, Noise Gate, Transient Punch |
| **Voice** | Voice Tune, De-esser, Vocoder |
| **Color and distortion** | Soft Clip, Glow, Overdrive, Tape Machine, Bit Crusher |
| **Space** | Reverb, Echo Delay, Stereo Width |
| **Movement** | Chorus, Flanger, Phaser, Orbit, Tremolo & Pan, Frequency Shifter |
| **Rhythm** | Beat Warp |

## AI control with MCP

**Rustle is a DAW that supports MCP.** [MCP](https://modelcontextprotocol.io) is the open standard that lets AI apps use other programs. The server is part of Rustle, so there is nothing else to install and no account or key to set up.

You write something like this in your AI app, and it happens in Rustle while you watch:

> Make a 140 bpm trap beat in C minor with a dark piano melody, an 808 that follows the kick and hi-hat rolls. Mix it and export it as a WAV on my desktop.

### Connect once

1. Open **Settings > AI** in Rustle (F10 opens the settings).
2. Click **Connect** next to your AI app. Rustle finds Claude, Claude Code, ChatGPT Codex, Cursor, VS Code, Gemini CLI, Windsurf and LM Studio.
3. Close the AI app completely and open it again.

That is all, and only once. From then on the AI reaches Rustle by itself. If Rustle is closed, it opens when the AI needs it. Updates of Rustle keep the connection.

### Connect by hand

Any other app that can start a local (stdio) MCP server works too. **Settings > AI** has a button that copies this with the right path for your computer:

```json
{
  "mcpServers": {
    "rustle": {
      "command": "C:\\Users\\YOUR NAME\\AppData\\Local\\Programs\\Rustle\\Rustle.exe",
      "args": ["--mcp"]
    }
  }
}
```

| App | Where it goes |
|---|---|
| **Claude** | Settings > Developer > Edit Config (`claude_desktop_config.json`) |
| **Claude Code** | `claude mcp add --scope user rustle -- "%LOCALAPPDATA%\Programs\Rustle\Rustle.exe" --mcp` in Command Prompt |
| **Cursor** | `.cursor\mcp.json` in your user folder |
| **VS Code** | `MCP: Open User Configuration`. The list is called `servers` there, and the entry also needs `"type": "stdio"` |
| **ChatGPT Codex** | `.codex\config.toml`, as `[mcp_servers.rustle]` with `command = '…\Rustle.exe'` and `args = ["--mcp"]` |

### What an AI can do

| | |
|---|---|
| **Songs** | Start, open and save songs, set the tempo, swing and length, read everything that is in them |
| **Notes** | Write patterns as notes or as drum grids, with velocity, chance and rolls. Ask Ideas for parts in 47 styles |
| **Sounds** | Use all 117 instruments and kits, the synthesizer presets, your VST3 instruments, your sample folders and the free online sounds |
| **Arrangement** | Place, move, trim, fade, split and copy clips, also audio. Turn clips into audio |
| **Mixing** | Levels, panning, groups, sends, sidechain, all effects with every setting, and the parameters of your VST3 plug-ins by name. Automation for all of them. Auto Mix and Auto Master |
| **Checking** | Measure loudness, peaks, stereo and tone of the mix and of every track |
| **Files** | Import audio and MIDI. Export the mix, stems and MIDI |
| **Everything else** | See the Rustle window and use it with mouse and keyboard, so menus, editors, themes and settings are within reach too |

### Good to know

- **You stay in control.** Every change shows up at once and is an undo step: Ctrl Z takes it back. The AI cannot replace files unless it is told to.
- **It stays on your computer.** The open Rustle only answers programs on the same computer that know a secret it makes anew at every start. What the AI reads from your song goes to the AI app you connected, under the terms of that app.
- **AI models do not hear.** They work from notes and measurements, so your ears have the last word.
- Windows of VST3 plug-ins from other makers belong to those plug-ins. The AI sets their parameters, but does not click in their windows. Knobs of such plug-ins do not go back with undo.
- To switch it off, turn off **Let AI apps work in Rustle** in Settings > AI.
- **It does not connect?** Close the AI app completely, also in the tray next to the clock, and open it again. If you moved Rustle to another folder, click Disconnect and then Connect.

## Installing and updating

1. Download the installer above and run it. You need 64-bit Windows.
2. The installer has no Windows certificate, so Windows may show a warning the first time. See the [code signing policy](CODE_SIGNING.md), which also covers privacy.
3. New versions appear under **Updates** inside Rustle. Each one is checked against a signature, and nothing is installed until you click.

Back up important projects before you update. A project that uses newer effects needs that version of Rustle, or a later one, to sound the same.

## Contributing

Bug reports, ideas and code are welcome in [Issues](https://github.com/rique207/Rustle/issues) and pull requests. Rustle is written in Rust. [BUILDING.md](BUILDING.md) explains how to build, test and package it.

## License

Rustle is open source under the [MIT License](LICENSE). Bundled components keep their own licenses: see [Licenses.txt](Licenses.txt) and [PortAudio-License.txt](PortAudio-License.txt).

The online sounds are listed in [sounds/catalogue.txt](sounds/catalogue.txt) with the page of every collection. Do you know another CC0 collection? Tell us in an issue.

The recorded drums come from [Virtuosity Drums](https://github.com/sfzinstruments/virtuosity_drums) by Versilian Studios, which is in the public domain (CC0). Thank you!

Rustle is an independent project. It is not affiliated with or endorsed by Image-Line (FL Studio) or BandLab.
