//! RustChroma — settings, HID requests and transport shared by the GUI and checks.
use serde::{Deserialize, Serialize};

pub mod hardware;
pub mod studio;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Device {
    Mouse,
    Keyboard,
}

impl Device {
    pub const ALL: [Self; 2] = [Self::Mouse, Self::Keyboard];

    pub fn name(self) -> &'static str {
        match self {
            Self::Mouse => "Souris",
            Self::Keyboard => "Clavier",
        }
    }

    pub fn wired(self, pid: u16) -> bool {
        matches!(
            (self, pid),
            (Self::Mouse, 0x007c) | (Self::Keyboard, 0x0292 | 0x02a6)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    Static,
    Breathing,
    Spectrum,
    Off,
    Reactive(u8),
    WaveLeft,
    WaveRight,
    Starlight { secondary: [u8; 3], speed: u8 },
}

impl Effect {
    pub fn uses_color(self) -> bool {
        matches!(
            self,
            Self::Static | Self::Breathing | Self::Reactive(_) | Self::Starlight { .. }
        )
    }

    pub fn supported(self, device: Device) -> bool {
        match self {
            Self::WaveLeft | Self::WaveRight => device == Device::Keyboard,
            Self::Starlight { speed, .. } => device == Device::Keyboard && (1..=3).contains(&speed),
            Self::Reactive(speed) => (1..=4).contains(&speed),
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lighting {
    pub effect: Effect,
    pub rgb: [u8; 3],
    pub brightness: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub lighting: Lighting,
    pub dpi: u16,
    #[serde(default)]
    pub dpi_y: Option<u16>,
    #[serde(default)]
    pub advanced: Advanced,
    pub hz: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lighting: Lighting {
                effect: Effect::Static,
                rgb: [148, 247, 90],
                brightness: 50,
            },
            dpi: 1600,
            dpi_y: None,
            advanced: Advanced::default(),
            hz: 1000,
        }
    }
}

impl Settings {
    pub fn valid_for(&self, device: Device) -> bool {
        self.valid() && self.lighting.effect.supported(device)
    }

    pub fn valid(&self) -> bool {
        self.lighting.brightness <= 100
            && self.lighting.effect.supported(Device::Keyboard)
            && valid_dpi(self.dpi)
            && valid_dpi(self.y())
            && self.advanced.valid()
            && matches!(self.hz, 125 | 500 | 1000)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Reading {
    pub pid: u16,
    pub battery: Option<u8>,
    pub charging: Option<bool>,
    pub dpi: Option<u16>,
    pub dpi_y: Option<u16>,
    #[serde(serialize_with = "Advanced::serialize_observed")]
    pub advanced: Advanced,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sensor: Option<String>,
    pub hz: Option<u16>,
    pub brightness: Option<u8>,
    pub effect: Option<Effect>,
    pub rgb: Option<[u8; 3]>,
    pub warnings: Vec<String>,
}

fn valid_dpi(dpi: u16) -> bool {
    (100..=20_000).contains(&dpi) && dpi.is_multiple_of(50)
}

impl Settings {
    pub fn y(&self) -> u16 {
        self.dpi_y.unwrap_or(self.dpi)
    }

    pub fn import_performance(&mut self, r: &Reading) {
        if let Some(hz @ (125 | 500 | 1000)) = r.hz {
            self.hz = hz;
        }
        if let Some(x) = r.dpi.filter(|&x| valid_dpi(x)) {
            let y = r.dpi_y.unwrap_or(x);
            if valid_dpi(y) {
                self.dpi = x;
                self.dpi_y = (x != y).then_some(y);
            }
        }
    }

    pub fn import_advanced(&mut self, r: &Reading) {
        // Reading a value must never opt the user into a persistent write.
        let a = &mut self.advanced;
        let found = &r.advanced;
        for (i, present) in found.selected.into_iter().enumerate() {
            if !present {
                continue;
            }
            match i {
                Advanced::STAGES => a.stages = found.stages,
                Advanced::IDLE => a.idle_seconds = found.idle_seconds,
                Advanced::LOW => a.low_battery = found.low_battery,
                Advanced::SENSOR => a.tracking = found.tracking,
                Advanced::GAME => a.game = found.game,
                Advanced::SLEEP => a.auto_sleep = found.auto_sleep,
                Advanced::DIM => {
                    a.dim = found.dim;
                    a.dim_seconds = found.dim_seconds;
                    a.dim_percent = found.dim_percent;
                }
                _ => {}
            }
        }
        a.selected = [false; 7];
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DpiStages {
    pub slot: u8,
    pub count: u8,
    pub active: u8,
    pub xy: [[u16; 2]; 5],
}

impl Default for DpiStages {
    fn default() -> Self {
        Self {
            slot: 0,
            count: 5,
            active: 3,
            xy: [400, 800, 1600, 3200, 6400].map(|dpi| [dpi, dpi]),
        }
    }
}

impl DpiStages {
    pub fn valid(&self) -> bool {
        (1..=5).contains(&self.count)
            && (1..=self.count).contains(&self.active)
            && self.xy.iter().flatten().copied().all(valid_dpi)
    }
}

/// For a Reading these flags mark supported queries. For Settings they mark
/// which values the user explicitly selected on the advanced controls page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Advanced {
    pub selected: [bool; 7],
    pub stages: DpiStages,
    pub idle_seconds: u16,
    pub low_battery: u8,
    /// Codes 1–6 describe editable distances. The initial 007D mode is read-only.
    pub tracking: u8,
    pub game: bool,
    pub auto_sleep: bool,
    pub dim: bool,
    pub dim_seconds: u16,
    pub dim_percent: u8,
}

impl Default for Advanced {
    fn default() -> Self {
        Self {
            selected: [false; 7],
            stages: DpiStages::default(),
            idle_seconds: 300,
            low_battery: 15,
            tracking: 2,
            game: false,
            auto_sleep: true,
            dim: true,
            dim_seconds: 60,
            dim_percent: 50,
        }
    }
}

impl Advanced {
    // Do not expose editable defaults as device measurements in the diagnostic CLI.
    fn serialize_observed<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(None)?;
        if self.selected[Self::STAGES] {
            map.serialize_entry("slot", &self.stages.slot)?;
            map.serialize_entry("active", &self.stages.active)?;
            map.serialize_entry(
                "stages",
                &self.stages.xy[..usize::from(self.stages.count.min(5))],
            )?;
        }
        if self.selected[Self::IDLE] {
            map.serialize_entry("idle_seconds", &self.idle_seconds)?;
        }
        if self.selected[Self::LOW] {
            map.serialize_entry("low_battery", &self.low_battery)?;
        }
        if self.selected[Self::SENSOR] {
            map.serialize_entry("tracking", &self.tracking)?;
        }
        if self.selected[Self::GAME] {
            map.serialize_entry("game", &self.game)?;
        }
        if self.selected[Self::SLEEP] {
            map.serialize_entry("auto_sleep", &self.auto_sleep)?;
        }
        if self.selected[Self::DIM] {
            map.serialize_entry("dim", &self.dim)?;
            map.serialize_entry("dim_seconds", &self.dim_seconds)?;
            map.serialize_entry("dim_percent", &self.dim_percent)?;
        }
        map.end()
    }

    pub const STAGES: usize = 0;
    pub const IDLE: usize = 1;
    pub const LOW: usize = 2;
    pub const SENSOR: usize = 3;
    pub const GAME: usize = 4;
    pub const SLEEP: usize = 5;
    pub const DIM: usize = 6;

    pub fn valid(&self) -> bool {
        self.stages.valid()
            && (60..=900).contains(&self.idle_seconds)
            && (5..=100).contains(&self.low_battery)
            && self.low_battery.is_multiple_of(5)
            && (1..=6).contains(&self.tracking)
            && (60..=900).contains(&self.dim_seconds)
            && (1..=100).contains(&self.dim_percent)
    }
}
