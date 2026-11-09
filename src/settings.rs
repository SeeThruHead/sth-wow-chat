use evdev::KeyCode;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;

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
            listen_key: Some("F19".into()),
            channels: BTreeMap::from(
                [("F13", ""), ("F14", "/s"), ("F15", "/p"), ("F16", "/g"), ("F17", "/r")]
                    .map(|(key, prefix)| (key.to_string(), prefix.to_string())),
            ),
            keys_from: KeysFrom::Devices,
            x_display: ":0".into(),
            sounds: PathBuf::from("/usr/share/sounds/freedesktop/stereo"),
        }
    }
}

pub fn key_code(name: &str) -> Result<u16, String> {
    KeyCode::from_str(&format!("KEY_{}", name.trim().to_uppercase()))
        .map(|code| code.0)
        .map_err(|_| format!("\"{name}\" is not a key name (use names like F13 or KP1)"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keys {
    pub listen: Option<u16>,
    pub channels: BTreeMap<u16, String>,
}

impl Keys {
    pub fn codes(&self) -> Vec<u16> {
        self.listen.into_iter().chain(self.channels.keys().copied()).collect()
    }
}

impl Settings {
    pub fn file(home: &Path) -> PathBuf {
        home.join(".config/sth-wow-chat/settings.json")
    }

    pub fn keys(&self) -> Result<Keys, String> {
        let listen = self.listen_key.as_deref().map(key_code).transpose()?;
        let channels = self
            .channels
            .iter()
            .map(|(key, prefix)| key_code(key).map(|code| (code, prefix.clone())))
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        Ok(Keys { listen, channels })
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

    #[test]
    fn the_defaults_give_a_listen_key_and_five_channels() {
        let keys = Settings::default().keys().unwrap();
        assert_eq!(keys.listen, Some(KeyCode::KEY_F19.0));
        assert_eq!(keys.channels.get(&KeyCode::KEY_F15.0), Some(&"/p".to_string()));
        assert_eq!(keys.codes().len(), 6);
    }

    #[test]
    fn channels_can_be_replaced_and_the_listen_key_dropped() {
        let settings = Settings::parse(r#"{"listen_key":null,"channels":{"kp1":"/p"}}"#, Path::new("s.json")).unwrap();
        assert_eq!(settings.keys().unwrap().codes(), [KeyCode::KEY_KP1.0]);
    }

    #[test]
    fn a_bad_key_name_is_an_error_naming_the_file() {
        let error = Settings::parse(r#"{"channels":{"F99":"/p"}}"#, Path::new("s.json")).unwrap_err();
        assert!(error.starts_with("s.json: \"F99\" is not a key name"));
    }

    #[test]
    fn keys_can_come_from_the_x_display() {
        let settings = Settings::parse(r#"{"keys_from":"x"}"#, Path::new("s.json")).unwrap();
        assert_eq!(settings.keys_from, KeysFrom::X);
    }
}
