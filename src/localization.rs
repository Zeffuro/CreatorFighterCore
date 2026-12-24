use std::collections::BTreeMap;

pub struct Catalog {
    dutch: BTreeMap<String, String>,
    english: BTreeMap<String, String>,
    pub english_active: bool,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            dutch: serde_json::from_str(include_str!("../data/locales/nl.json"))
                .expect("Invalid Dutch catalog"),
            english: serde_json::from_str(include_str!("../data/locales/en.json"))
                .expect("Invalid English catalog"),
            english_active: false,
        }
    }
}

impl Catalog {
    pub fn toggle(&mut self) {
        self.english_active = !self.english_active;
    }
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        let active = if self.english_active {
            &self.english
        } else {
            &self.dutch
        };
        active
            .get(key)
            .or_else(|| self.dutch.get(key))
            .map(String::as_str)
            .unwrap_or(key)
    }
    pub fn number(&self, key: &str, field: &str, value: impl ToString) -> String {
        self.get(key)
            .replace(&format!("{{{field}}}"), &value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translations_have_matching_keys_and_placeholders() {
        let catalog = Catalog::default();
        assert_eq!(
            catalog.dutch.keys().collect::<Vec<_>>(),
            catalog.english.keys().collect::<Vec<_>>()
        );
        for (key, dutch) in &catalog.dutch {
            let fields = |s: &str| -> Vec<String> {
                s.split('{')
                    .skip(1)
                    .filter_map(|v| v.split_once('}').map(|p| p.0.to_owned()))
                    .collect()
            };
            assert_eq!(fields(dutch), fields(&catalog.english[key]), "{key}");
        }
    }
    #[test]
    fn missing_translation_falls_back_to_dutch() {
        let mut catalog = Catalog::default();
        catalog.english.remove("pause.title");
        catalog.english_active = true;
        assert_eq!(catalog.get("pause.title"), "GEPAUZEERD");
        assert_eq!(catalog.get("unknown.key"), "unknown.key");
    }
}
