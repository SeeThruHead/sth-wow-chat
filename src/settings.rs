use crate::chat::Key;
use crate::combos::{self, Keys};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum KeysFrom {
    #[default]
    Devices,
    X,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub endpoint: String,
    pub model: Option<String>,
    pub microphone: Option<String>,
    pub pause_seconds: f64,
    pub voice_level: f64,
    pub listen_key: Option<String>,
    pub channels: BTreeMap<String, String>,
    pub keys_from: KeysFrom,
    pub x_display: String,
    pub sounds: PathBuf,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            endpoint: "http://192.168.0.149:8000/v1".into(),
            model: None,
            microphone: None,
            pause_seconds: 1.0,
            voice_level: 150.0,
            listen_key: Some("HOME".into()),
            channels: BTreeMap::from(
                [("INSERT", "/s"), ("DELETE", "/p"), ("END", "/g"), ("PAGEDOWN", "/r"), ("PAGEUP", "")]
                    .map(|(key, prefix)| (key.to_string(), prefix.to_string())),
            ),
            keys_from: KeysFrom::Devices,
            x_display: ":0".into(),
            sounds: PathBuf::from("/usr/share/sounds/freedesktop/stereo"),
        }
    }
}

impl Settings {
    pub fn file(home: &Path) -> PathBuf {
        home.join(".config/sth-wow-chat/settings.json")
    }

    pub fn keys(&self) -> Result<Keys, String> {
        let listen = self.listen_key.iter().map(|text| combos::combo(text).map(|combo| (combo, Key::Listen)));
        let channels = self
            .channels
            .iter()
            .map(|(text, prefix)| combos::combo(text).map(|combo| (combo, Key::Channel(prefix.clone()))));
        Ok(Keys { bindings: listen.chain(channels).collect::<Result<_, _>>()? })
    }

    pub fn parse(text: &str, file: &Path) -> Result<Settings, String> {
        let settings: Settings =
            serde_json::from_str(text).map_err(|error| format!("{} is not valid: {error}", file.display()))?;
        settings.keys().map_err(|why| format!("{}: {why}", file.display()))?;
        Ok(settings)
    }

    pub fn load(home: &Path) -> Result<Settings, String> {
        let file = Settings::file(home);
        std::fs::read_to_string(&file).map_or_else(|_| Ok(Settings::default()), |text| Settings::parse(&text, &file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combos::{Modifier, combo};
    use evdev::KeyCode;
    use std::collections::BTreeSet;

    #[test]
    fn the_defaults_are_single_keys_on_steams_keyboard() {
        let keys = Settings::default().keys().unwrap();
        assert_eq!(keys.bindings[0], (combo("HOME").unwrap(), Key::Listen));
        assert!(keys.bindings.contains(&(combo("DELETE").unwrap(), Key::Channel("/p".into()))));
        assert_eq!(keys.bindings.len(), 6);
        assert!(keys.bindings.iter().all(|(combo, _)| combo.modifiers.is_empty()));
    }

    #[test]
    fn combos_still_work_when_set() {
        let settings = Settings::parse(r#"{"listen_key":"ctrl+shift+F1"}"#, Path::new("s.json")).unwrap();
        let listen = &settings.keys().unwrap().bindings[0].0;
        assert_eq!(listen.modifiers, BTreeSet::from([Modifier::Ctrl, Modifier::Shift]));
    }

    #[test]
    fn channels_can_be_replaced_and_the_listen_key_dropped() {
        let settings = Settings::parse(r#"{"listen_key":null,"channels":{"kp1":"/p"}}"#, Path::new("s.json")).unwrap();
        assert_eq!(settings.keys().unwrap().bindings, [(combo("KP1").unwrap(), Key::Channel("/p".into()))]);
        assert_eq!(combo("KP1").unwrap().key, KeyCode::KEY_KP1.0);
    }

    #[test]
    fn a_bad_key_name_is_an_error_naming_the_file() {
        let error = Settings::parse(r#"{"channels":{"ctrl+F99":"/p"}}"#, Path::new("s.json")).unwrap_err();
        assert!(error.starts_with("s.json: \"ctrl+F99\" has an unknown key"));
    }

    #[test]
    fn keys_can_come_from_the_x_display() {
        let settings = Settings::parse(r#"{"keys_from":"x"}"#, Path::new("s.json")).unwrap();
        assert_eq!(settings.keys_from, KeysFrom::X);
    }
}
