use std::sync::mpsc::Sender;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sth_voice::keys::{KeyEvent, KeyState};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt as _, EventMask, XIEventMask};

const RECONNECT: Duration = Duration::from_secs(2);
const X_KEYCODE_OFFSET: u32 = 8;
const ALL_MASTER_DEVICES: u16 = 1;

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs_f64()).unwrap_or_default()
}

fn key_event(event: Event) -> Option<KeyEvent> {
    let (detail, state) = match event {
        Event::XinputRawKeyPress(raw) => (raw.detail, KeyState::Down),
        Event::XinputRawKeyRelease(raw) => (raw.detail, KeyState::Up),
        _ => return None,
    };
    let code = u16::try_from(detail.checked_sub(X_KEYCODE_OFFSET)?).ok()?;
    Some(KeyEvent { code, state, at: now() })
}

fn watch(display: &str, codes: &[u16], heard: &Sender<KeyEvent>) -> Result<(), String> {
    let (connection, screen) = x11rb::connect(Some(display)).map_err(|error| error.to_string())?;
    let root = connection.setup().roots[screen].root;
    connection.xinput_xi_query_version(2, 2).map_err(|error| error.to_string())?.reply().map_err(|e| e.to_string())?;
    let mask = vec![XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE];
    connection
        .xinput_xi_select_events(root, &[EventMask { deviceid: ALL_MASTER_DEVICES, mask }])
        .map_err(|error| error.to_string())?;
    connection.flush().map_err(|error| error.to_string())?;
    eprintln!("Listening for keys on X display {display}");
    std::iter::repeat(()).try_for_each(|()| {
        let event = connection.wait_for_event().map_err(|error| error.to_string())?;
        let wanted = key_event(event).filter(|key| codes.contains(&key.code));
        wanted.map_or(Ok(()), |key| heard.send(key).map_err(|error| error.to_string()))
    })
}

pub fn listen(display: String, codes: Vec<u16>, heard: Sender<KeyEvent>) {
    std::thread::spawn(move || {
        std::iter::repeat(()).try_for_each(|()| {
            let why = watch(&display, &codes, &heard).err()?;
            eprintln!("X display {display}: {why}");
            std::thread::sleep(RECONNECT);
            Some(())
        })
    });
}
