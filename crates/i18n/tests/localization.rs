use super::*;
use crate::{catalog::parse, language::parse_apple_languages};
use std::collections::BTreeSet;

fn placeholders(text: &str) -> BTreeSet<String> {
  text.split('{').skip(1).filter_map(|part| part.split_once('}')).map(|(name, _)| name.to_string()).collect()
}

#[test]
fn every_language_has_the_same_keys_and_placeholders() {
  let english = parse(include_str!("../locales/en.toml")).expect("Invalid English catalog");
  let turkish = parse(include_str!("../locales/tr.toml")).expect("Invalid Turkish catalog");
  let missing: Vec<_> = english.keys().filter(|key| !turkish.contains_key(*key)).collect();
  let extra: Vec<_> = turkish.keys().filter(|key| !english.contains_key(*key)).collect();
  assert!(missing.is_empty(), "missing from tr.toml: {missing:?}");
  assert!(extra.is_empty(), "not in en.toml: {extra:?}");
  for (key, text) in &english {
    assert!(!text.is_empty() && !turkish[key].is_empty(), "{key} is empty");
    assert_eq!(placeholders(text), placeholders(&turkish[key]), "placeholders differ for {key}");
  }
}

#[test]
fn rejects_duplicate_keys_and_non_string_messages() {
  assert!(parse("[action]\nremove = 'Uninstall'\nremove = 'Remove'").is_err());
  assert!(parse("[action]\nremove = false").is_err());
}

#[test]
fn picks_the_first_supported_preferred_language() {
  let tags = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
  assert_eq!(resolve(&tags(&["tr-TR", "en-US"])), Language::Turkish);
  assert_eq!(resolve(&tags(&["de-DE", "tr", "en"])), Language::Turkish);
  assert_eq!(resolve(&tags(&["en-GB", "tr-TR"])), Language::English);
  assert_eq!(resolve(&tags(&["ja-JP", "de-DE"])), Language::English);
  assert_eq!(resolve(&[]), Language::English);
  assert_eq!(resolve(&tags(&["tr_TR.UTF-8"])), Language::Turkish);
}

#[test]
fn reads_apple_language_output() {
  assert_eq!(parse_apple_languages("(\n    \"tr-TR\",\n    \"en-US\"\n)\n"), ["tr-TR", "en-US"]);
}

#[test]
fn languages_round_trip_through_their_codes() {
  for language in Language::ALL {
    assert_eq!(Language::from_code(language.code()), Some(language));
  }
  assert_eq!(Language::from_code("xx"), None);
}

#[test]
fn unknown_keys_fall_back_to_the_key() {
  assert_eq!(t("no.such.key"), "no.such.key");
}

#[test]
fn placeholders_are_replaced() {
  set_language(Language::English);
  assert_eq!(tf("test.greeting", &[("name", "Ada")]), "Hello, Ada");
  set_language(Language::Turkish);
  assert_eq!(tf("test.greeting", &[("name", "Ada")]), "Merhaba, Ada");
  set_language(Language::English);
}
