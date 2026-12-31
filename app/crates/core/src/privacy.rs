//! Keeps personal identifiers out of log files.

/// Fixed Bluetooth addresses are personal, and any 12 hex digits in a driver name may be one.
/// The log keeps their last two bytes only.
pub fn mask(text: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for c in text.chars().chain(['\0']) {
        if c.is_ascii_hexdigit() {
            run.push(c);
            continue;
        }
        if run.len() == 12 {
            out.push_str("xxxxxxxx");
            out.push_str(&run[8..]);
        } else {
            out.push_str(&run);
        }
        run.clear();
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

/// AirPods carry the name of their owner. Windows repeats it in the names of their sound outputs.
pub fn without(name: &str, text: &str) -> String {
    if name.is_empty() { text.to_owned() } else { text.replace(name, "(name)") }
}

/// For a log that leaves the PC. Besides the addresses it loses every one of `names`: of the user, of the
/// PC, of the headphones. Whole words only, or a user called "on" would leave nothing readable.
pub fn anonymous(names: &[String], text: &str) -> String {
    let mut out = mask(text);
    let mut names: Vec<&str> = names.iter().map(|n| n.trim()).filter(|n| n.chars().count() > 1).collect();
    // The longest first: "Nora's AirPods" before "Nora".
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for name in names {
        out = replaced(name, &out);
    }
    out
}

/// Whatever the case of the letters: Windows is not strict about it either.
fn replaced(name: &str, text: &str) -> String {
    let (chars, wanted): (Vec<char>, Vec<char>) = (text.chars().collect(), name.chars().collect());
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        let end = at + wanted.len();
        let here = same(chars[at], wanted[0])
            && end <= chars.len()
            && chars[at..end].iter().zip(&wanted).all(|(a, b)| same(*a, *b))
            && !(at > 0 && word(chars.get(at - 1)) && word(wanted.first()))
            && !(word(chars.get(end)) && word(wanted.last()));
        if here {
            out.push_str("(name)");
            at = end;
        } else {
            out.push(chars[at]);
            at += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{anonymous, mask, without};

    #[test]
    fn a_log_that_leaves_the_pc_names_nobody() {
        let names = ["Nora".into(), "NORAS-LAPTOP".into(), "Nora\u{2019}s AirPods Pro".into(), "".into(), "x".into()];
        let clean = |t| anonymous(&names, t);
        assert_eq!(clean(r"cannot open C:\Users\nora\AppData\Local"), r"cannot open C:\Users\(name)\AppData\Local");
        assert_eq!(clean("'Headset (Nora\u{2019}s AirPods Pro)' on Noras-Laptop"), "'Headset ((name))' on (name)");
        assert_eq!(clean("dev a1b2c3d4e5f6_c of Nora"), "dev xxxxxxxxe5f6_c of (name)");
        // Part of another word is not the name.
        assert_eq!(clean("ignoramus, norad, x"), "ignoramus, norad, x");
        assert_eq!(anonymous(&["\u{130}pek".into()], "a \u{130}PEK b"), "a (name) b");
    }

    #[test]
    fn hides_the_owners_name() {
        assert_eq!(without("Nora\u{2019}s AirPods", "'Headset (Nora\u{2019}s AirPods - Find My)'"), "'Headset ((name) - Find My)'");
        assert_eq!(without("", "radio on"), "radio on");
    }

    #[test]
    fn hides_addresses_and_leaves_the_rest() {
        assert_eq!(mask("dev a1b2c3d4e5f6_c"), "dev xxxxxxxxe5f6_c");
        assert_eq!(mask("A1B2C3D4E5F6"), "xxxxxxxxE5F6");
        assert_eq!(mask("0x8007048F, 12 pods"), "0x8007048F, 12 pods");
    }
}
