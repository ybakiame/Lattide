use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Backdrop {
    Off,
    Mica,
    #[default]
    Acrylic,
}
impl Backdrop {
    pub fn resolve(self, available: bool, alpha: u8) -> Self {
        if available && alpha < 255 {
            self
        } else {
            Self::Off
        }
    }
}
