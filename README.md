# sth-wow-chat

Voice chat for World of Warcraft on Linux, through your own Whisper server. Press a channel key and speak: the words are typed into WoW's chat in that channel and sent. Built for a Steam Controller on Bazzite's game mode (gamescope) and for WoW under Hyprland, and runs as a systemd user service.

- **Channel keys** (F13 to F17 by default): tap one and it records until you pause, or press it again to stop sooner. Hold one and it records until you let go. Then it presses Enter to open chat, types the channel's prefix and your words, and presses Enter.
- **Listen key** (F19 by default): hold it and it starts recording with no channel chosen yet. The channel key that comes next picks the channel, even if it arrives just after you let go. That is made for a Steam Input radial menu: hold R4 to send F19 and steer the gyro wheel, and let go on a slice that sends a channel key. Letting go with no slice picked sends to the channel WoW last used.
- A short sound plays when it starts listening, when it sends, and when it heard nothing or the server failed (freedesktop sounds through `pw-play`).
- Speech goes to any OpenAI-compatible `/v1/audio/transcriptions` endpoint. Quiet recordings are raised before sending; a recording with no speech, or Whisper's "thank you" filler, sends nothing.
- Text is typed as US-layout key presses on a virtual kernel keyboard (`/dev/uinput`), so it reaches games under gamescope and Wine. Characters with no US key (accents) are left out; curly quotes and dashes become plain ones.

Recording, pause detection, the Whisper client, key listening and the virtual keyboard come from the `sth-voice` crate in [sth-dictate](https://github.com/SeeThruHead/sth-dictate).

## Default keys

| Key | Does |
| --- | --- |
| F19 | listen: record now, channel picked by the next key |
| F13 | the channel WoW last used |
| F14 | `/s` say |
| F15 | `/p` party |
| F16 | `/g` guild |
| F17 | `/r` reply to the last whisper |

## Commands

    sth-wow-chat serve        listen for the keys and send what you say (the systemd service runs this)
    sth-wow-chat keys         print each key it hears and whether it came from an input device or the X display
    sth-wow-chat send <text>  wait a moment, then open chat and send the text, to check typing reaches the game
    sth-wow-chat test         send a second of silence to the endpoint and say how long it took

## Settings

`~/.config/sth-wow-chat/settings.json`, every field optional:

```json
{
  "endpoint": "http://192.168.0.149:8000/v1",
  "model": null,
  "microphone": null,
  "pause_seconds": 1.0,
  "voice_level": 150,
  "listen_key": "F19",
  "channels": { "F13": "", "F14": "/s", "F15": "/p", "F16": "/g", "F17": "/r" },
  "keys_from": "devices",
  "x_display": ":0",
  "sounds": "/usr/share/sounds/freedesktop/stereo"
}
```

- `keys_from`: `devices` reads the keys from the kernel's input devices (Hyprland). `x` reads them from the X display named by `x_display`, which is where Steam Input's keys arrive in gamescope's game mode. Reading keys never takes them away from the game.
- `microphone`: a PipeWire node name for `pw-record --target`; the default source when left out.
- `listen_key`: `null` turns the listen key off. Key names are the kernel's without `KEY_` (F13, KP1, PAUSE).

## Install

    brew install seethruhead/tap/sth-wow-chat
    systemctl --user link "$(brew --prefix)/opt/sth-wow-chat/share/systemd/user/sth-wow-chat.service"
    systemctl --user enable --now sth-wow-chat

It needs read access to `/dev/input/event*` and write access to `/dev/uinput` (Bazzite gives the seat's user both; elsewhere, the input group and a uinput rule), plus `pw-record` and `pw-play`.

## Build and test

    cargo test
    cargo clippy --all-targets

## Release

Tag `vX.Y.Z` and push it, then point `Formula/sth-wow-chat.rb` in seethruhead/homebrew-tap at the new tag's archive and its sha256.
