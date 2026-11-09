use crate::chat::Input;
use std::process::Child;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use sth_voice::listening::{Heard, Listener, Tuning};
use sth_voice::recorder::{self, PipeWire};

const LONGEST_FRAMES: usize = 2000;

pub struct Capture {
    child: Child,
    stopped: Arc<AtomicBool>,
}

impl Capture {
    pub fn stop(mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spoke(event: &Option<Heard>) -> bool {
    matches!(event, Some(Heard::Speaking | Heard::Piece(_)))
}

pub fn start(microphone: &PipeWire, tuning: Tuning, inbox: Sender<Input>) -> Result<Capture, String> {
    let mut child = microphone.record()?;
    let stdout = child.stdout.take().ok_or("pw-record gave no output")?;
    let stopped: Arc<AtomicBool> = Arc::default();
    let stopping = stopped.clone();
    std::thread::spawn(move || {
        let heard: Vec<(Vec<i16>, Option<Heard>)> = recorder::frames(stdout)
            .take_while(|_| !stopping.load(Ordering::SeqCst))
            .take(LONGEST_FRAMES)
            .scan(Listener::default(), |listener, frame| {
                let (next, event) = std::mem::take(listener).hear(frame.clone(), tuning);
                *listener = next;
                Some((frame, event))
            })
            .inspect(|(_, event)| {
                if matches!(event, Some(Heard::Piece(_))) {
                    let _ = inbox.send(Input::Paused);
                }
            })
            .collect();
        let spoke = heard.iter().any(|(_, event)| spoke(event));
        let samples = heard.into_iter().flat_map(|(frame, _)| frame).collect();
        let _ = inbox.send(Input::Captured { samples, spoke });
    });
    Ok(Capture { child, stopped })
}
