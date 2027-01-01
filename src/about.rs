//! Who made netlane, for the window.

pub const CREATOR: &str = "Arif Febriana";
/// Where players can write to. The owner has chosen this address for the public.
pub const SUPPORT: &str = "febrianaarif7@gmail.com";

pub const HOME: &str = "https://github.com/yoyoucay/netlane";
pub const TERMS: &str = include_str!("../TERMS.txt");
/// Players have to agree again when it changes. `tools/installer.nsi` has the same number.
pub const TERMS_VERSION: u32 = 3;

const LIST: &str = include_str!("../CONTRIBUTORS.md");

/// Everybody who has added themselves to `CONTRIBUTORS.md`, in its order.
pub fn contributors() -> Vec<String> {
    parse(LIST)
}

fn parse(list: &str) -> Vec<String> {
    list.lines()
        .filter_map(|line| line.strip_prefix("- "))
        // The note that stands there until somebody has added themselves.
        .filter(|name| !name.starts_with("Nobody yet"))
        .map(without_links)
        .filter(|name| !name.is_empty())
        .collect()
}

/// `[Name](https://...)` becomes `Name`. A link that anybody can add does not belong into a
/// program that people trust.
fn without_links(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('[') {
        result.push_str(before);
        let Some((name, after)) = after.split_once(']') else {
            rest = after;
            break;
        };
        result.push_str(name);
        rest = after
            .strip_prefix('(')
            .and_then(|link| link.split_once(')'))
            .map_or(after, |(_, after)| after);
    }
    result.push_str(rest);
    result.replace("**", "").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_of_the_terms_is_the_same_everywhere() {
        assert!(TERMS.contains(&format!("\nVersion {TERMS_VERSION}, ")));
        let setup = include_str!("../tools/installer.nsi");
        assert!(setup.contains(&format!("!define TERMS_VERSION {TERMS_VERSION}\n")));
    }

    #[test]
    fn names_are_read_without_links() {
        let list = "# Title\n\nText\n\n- **Ana** ([ana](https://github.com/ana)), texts\n- Budi\n- [Cy](https://example.com)\n- \n";
        assert_eq!(parse(list), ["Ana (ana), texts", "Budi", "Cy"]);
        assert!(parse("- Nobody yet. Add yourself here").is_empty());
        assert_eq!(parse("- a [broken"), ["a broken"]);
    }

    #[test]
    fn the_files_name_the_creator() {
        assert!(LIST.contains(CREATOR) && TERMS.contains(CREATOR) && TERMS.contains(HOME));
        assert!(contributors().iter().all(|name| !name.contains("http")));
    }
}
