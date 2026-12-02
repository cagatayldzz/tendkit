use crate::Language;
use std::{collections::HashMap, sync::OnceLock};

const ENGLISH: &str = include_str!("../locales/en.toml");
const TURKISH: &str = include_str!("../locales/tr.toml");

type Messages = HashMap<String, String>;

fn source(language: Language) -> &'static str {
  match language {
    Language::English => ENGLISH,
    Language::Turkish => TURKISH,
  }
}

pub(crate) fn parse(text: &str) -> Result<Messages, toml::de::Error> {
  let groups: HashMap<String, Messages> = toml::from_str(text)?;
  Ok(groups.into_iter().flat_map(|(group, messages)| messages.into_iter().map(move |(key, value)| (format!("{group}.{key}"), value))).collect())
}

fn messages(language: Language) -> &'static Messages {
  static CATALOGS: [OnceLock<Messages>; 2] = [OnceLock::new(), OnceLock::new()];
  CATALOGS[usize::from(language.index())]
    .get_or_init(|| parse(source(language)).unwrap_or_else(|error| panic!("Invalid {} translation catalog: {error}", language.code())))
}

/// The text for `key`, falling back to English and then to the key itself.
pub(crate) fn lookup(language: Language, key: &str) -> &str {
  messages(language).get(key).or_else(|| messages(Language::English).get(key)).map(String::as_str).unwrap_or(key)
}
