mod capture;
mod chat;
mod settings;
mod xkeys;

use capture::Capture;
use chat::{Command, Input, Key, Phase, Sound};
use evdev::KeyCode;
use settings::{Keys, KeysFrom, Settings};
use std::path::{Path, PathBuf};
use std::process::{Command as Process, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};
use sth_voice::devices::{self, Heard};
use sth_voice::keys::{KeyEvent, KeyState};
use sth_voice::listening::Tuning;
use sth_voice::recorder::PipeWire;
use sth_voice::transcription::{Transcriber, Whisper};
use sth_voice::typing::Keyboard;
use sth_voice::wav;

const CHAT_OPENS: Duration = Duration::from_millis(150);
const BEFORE_ENTER: Duration = Duration::from_millis(50);
const KEYBOARD_NOTICED: Duration = Duration::from_secs(1);

const USAGE: &str = "sth-wow-chat: voice chat for World of Warcraft through your own Whisper server.
Press a channel key and speak: it records until you pause (or until you let go, if you hold the key, or press
it again), then opens chat, types the channel and your words, and presses Enter. The listen key starts
recording with no channel yet; the channel key that comes next picks it, so a Steam radial menu can choose
the channel when you let go.

usage:
  sth-wow-chat serve        listen for the keys and send what you say (run by the systemd user service)
  sth-wow-chat test         send a second of silence to the endpoint and say how long it took
  sth-wow-chat keys        print the keys it hears and whether they came from an input device or the X display
  sth-wow-chat send <text>  wait a moment, then open chat and send the text, to check typing reaches the game
  sth-wow-chat --version

settings: ~/.config/sth-wow-chat/settings.json (endpoint, model, microphone, pause_seconds, voice_level,
listen_key, channels, keys_from (devices or x), x_display, sounds)";

struct Ports {
    keys: Keys,
    microphone: PipeWire,
    tuning: Tuning,
    transcriber: Arc<Whisper>,
    keyboard: Keyboard,
    sounds: PathBuf,
    inbox: Sender<Input>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn whisper(settings: &Settings) -> Whisper {
    Whisper { endpoint: settings.endpoint.clone(), model: settings.model.clone() }
}

fn key_of(keys: &Keys, code: u16) -> Option<Key> {
    if keys.listen == Some(code) {
        return Some(Key::Listen);
    }
    keys.channels.get(&code).map(|prefix| Key::Channel(prefix.clone()))
}

fn input_of(keys: &Keys, event: KeyEvent) -> Option<Input> {
    let key = key_of(keys, event.code)?;
    match event.state {
        KeyState::Down => Some(Input::Down { key, at: event.at }),
        KeyState::Up => Some(Input::Up { key, at: event.at }),
        KeyState::Repeat => None,
    }
}

fn hear_keys(settings: &Settings, keys: Keys, inbox: Sender<Input>) {
    let (heard, events) = channel::<KeyEvent>();
    match settings.keys_from {
        KeysFrom::X => xkeys::listen(settings.x_display.clone(), keys.codes(), heard),
        KeysFrom::Devices => from_devices(keys.codes(), heard),
    }
    std::thread::spawn(move || {
        events
            .iter()
            .filter_map(|event| input_of(&keys, event))
            .take_while(|input| inbox.send(input.clone()).is_ok())
            .for_each(drop)
    });
}

fn from_devices(codes: Vec<u16>, heard: Sender<KeyEvent>) {
    let (raw, from_devices) = channel::<Heard>();
    devices::listen(codes, raw);
    std::thread::spawn(move || {
        from_devices
            .iter()
            .filter_map(|event| match event {
                Heard::Key(key) => Some(key),
                Heard::Devices(_) => None,
            })
            .take_while(|key| heard.send(*key).is_ok())
            .for_each(drop)
    });
}

fn play(sounds: &Path, sound: Sound) {
    let name = match sound {
        Sound::Start => "message-new-instant.oga",
        Sound::Sent => "complete.oga",
        Sound::Failed => "dialog-error.oga",
    };
    let _ = Process::new("pw-play")
        .arg(sounds.join(name))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|mut child| std::thread::spawn(move || child.wait()));
}

fn send_line(keyboard: &Keyboard, line: &str) -> Result<(), String> {
    keyboard.press(&[KeyCode::KEY_ENTER])?;
    std::thread::sleep(CHAT_OPENS);
    keyboard.type_text(line)?;
    std::thread::sleep(BEFORE_ENTER);
    keyboard.press(&[KeyCode::KEY_ENTER])
}

fn transcribe(ports: &Ports, samples: Vec<i16>) {
    let transcriber = ports.transcriber.clone();
    let inbox = ports.inbox.clone();
    std::thread::spawn(move || {
        let result = transcriber.transcribe(&wav::wav(&wav::louder(&samples)));
        let _ = inbox.send(Input::Transcribed(result));
    });
}

fn start_recording(ports: &Ports) -> Option<Capture> {
    capture::start(&ports.microphone, ports.tuning, ports.inbox.clone())
        .inspect_err(|why| {
            eprintln!("{why}");
            let _ = ports.inbox.send(Input::Captured { samples: vec![], spoke: false });
        })
        .ok()
}

fn run(command: Command, recording: Option<Capture>, ports: &Ports) -> Option<Capture> {
    match command {
        Command::StartRecording => recording.or_else(|| start_recording(ports)),
        Command::StopRecording => {
            if let Some(capture) = recording {
                capture.stop();
            }
            None
        }
        Command::Transcribe(samples) => {
            transcribe(ports, samples);
            recording
        }
        Command::Send(line) => {
            if let Err(why) = send_line(&ports.keyboard, &line) {
                eprintln!("{why}");
            }
            recording
        }
        Command::Play(sound) => {
            play(&ports.sounds, sound);
            recording
        }
        Command::Report(message) => {
            eprintln!("{message}");
            recording
        }
    }
}

fn serve(settings: Settings) -> Result<(), String> {
    let keys = settings.keys()?;
    let (sender, inbox) = channel();
    hear_keys(&settings, keys.clone(), sender.clone());
    let ports = Ports {
        keys,
        microphone: PipeWire { target: settings.microphone.clone() },
        tuning: Tuning::new(settings.pause_seconds, settings.voice_level),
        transcriber: Arc::new(whisper(&settings)),
        keyboard: Keyboard::create("sth-wow-chat keyboard")?,
        sounds: settings.sounds.clone(),
        inbox: sender,
    };
    eprintln!("Ready: {} channel keys{}", ports.keys.channels.len(), listen_note(&ports.keys));
    inbox.iter().fold((Phase::Idle, None), |(phase, recording), input| {
        let (next, commands) = chat::step(phase, input);
        (next, commands.into_iter().fold(recording, |recording, command| run(command, recording, &ports)))
    });
    Ok(())
}

fn listen_note(keys: &Keys) -> &'static str {
    match keys.listen {
        Some(_) => " and a listen key",
        None => "",
    }
}

fn show_keys(settings: Settings) -> Result<(), String> {
    let keys = settings.keys()?;
    let (x_heard, x_events) = channel::<KeyEvent>();
    let (devices_heard, device_events) = channel::<KeyEvent>();
    xkeys::listen(settings.x_display.clone(), keys.codes(), x_heard);
    from_devices(keys.codes(), devices_heard);
    println!("Press the keys (Ctrl+C to stop). Each line says where the key arrived and what it means.");
    let x_keys = keys.clone();
    std::thread::spawn(move || x_events.iter().for_each(|event| print_key("X display", &x_keys, event)));
    device_events.iter().for_each(|event| print_key("input device", &keys, event));
    Ok(())
}

fn print_key(source: &str, keys: &Keys, event: KeyEvent) {
    let meaning = match key_of(keys, event.code) {
        Some(Key::Listen) => "listen".to_string(),
        Some(Key::Channel(prefix)) if prefix.is_empty() => "channel: the last one used".to_string(),
        Some(Key::Channel(prefix)) => format!("channel {prefix}"),
        None => "not used".to_string(),
    };
    println!("{source}: {:?} {:?} ({meaning})", KeyCode::new(event.code), event.state);
}

fn test(settings: &Settings) -> Result<(), String> {
    let started = Instant::now();
    whisper(settings).transcribe(&wav::wav(&wav::silence(1.0)))?;
    println!("Endpoint OK, answered in {} ms", started.elapsed().as_millis());
    Ok(())
}

fn send(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("send needs the text to send, like: sth-wow-chat send /s hello".into());
    }
    let keyboard = Keyboard::create("sth-wow-chat keyboard")?;
    std::thread::sleep(KEYBOARD_NOTICED);
    send_line(&keyboard, text)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let settings = || Settings::load(&home());
    let outcome = match args.get(1).map(String::as_str).unwrap_or_default() {
        "serve" => settings().and_then(serve),
        "test" => settings().and_then(|settings| test(&settings)),
        "keys" => settings().and_then(show_keys),
        "send" => send(&args[2..].join(" ")),
        "--version" => {
            println!("sth-wow-chat {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err(USAGE.into()),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
