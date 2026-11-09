use crate::chat::{Input, Key};
use evdev::KeyCode;
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;
use sth_voice::keys::{KeyEvent, KeyState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Modifier {
    Ctrl,
    Shift,
    Alt,
    Super,
}

const MODIFIER_KEYS: [(KeyCode, Modifier); 8] = [
    (KeyCode::KEY_LEFTCTRL, Modifier::Ctrl),
    (KeyCode::KEY_RIGHTCTRL, Modifier::Ctrl),
    (KeyCode::KEY_LEFTSHIFT, Modifier::Shift),
    (KeyCode::KEY_RIGHTSHIFT, Modifier::Shift),
    (KeyCode::KEY_LEFTALT, Modifier::Alt),
    (KeyCode::KEY_RIGHTALT, Modifier::Alt),
    (KeyCode::KEY_LEFTMETA, Modifier::Super),
    (KeyCode::KEY_RIGHTMETA, Modifier::Super),
];

pub fn modifier_of(code: u16) -> Option<Modifier> {
    MODIFIER_KEYS.iter().find(|(key, _)| key.0 == code).map(|(_, modifier)| *modifier)
}

pub fn modifier_codes() -> impl Iterator<Item = u16> {
    MODIFIER_KEYS.iter().map(|(key, _)| key.0)
}

fn modifier_named(name: &str) -> Option<Modifier> {
    match name.to_lowercase().as_str() {
        "ctrl" | "control" => Some(Modifier::Ctrl),
        "shift" => Some(Modifier::Shift),
        "alt" => Some(Modifier::Alt),
        "super" | "meta" => Some(Modifier::Super),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Combo {
    pub modifiers: BTreeSet<Modifier>,
    pub key: u16,
}

pub fn combo(text: &str) -> Result<Combo, String> {
    let parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let (key, modifiers) = parts.split_last().ok_or_else(|| format!("\"{text}\" names no key"))?;
    let modifiers = modifiers
        .iter()
        .map(|name| {
            modifier_named(name)
                .ok_or_else(|| format!("\"{text}\" has an unknown modifier \"{name}\" (use ctrl, shift, alt or super)"))
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let key = KeyCode::from_str(&format!("KEY_{}", key.to_uppercase()))
        .map(|code| code.0)
        .map_err(|_| format!("\"{text}\" has an unknown key \"{key}\" (use names like F1, KP1 or ctrl+shift+F1)"))?;
    Ok(Combo { modifiers, key })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keys {
    pub bindings: Vec<(Combo, Key)>,
}

impl Keys {
    pub fn codes(&self) -> Vec<u16> {
        let keys = self.bindings.iter().map(|(combo, _)| combo.key);
        keys.chain(modifier_codes()).collect::<BTreeSet<_>>().into_iter().collect()
    }

    fn bound(&self, key: u16, held: &BTreeSet<Modifier>) -> Option<Key> {
        self.bindings
            .iter()
            .find(|(combo, _)| combo.key == key && combo.modifiers == *held)
            .map(|(_, bound)| bound.clone())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pressed {
    modifiers: BTreeMap<u16, Modifier>,
    active: BTreeMap<u16, Key>,
}

impl Pressed {
    fn held(&self) -> BTreeSet<Modifier> {
        self.modifiers.values().copied().collect()
    }
}

fn with<V: Clone>(map: &BTreeMap<u16, V>, code: u16, value: Option<V>) -> BTreeMap<u16, V> {
    let others = map.iter().filter(|(held, _)| **held != code).map(|(held, kept)| (*held, kept.clone()));
    others.chain(value.map(|value| (code, value))).collect()
}

fn on_modifier(pressed: Pressed, event: KeyEvent, modifier: Modifier) -> (Pressed, Option<Input>) {
    let down = event.state != KeyState::Up;
    let modifiers = with(&pressed.modifiers, event.code, down.then_some(modifier));
    (Pressed { modifiers, ..pressed }, None)
}

fn on_key(keys: &Keys, pressed: Pressed, event: KeyEvent) -> (Pressed, Option<Input>) {
    match event.state {
        KeyState::Repeat => (pressed, None),
        KeyState::Down => {
            let Some(key) = keys.bound(event.code, &pressed.held()) else { return (pressed, None) };
            let active = with(&pressed.active, event.code, Some(key.clone()));
            (Pressed { active, ..pressed }, Some(Input::Down { key, at: event.at }))
        }
        KeyState::Up => {
            let Some(key) = pressed.active.get(&event.code).cloned() else { return (pressed, None) };
            let active = with(&pressed.active, event.code, None::<Key>);
            (Pressed { active, ..pressed }, Some(Input::Up { key, at: event.at }))
        }
    }
}

pub fn step(keys: &Keys, pressed: Pressed, event: KeyEvent) -> (Pressed, Option<Input>) {
    match modifier_of(event.code) {
        Some(modifier) => on_modifier(pressed, event, modifier),
        None => on_key(keys, pressed, event),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> Keys {
        Keys {
            bindings: vec![
                (combo("ctrl+shift+F1").unwrap(), Key::Listen),
                (combo("ctrl+shift+F3").unwrap(), Key::Channel("/p".into())),
                (combo("F19").unwrap(), Key::Channel(String::new())),
            ],
        }
    }

    fn event(key: KeyCode, state: KeyState) -> KeyEvent {
        KeyEvent { code: key.0, state, at: 1.0 }
    }

    fn run(events: Vec<KeyEvent>) -> Vec<Input> {
        let keys = keys();
        events
            .into_iter()
            .fold((Pressed::default(), vec![]), |(pressed, found), event| {
                let (next, input) = step(&keys, pressed, event);
                (next, found.into_iter().chain(input).collect())
            })
            .1
    }

    #[test]
    fn a_combo_is_modifiers_then_one_key() {
        assert_eq!(
            combo("Ctrl+Shift+F1").unwrap(),
            Combo { modifiers: BTreeSet::from([Modifier::Ctrl, Modifier::Shift]), key: KeyCode::KEY_F1.0 }
        );
        assert_eq!(combo("F19").unwrap().modifiers, BTreeSet::new());
        assert!(combo("ctlr+F1").unwrap_err().contains("unknown modifier \"ctlr\""));
        assert!(combo("ctrl+F99").unwrap_err().contains("unknown key \"F99\""));
    }

    #[test]
    fn the_combo_held_down_and_let_go_gives_a_press_and_a_release() {
        let inputs = run(vec![
            event(KeyCode::KEY_LEFTCTRL, KeyState::Down),
            event(KeyCode::KEY_LEFTSHIFT, KeyState::Down),
            event(KeyCode::KEY_F1, KeyState::Down),
            event(KeyCode::KEY_F1, KeyState::Repeat),
            event(KeyCode::KEY_LEFTSHIFT, KeyState::Up),
            event(KeyCode::KEY_LEFTCTRL, KeyState::Up),
            event(KeyCode::KEY_F1, KeyState::Up),
        ]);
        assert_eq!(inputs, [Input::Down { key: Key::Listen, at: 1.0 }, Input::Up { key: Key::Listen, at: 1.0 }]);
    }

    #[test]
    fn the_key_without_its_modifiers_or_with_extra_ones_is_not_the_combo() {
        assert!(run(vec![event(KeyCode::KEY_F1, KeyState::Down), event(KeyCode::KEY_F1, KeyState::Up)]).is_empty());
        let extra = run(vec![
            event(KeyCode::KEY_LEFTCTRL, KeyState::Down),
            event(KeyCode::KEY_LEFTSHIFT, KeyState::Down),
            event(KeyCode::KEY_LEFTALT, KeyState::Down),
            event(KeyCode::KEY_F1, KeyState::Down),
        ]);
        assert!(extra.is_empty());
        let plain_with_shift =
            run(vec![event(KeyCode::KEY_RIGHTSHIFT, KeyState::Down), event(KeyCode::KEY_F19, KeyState::Down)]);
        assert!(plain_with_shift.is_empty());
    }

    #[test]
    fn right_hand_modifiers_count_the_same() {
        let inputs = run(vec![
            event(KeyCode::KEY_RIGHTCTRL, KeyState::Down),
            event(KeyCode::KEY_RIGHTSHIFT, KeyState::Down),
            event(KeyCode::KEY_F3, KeyState::Down),
        ]);
        assert_eq!(inputs, [Input::Down { key: Key::Channel("/p".into()), at: 1.0 }]);
    }

    #[test]
    fn a_plain_key_still_works_on_its_own() {
        let inputs = run(vec![event(KeyCode::KEY_F19, KeyState::Down), event(KeyCode::KEY_F19, KeyState::Up)]);
        assert_eq!(inputs.len(), 2);
    }

    #[test]
    fn the_listeners_watch_the_bound_keys_and_every_modifier() {
        let codes = keys().codes();
        assert!(codes.contains(&KeyCode::KEY_F1.0));
        assert!(codes.contains(&KeyCode::KEY_RIGHTMETA.0));
        assert_eq!(codes.len(), 3 + 8);
    }
}
