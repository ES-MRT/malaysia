use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Address {
    Feminine,
    Masculine,
    #[default]
    Neutral,
}

impl Address {
    pub const NAMES: [&str; 3] = ["feminine", "masculine", "neutral"];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AgeRange {
    Child,
    Teen,
    Adult,
    #[default]
    NotSet,
}

impl AgeRange {
    pub const NAMES: [&str; 4] = ["child", "teen", "adult", "not-set"];
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Person {
    pub address: Address,
    pub age_range: AgeRange,
}

impl Person {
    pub const DOMAIN: &str = "person";
    pub const ADDRESS: &str = "address";
    pub const AGE_RANGE: &str = "age-range";

    pub fn load() -> Person {
        crate::load(Self::DOMAIN)
    }
}
