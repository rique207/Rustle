# Code signing policy

Rustle has no Windows certificate yet, so Windows may warn about the installer. We are preparing to ask the [SignPath Foundation](https://signpath.org), which signs open source programs for free. This page will say so once they accept. Until then no file of Rustle carries their signature.

What protects updates today: every installer on the [releases page](https://github.com/rique207/Rustle/releases) comes with a detached Ed25519 signature, and Rustle refuses an update that does not match it.

## Who does what

- Committer and reviewer: [rique207](https://github.com/rique207). Changes from anybody else are reviewed before they are merged.
- Approver of every signed release: [rique207](https://github.com/rique207).

Only files that are built from the source in this repository get signed. Components of others, such as PortAudio, are included as they are.

## Privacy

Rustle has no account, no telemetry and no advertising. Songs, recordings and settings stay on your computer. It connects to the internet only for these things:

- **Updates.** Rustle asks GitHub for the newest release. An update is downloaded when you ask for it. See the [GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies/github-privacy-statement).
- **Online sounds.** When you search there, your words go to [Openverse](https://openverse.org/privacy), and previews come from [Freesound](https://freesound.org/help/privacy/).
- **FFmpeg.** If you choose to install it for MP3 and other formats, it is downloaded from the Python package index.

Plug-ins of other makers have rules of their own.

## Removing Rustle

Use **Installed apps** in the Windows settings, or `Uninstall.exe` in the folder of Rustle. Your projects are not deleted.
