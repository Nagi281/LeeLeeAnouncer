# Lee Lee Closing Announcer

A small Windows 7 (64-bit) program that reminds shoppers at Lee Lee International Supermarket that the store is about to close. It plays voice announcements on a schedule and mutes other sound, such as music in a browser.

**Coded by Claude** (Anthropic's AI assistant).

## Features

- Scheduled announcements that get more urgent toward closing time
- Mutes other programs during each announcement
- Keeps them muted from closing time until the next morning
- Holiday and special-day closing times, including "closed all day"
- Test, stop, skip today and unmute buttons
- Replaceable audio clips (WAV or MP3)
- Starts with Windows

## Default schedule

| Time    | Announcement       | Other sound               |
|---------|--------------------|---------------------------|
| 8:30 PM | 30 minutes left    | Muted during the clip     |
| 8:45 PM | 15 minutes left    | Muted during the clip     |
| 8:50 PM | 10 minutes left    | Muted during the clip     |
| 8:55 PM | 5 minutes left     | Muted during the clip     |
| 9:00 PM | Store is closed    | Muted until 8:30 AM       |
| 9:05 PM | Final call         | Stays muted               |

Times are relative to closing time, so they move when the closing time changes.

## Install

1. Put `LeeLeeAnnouncer.exe` and the `audio` folder together in a folder such as `C:\LeeLee`.
2. Run `LeeLeeAnnouncer.exe`. The first run turns on **Start with Windows**.
3. Make sure Windows logs in after a restart, so the program can start.

## Use

- **Play / test** plays the selected announcement.
- **Change audio file...** replaces the selected clip.
- **Save hours** sets the normal closing time and the time music comes back.
- **Add / update** sets a holiday closing time (date as `YYYY-MM-DD`).
- The **X** button only minimizes. **Exit program** closes it and unmutes.

The program writes these files next to the `.exe`:

| File         | Contents                          |
|--------------|-----------------------------------|
| `config.txt` | Hours, announcements and holidays |
| `state.txt`  | What is muted or skipped          |
| `log.txt`    | What played and when              |

## Build from source

The program is written in Rust. Use **Rust 1.77.2**, because newer standard toolchains no longer target Windows 7.

```
rustup toolchain install 1.77.2
cargo +1.77.2 build --release
```

The result is `target\release\LeeLeeAnnouncer.exe`. Building on Windows needs the Visual Studio C++ Build Tools. These Windows build steps have not been tested: the released `.exe` was cross-compiled on Linux.

Run the schedule tests with:

```
cargo +1.77.2 test
```

## Voice clips

The clips in `audio` were generated with the Kokoro text-to-speech model (Apache 2.0 license). To change the wording, edit `make_clips.py` and follow the instructions at the top of that file. You can also use your own recordings.

## Testing status

The schedule logic has unit tests, and the window and timing were checked in Wine set to Windows 7. Muting of other programs could not be tested there. Check it on the store PC with **Play / test** while music is playing.

## Project layout

```
src/main.rs       entry point
src/app.rs        window, buttons and timer
src/audio.rs      muting and playback
src/schedule.rs   scheduling rules and tests
audio/            voice clips
make_clips.py     voice clip generator
build.rs          embeds the Windows manifest
```
