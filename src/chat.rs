use sth_voice::listening;

pub const HOLD_SECONDS: f64 = 0.4;

#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Listen,
    Channel(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Recording { channel: Option<String>, since: f64, held: bool },
    Stopping { channel: Option<String> },
    Transcribing { channel: Option<String> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Down { key: Key, at: f64 },
    Up { key: Key, at: f64 },
    Paused,
    Captured { samples: Vec<i16>, spoke: bool },
    Transcribed(Result<String, String>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    Start,
    Sent,
    Failed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    StartRecording,
    StopRecording,
    Transcribe(Vec<i16>),
    Send(String),
    Play(Sound),
    Report(String),
}

pub fn line(channel: Option<&str>, text: &str) -> String {
    match channel.map(str::trim).filter(|prefix| !prefix.is_empty()) {
        Some(prefix) => format!("{prefix} {text}"),
        None => text.to_string(),
    }
}

fn channel_of(key: Key) -> Option<String> {
    match key {
        Key::Listen => None,
        Key::Channel(prefix) => Some(prefix),
    }
}

fn failed(why: &str) -> (Phase, Vec<Command>) {
    (Phase::Idle, vec![Command::Play(Sound::Failed), Command::Report(why.into())])
}

fn stop(channel: Option<String>) -> (Phase, Vec<Command>) {
    (Phase::Stopping { channel }, vec![Command::StopRecording])
}

fn captured(channel: Option<String>, samples: Vec<i16>, spoke: bool) -> (Phase, Vec<Command>) {
    if !spoke {
        return failed("Heard nothing to send");
    }
    (Phase::Transcribing { channel }, vec![Command::Transcribe(samples)])
}

fn transcribed(channel: Option<String>, result: Result<String, String>) -> (Phase, Vec<Command>) {
    let text = match result {
        Ok(text) => text,
        Err(why) => return failed(&why),
    };
    if listening::is_filler(&text) {
        return failed("Heard nothing to send");
    }
    let sent = line(channel.as_deref(), &text);
    (
        Phase::Idle,
        vec![Command::Send(sent.clone()), Command::Play(Sound::Sent), Command::Report(format!("Sent: {sent}"))],
    )
}

fn released(channel: Option<String>, since: f64, at: f64) -> (Phase, Vec<Command>) {
    if channel.is_none() || at - since >= HOLD_SECONDS {
        return stop(channel);
    }
    (Phase::Recording { channel, since, held: false }, vec![])
}

pub fn step(phase: Phase, input: Input) -> (Phase, Vec<Command>) {
    match (phase, input) {
        (Phase::Idle, Input::Down { key, at }) => (
            Phase::Recording { channel: channel_of(key), since: at, held: true },
            vec![Command::StartRecording, Command::Play(Sound::Start)],
        ),
        (Phase::Recording { channel: None, .. }, Input::Down { key, .. }) => stop(channel_of(key)),
        (Phase::Recording { channel, .. }, Input::Down { .. }) => stop(channel),
        (Phase::Recording { channel, since, held: true }, Input::Up { key, at })
            if channel_of(key.clone()) == channel =>
        {
            released(channel, since, at)
        }
        (Phase::Recording { channel: Some(channel), held: false, .. }, Input::Paused) => stop(Some(channel)),
        (Phase::Recording { channel, .. } | Phase::Stopping { channel }, Input::Captured { samples, spoke }) => {
            captured(channel, samples, spoke)
        }
        (Phase::Stopping { channel: None }, Input::Down { key: Key::Channel(prefix), .. }) => {
            (Phase::Stopping { channel: Some(prefix) }, vec![])
        }
        (Phase::Transcribing { channel: None }, Input::Down { key: Key::Channel(prefix), .. }) => {
            (Phase::Transcribing { channel: Some(prefix) }, vec![])
        }
        (Phase::Transcribing { channel }, Input::Transcribed(result)) => transcribed(channel, result),
        (phase, _) => (phase, vec![]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn party() -> Key {
        Key::Channel("/p".into())
    }

    fn run(inputs: Vec<Input>) -> (Phase, Vec<Command>) {
        inputs.into_iter().fold((Phase::Idle, vec![]), |(phase, done), input| {
            let (next, commands) = step(phase, input);
            (next, done.into_iter().chain(commands).collect())
        })
    }

    fn spoken() -> Input {
        Input::Captured { samples: vec![1; 8000], spoke: true }
    }

    fn sent(commands: &[Command]) -> Vec<String> {
        commands
            .iter()
            .filter_map(|command| match command {
                Command::Send(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_tap_records_until_the_pause_then_sends_to_its_channel() {
        let (phase, commands) = run(vec![
            Input::Down { key: party(), at: 0.0 },
            Input::Up { key: party(), at: 0.1 },
            Input::Paused,
            spoken(),
            Input::Transcribed(Ok("pull in five".into())),
        ]);
        assert_eq!(phase, Phase::Idle);
        assert_eq!(sent(&commands), ["/p pull in five"]);
        assert_eq!(commands.iter().filter(|command| **command == Command::StopRecording).count(), 1);
    }

    #[test]
    fn a_second_tap_stops_before_the_pause() {
        let (_, commands) = run(vec![
            Input::Down { key: party(), at: 0.0 },
            Input::Up { key: party(), at: 0.1 },
            Input::Down { key: party(), at: 3.0 },
            spoken(),
            Input::Transcribed(Ok("on my way".into())),
        ]);
        assert_eq!(sent(&commands), ["/p on my way"]);
    }

    #[test]
    fn holding_a_channel_key_records_through_pauses_until_release() {
        let (phase, _) = run(vec![Input::Down { key: party(), at: 0.0 }, Input::Paused]);
        assert!(matches!(phase, Phase::Recording { held: true, .. }));
        let (_, commands) =
            run(vec![Input::Down { key: party(), at: 0.0 }, Input::Paused, Input::Up { key: party(), at: 2.0 }]);
        assert!(commands.contains(&Command::StopRecording));
    }

    #[test]
    fn the_listen_key_records_and_the_wheel_picks_the_channel_on_release() {
        let (_, commands) = run(vec![
            Input::Down { key: Key::Listen, at: 0.0 },
            Input::Paused,
            Input::Down { key: Key::Channel("/g".into()), at: 2.0 },
            Input::Up { key: Key::Listen, at: 2.0 },
            spoken(),
            Input::Transcribed(Ok("anyone for the dungeon".into())),
        ]);
        assert_eq!(sent(&commands), ["/g anyone for the dungeon"]);
    }

    #[test]
    fn the_wheel_key_can_arrive_just_after_the_listen_key_is_let_go() {
        let (_, commands) = run(vec![
            Input::Down { key: Key::Listen, at: 0.0 },
            Input::Up { key: Key::Listen, at: 2.0 },
            Input::Down { key: Key::Channel("/s".into()), at: 2.01 },
            spoken(),
            Input::Transcribed(Ok("hello".into())),
        ]);
        assert_eq!(sent(&commands), ["/s hello"]);
    }

    #[test]
    fn letting_go_with_no_channel_sends_to_the_channel_wow_last_used() {
        let (_, commands) = run(vec![
            Input::Down { key: Key::Listen, at: 0.0 },
            Input::Up { key: Key::Listen, at: 2.0 },
            spoken(),
            Input::Transcribed(Ok("hello".into())),
        ]);
        assert_eq!(sent(&commands), ["hello"]);
    }

    #[test]
    fn silence_and_filler_send_nothing() {
        let quiet = run(vec![
            Input::Down { key: party(), at: 0.0 },
            Input::Down { key: party(), at: 1.0 },
            Input::Captured { samples: vec![], spoke: false },
        ]);
        assert_eq!(quiet.0, Phase::Idle);
        assert!(quiet.1.contains(&Command::Play(Sound::Failed)));
        let filler = run(vec![
            Input::Down { key: party(), at: 0.0 },
            Input::Down { key: party(), at: 1.0 },
            spoken(),
            Input::Transcribed(Ok("Thank you.".into())),
        ]);
        assert!(sent(&filler.1).is_empty());
    }

    #[test]
    fn a_failed_transcription_is_reported() {
        let (phase, commands) = run(vec![
            Input::Down { key: party(), at: 0.0 },
            Input::Down { key: party(), at: 1.0 },
            spoken(),
            Input::Transcribed(Err("Server answered 500".into())),
        ]);
        assert_eq!(phase, Phase::Idle);
        assert!(commands.contains(&Command::Report("Server answered 500".into())));
    }

    #[test]
    fn keys_while_transcribing_are_ignored() {
        let (phase, _) = run(vec![
            Input::Down { key: party(), at: 0.0 },
            Input::Down { key: party(), at: 1.0 },
            spoken(),
            Input::Down { key: party(), at: 1.5 },
        ]);
        assert_eq!(phase, Phase::Transcribing { channel: Some("/p".into()) });
    }

    #[test]
    fn a_line_is_the_prefix_then_the_words() {
        assert_eq!(line(Some("/p"), "hi"), "/p hi");
        assert_eq!(line(Some(""), "hi"), "hi");
        assert_eq!(line(None, "hi"), "hi");
    }
}
