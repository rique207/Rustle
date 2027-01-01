# Building Rustle
Install Rust for Windows x64 (GNU toolchain with MinGW-w64 and windres, or MSVC with Windows build tools). From the source directory run:

```powershell
cargo build --release --locked
cargo test --release --locked -- --test-threads=1
```

For tests, set LOCALAPPDATA to an isolated disposable profile, never to a live profile. Some tests require optional local drivers, plugins and FFmpeg and are ignored by default.

## Checking a VST3 editor on Windows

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

## Languages

Every language is a text file in `languages`: the English text, a tab and the translation. `{}` stands for a name or a number and has to appear as often in the translation. `languages/list.txt` names them. Rustle reads that list and the files from the main branch, so a new language also reaches copies that are already installed. `cargo test lang::` checks all of them.

`vendor/egui` is egui 0.31.1 with one addition, `src/words.rs`, which looks up every text before it is drawn. Text fields are left alone.

## Packaging

For packaging, place the release executable one directory above the source/package directory. Provide the plain Windows x64 PortAudio DLL named libportaudio64bit.dll and its license alongside setup.nsi. Run NSIS makensis with /DVERSION=<version> setup.nsi. See Licenses.txt and PortAudio-License.txt. The detached update signature is produced only by the publisher using its private signing key, which is not included. The public verification key is included.

`vendor/iroh` is iroh 1.7.0 (MIT or Apache-2.0), used for the co-op. Only its `cdylib` crate type and its examples and tests are gone, because MinGW cannot link that DLL.
