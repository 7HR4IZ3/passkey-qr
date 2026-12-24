//! The public suffix list, built into the program.
//!
//! It stops a site from asking for passkeys of a whole suffix such as `co.uk`
//! or `github.io`. Refresh `data/public_suffix_list.dat` from
//! <https://publicsuffix.org/list/public_suffix_list.dat>.
use libwebauthn::ops::webauthn::PublicSuffixList;
use publicsuffix::{List, Psl};

const DATA: &str = include_str!("../data/public_suffix_list.dat");

pub struct Suffixes(List);

impl Suffixes {
    pub fn load() -> Self {
        Self(DATA.parse().expect("the built-in suffix list is valid"))
    }
}

impl PublicSuffixList for Suffixes {
    fn public_suffix(&self, host: &str) -> Option<String> {
        let suffix = self.0.suffix(host.as_bytes())?;
        if !suffix.is_known() {
            return None;
        }
        String::from_utf8(suffix.as_bytes().to_vec()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_multi_label_and_private_suffixes() {
        let list = Suffixes::load();
        assert_eq!(list.public_suffix("a.example.co.uk").as_deref(), Some("co.uk"));
        assert_eq!(list.public_suffix("me.github.io").as_deref(), Some("github.io"));
        assert_eq!(
            list.registrable_domain("a.b.example.com").as_deref(),
            Some("example.com")
        );
        assert_eq!(list.public_suffix("localhost"), None);
    }
}
