//! The fonts that players can choose from. All are part of the program, unchanged, and under the
//! SIL Open Font License, see `assets/OFL.txt`. Nothing is installed on the PC.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Face {
    #[default]
    PlusJakartaSans,
    Inter,
    AtkinsonHyperlegible,
    Exo2,
    Rajdhani,
    JetBrainsMono,
}

impl Face {
    pub const ALL: [Self; 6] = [
        Self::PlusJakartaSans,
        Self::Inter,
        Self::AtkinsonHyperlegible,
        Self::Exo2,
        Self::Rajdhani,
        Self::JetBrainsMono,
    ];

    /// Names of fonts are not translated.
    pub fn name(self) -> &'static str {
        match self {
            Self::PlusJakartaSans => "Plus Jakarta Sans",
            Self::Inter => "Inter",
            Self::AtkinsonHyperlegible => "Atkinson Hyperlegible",
            Self::Exo2 => "Exo 2",
            Self::Rajdhani => "Rajdhani",
            Self::JetBrainsMono => "JetBrains Mono",
        }
    }

    pub fn regular(self) -> &'static [u8] {
        match self {
            Self::PlusJakartaSans => include_bytes!("../assets/PlusJakartaSans-Regular.ttf"),
            Self::Inter => include_bytes!("../assets/Inter-Regular.ttf"),
            Self::AtkinsonHyperlegible => {
                include_bytes!("../assets/AtkinsonHyperlegible-Regular.ttf")
            }
            Self::Exo2 => include_bytes!("../assets/Exo2-Regular.ttf"),
            Self::Rajdhani => include_bytes!("../assets/Rajdhani-Regular.ttf"),
            Self::JetBrainsMono => include_bytes!("../assets/JetBrainsMono-Regular.ttf"),
        }
    }

    /// For headings and the overlay.
    pub fn strong(self) -> &'static [u8] {
        match self {
            Self::PlusJakartaSans => include_bytes!("../assets/PlusJakartaSans-SemiBold.ttf"),
            Self::Inter => include_bytes!("../assets/Inter-SemiBold.ttf"),
            Self::AtkinsonHyperlegible => include_bytes!("../assets/AtkinsonHyperlegible-Bold.ttf"),
            Self::Exo2 => include_bytes!("../assets/Exo2-SemiBold.ttf"),
            Self::Rajdhani => include_bytes!("../assets/Rajdhani-SemiBold.ttf"),
            Self::JetBrainsMono => include_bytes!("../assets/JetBrainsMono-SemiBold.ttf"),
        }
    }

    /// The name under which Windows knows the strong one. It is the first name in the file.
    pub fn strong_family(self) -> &'static str {
        match self {
            Self::PlusJakartaSans => "Plus Jakarta Sans SemiBold",
            Self::Inter => "Inter SemiBold",
            Self::AtkinsonHyperlegible => "Atkinson Hyperlegible",
            Self::Exo2 => "Exo 2 SemiBold",
            Self::Rajdhani => "Rajdhani SemiBold",
            Self::JetBrainsMono => "JetBrains Mono SemiBold",
        }
    }

    /// Height of the capital letters, as a part of the size.
    fn capitals(self) -> f32 {
        match self {
            Self::PlusJakartaSans => 0.745,
            Self::Inter => 0.727,
            Self::AtkinsonHyperlegible => 0.668,
            Self::Exo2 => 0.69,
            Self::Rajdhani => 0.643,
            Self::JetBrainsMono => 0.73,
        }
    }

    /// Makes the letters of all fonts equally high, so that nothing moves when another is chosen.
    pub fn scale(self) -> f32 {
        Self::PlusJakartaSans.capitals() / self.capitals()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Reads a table of a font file: its name is four letters long.
    fn table<'a>(font: &'a [u8], name: &[u8; 4]) -> &'a [u8] {
        let number = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize;
        let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
        let entry = (0..count)
            .map(|index| 12 + index * 16)
            .find(|&at| &font[at..at + 4] == name)
            .unwrap();
        &font[number(entry + 8)..number(entry + 8) + number(entry + 12)]
    }

    #[test]
    fn heights_and_names_are_those_of_the_files() {
        for face in Face::ALL {
            let short =
                |table: &[u8], at: usize| f32::from(u16::from_be_bytes([table[at], table[at + 1]]));
            let (head, metrics) = (table(face.strong(), b"head"), table(face.strong(), b"OS/2"));
            let capitals = short(metrics, 88) / short(head, 18);
            assert!(
                (capitals - face.capitals()).abs() < 0.002,
                "{face:?}: {capitals}"
            );
            let wide: Vec<u8> = face
                .strong_family()
                .encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect();
            let names = table(face.strong(), b"name");
            assert!(
                names.windows(wide.len()).any(|part| part == wide),
                "{face:?}"
            );
        }
    }

    #[test]
    fn every_font_has_its_copyright_in_the_licence() {
        let licence = include_str!("../assets/OFL.txt");
        for owner in [
            "Plus Jakarta Sans",
            "The Inter Project",
            "Braille Institute",
            "Exo 2",
            "Indian Type Foundry",
            "JetBrains Mono",
        ] {
            assert!(licence.contains(owner), "{owner} is missing");
        }
    }
}
