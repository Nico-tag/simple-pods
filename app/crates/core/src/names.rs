//! The name people gave their AirPods, without what the AirPods add to it.

/// AirPods that are in the Find My network tell other makers' devices "Name - Find My".
pub fn clean_name(name: &str) -> String {
    const ADDED: &str = "find my";
    let name = name.trim();
    let start = name.len().saturating_sub(ADDED.len());
    let kept = name
        .get(start..)
        .filter(|end| end.eq_ignore_ascii_case(ADDED))
        .and_then(|_| name[..start].trim_end().strip_suffix(['-', '\u{2013}', '\u{2014}']))
        .map(str::trim_end)
        .filter(|kept| !kept.is_empty());
    kept.unwrap_or(name).to_owned()
}

#[cfg(test)]
mod tests {
    use super::clean_name;

    #[test]
    fn only_the_addition_goes() {
        assert_eq!(clean_name("AirPods Pro de Zo\u{e9} - Find My"), "AirPods Pro de Zo\u{e9}");
        assert_eq!(clean_name("\u{130}pek\u{2019}s AirPods \u{2013} Find My "), "\u{130}pek\u{2019}s AirPods");
        for same in ["AirPods Pro", "Find My", "- Find My", "Find my AirPods", "Can\u{2019}t Find My"] {
            assert_eq!(clean_name(same), same);
        }
    }
}
