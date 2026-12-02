//! Room codes: four characters a player reads out or types on a keypad. The alphabet leaves out
//! the characters that are easy to mix up (0 / O, 1 / I / L, 2 / Z, 5 / S, 8 / B, 6 / G, and
//! W, which is long to say), so a code said aloud or read off another screen comes out right:
//! 22 characters, 234 256 codes.

/// The characters of codes, in keypad order.
pub const CODE_ALPHABET: &str = "ACDEFHJKMNPQRTUVXY3479";
/// Characters per code.
pub const CODE_LENGTH: usize = 4;

/// A code from `seed` (any number; the provider mixes in time and process so that two rooms
/// opened together differ).
pub fn generate_code(seed: u64) -> String {
    let alphabet = CODE_ALPHABET.as_bytes();
    // SplitMix64: every bit of the seed reaches every character.
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (0..CODE_LENGTH)
        .map(|_| {
            let index = (z % alphabet.len() as u64) as usize;
            z /= alphabet.len() as u64;
            alphabet[index] as char
        })
        .collect()
}

/// A typed code made canonical: upper case, spaces and dashes dropped; `None` unless it is
/// [`CODE_LENGTH`] characters of [`CODE_ALPHABET`].
pub fn parse_code(text: &str) -> Option<String> {
    let code: String = text.chars().filter(|c| !c.is_whitespace() && *c != '-').map(|c| c.to_ascii_uppercase()).collect();
    (code.chars().count() == CODE_LENGTH && code.chars().all(|c| CODE_ALPHABET.contains(c))).then_some(code)
}

/// A fresh seed for [`generate_code`]: the clock and the process.
pub fn code_seed() -> u64 {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos() as u64);
    nanos ^ (u64::from(std::process::id()) << 32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_use_the_alphabet_and_parse_back() {
        for seed in 0..500 {
            let code = generate_code(seed);
            assert_eq!(code.len(), CODE_LENGTH);
            assert_eq!(parse_code(&code).as_deref(), Some(code.as_str()), "seed {seed}");
        }
    }

    #[test]
    fn nearby_seeds_give_different_codes() {
        let codes: std::collections::HashSet<String> = (0..200).map(generate_code).collect();
        assert!(codes.len() > 195, "{} distinct", codes.len());
    }

    #[test]
    fn typing_is_forgiving_but_strict_about_letters() {
        assert_eq!(parse_code(" k7q3 ").as_deref(), Some("K7Q3"));
        assert_eq!(parse_code("kaq3").as_deref(), Some("KAQ3"));
        assert_eq!(parse_code("KA-Q3").as_deref(), Some("KAQ3"));
        assert_eq!(parse_code("KAQ"), None);
        assert_eq!(parse_code("KAQ33"), None);
        for ambiguous in ["0AAA", "OAAA", "1AAA", "IAAA", "LAAA", "2AAA", "ZAAA", "5AAA", "SAAA", "8AAA", "BAAA", "GAAA", "6AAA", "WAAA"] {
            assert_eq!(parse_code(ambiguous), None, "{ambiguous}");
        }
    }
}
