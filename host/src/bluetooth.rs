//! Whether the phone can be found over Bluetooth right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bluetooth {
    On,
    Off,
    Missing,
}

impl Bluetooth {
    pub async fn state() -> Self {
        if cfg!(feature = "virtual-phone") {
            return Self::On; // the simulated phone needs none
        }
        let Ok(session) = bluer::Session::new().await else {
            return Self::Missing;
        };
        let Ok(adapter) = session.default_adapter().await else {
            return Self::Missing;
        };
        match adapter.is_powered().await {
            Ok(true) => Self::On,
            Ok(false) => Self::Off,
            Err(_) => Self::Missing,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Missing => "missing",
        }
    }
}
