# sth-wow-chat

Voice chat for World of Warcraft on Linux, through your own Whisper server. Press a channel key and speak: the words are typed into WoW's chat in that channel and sent. Built for a Steam Controller on Bazzite's game mode (gamescope) and for WoW under Hyprland, and runs as a systemd user service.

Keys are combos (a key with exact modifiers, like Ctrl+Shift+F3), because Steam Input's keyboard stops at F12 and WoW must not have them bound. A combo matches only with exactly its modifiers held (left or right hand), so Ctrl+Shift+F3 never fires on a plain F3.

- **Channel keys** (Ctrl+Shift+F2 to F6 by default): tap one and it records until you pause, or press it again to stop sooner. Hold one and it records until you let go. Then it presses Enter to open chat, types the channel's prefix and your words, and presses Enter.
- **Listen key** (Ctrl+Shift+F1 by default): hold it and it starts recording with no channel chosen yet. The channel key that comes next picks the channel, even if it arrives just after you let go. That is made for a Steam Input radial menu: a long press of Select sends the listen combo and turns the gyro into the channel wheel, and letting go fires the slice's channel combo. Letting go with no slice picked sends to the channel WoW last used.
- A short sound plays when it starts listening, when it sends, and when it heard nothing or the server failed (freedesktop sounds through `pw-play`).
- Speech goes to any OpenAI-compatible `/v1/audio/transcriptions` endpoint. Quiet recordings are raised before sending; a recording with no speech, or Whisper's "thank you" filler, sends nothing.
- Text is typed as US-layout key presses on a virtual kernel keyboard (`/dev/uinput`), so it reaches games under gamescope and Wine. Characters with no US key (accents) are left out; curly quotes and dashes become plain ones.

Recording, pause detection, the Whisper client, key listening and the virtual keyboard come from the `sth-voice` crate in [sth-dictate](https://github.com/SeeThruHead/sth-dictate).

## Default keys

| Combo | Does |
| --- | --- |
| Ctrl+Shift+F1 | listen: record now, channel picked by the next combo |
| Ctrl+Shift+F2 | `/s` say |
| Ctrl+Shift+F3 | `/p` party |
| Ctrl+Shift+F4 | `/g` guild |
| Ctrl+Shift+F5 | `/r` reply to the last whisper |
| Ctrl+Shift+F6 | the channel WoW last used |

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
  "listen_key": "ctrl+shift+F1",
  "channels": {
    "ctrl+shift+F2": "/s", "ctrl+shift+F3": "/p", "ctrl+shift+F4": "/g",
    "ctrl+shift+F5": "/r", "ctrl+shift+F6": ""
  },
  "keys_from": "devices",
  "x_display": ":0",
  "sounds": "/usr/share/sounds/freedesktop/stereo"
}
```

- `keys_from`: `devices` reads the keys from the kernel's input devices (Hyprland). `x` reads them from the X display named by `x_display`, which is where Steam Input's keys arrive in gamescope's game mode. Reading keys never takes them away from the game.
- `microphone`: a PipeWire node name for `pw-record --target`; the default source when left out.
- `listen_key` and the `channels` keys are combos: modifiers (`ctrl`, `shift`, `alt`, `super`) then one key, joined by `+`. Key names are the kernel's without `KEY_` (F1, KP1, PAUSE). `listen_key: null` turns the listen key off.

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
