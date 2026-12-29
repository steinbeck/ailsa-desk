//! What a candidate is called. An InChIKey is not enough: the standard InChI merges some tautomers, which are different
//! structures with different shifts. So the name is the InChIKey and the canonical SMILES, `AAAA…-N CC(=O)O`.

use super::{Conclusion, Judgement, Ranked};

/// Something that is, or speaks of, one structure.
pub trait Named {
    fn key(&self) -> &str;
    fn smiles(&self) -> &str;

    /// InChIKey and SMILES.
    fn name(&self) -> String {
        format!("{} {}", self.key(), self.smiles())
    }

    fn is_called(&self, name: &str) -> bool {
        name.strip_prefix(self.key()).and_then(|rest| rest.strip_prefix(' ')) == Some(self.smiles())
    }
}

/// Several structures share the InChIKey, and nothing else was said. Their names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ambiguous(pub Vec<String>);

/// The one of a list that is meant. An InChIKey alone will do as long as only one of them has it.
pub fn find<'a, T: Named>(list: &'a [T], name: &str) -> Result<Option<&'a T>, Ambiguous> {
    if let Some(found) = list.iter().find(|c| c.is_called(name)) {
        return Ok(Some(found));
    }
    let mut same = list.iter().filter(|c| c.key() == name);
    match (same.next(), same.next()) {
        (Some(_), Some(_)) => Err(Ambiguous(list.iter().filter(|c| c.key() == name).map(Named::name).collect())),
        (one, _) => Ok(one),
    }
}

macro_rules! named {
    ($($kind:ty),*) => {$(
        impl Named for $kind {
            fn key(&self) -> &str {
                &self.key
            }

            fn smiles(&self) -> &str {
                &self.smiles
            }
        }
    )*};
}

named!(Ranked, Judgement);

impl Conclusion {
    /// The structure concluded on. Without a SMILES, which only a file made by hand can lack, the InChIKey alone.
    pub fn structure(&self) -> Option<String> {
        let key = self.key.as_deref()?;
        Some(self.smiles.as_deref().map_or_else(|| key.to_owned(), |smiles| format!("{key} {smiles}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct One(&'static str, &'static str);

    impl Named for One {
        fn key(&self) -> &str {
            self.0
        }

        fn smiles(&self) -> &str {
            self.1
        }
    }

    #[test]
    fn tautomers_are_told_apart() {
        let list = [One("K", "O=c1cc[nH]cc1"), One("K", "Oc1ccncc1"), One("L", "CC")];
        let smiles = |name: &str| find(&list, name).map(|c| c.map(|c| c.1));
        assert_eq!(smiles("K Oc1ccncc1"), Ok(Some("Oc1ccncc1")));
        assert_eq!(smiles("K O=c1cc[nH]cc1"), Ok(Some("O=c1cc[nH]cc1")));
        assert_eq!(smiles("L"), Ok(Some("CC")), "an InChIKey only one of them has");
        assert_eq!(smiles("K"), Err(Ambiguous(vec!["K O=c1cc[nH]cc1".into(), "K Oc1ccncc1".into()])));
        // Another tautomer must not take the place of one that is not there.
        assert_eq!(smiles("L C=C"), Ok(None));
        assert_eq!(smiles("M"), Ok(None));
    }
}
