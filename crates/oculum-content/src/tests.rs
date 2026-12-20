use serde::Deserialize;

use crate::*;

#[derive(Debug, Deserialize)]
struct Organ {
    key: String,
    title: Text,
    #[serde(default)]
    parts: Vec<String>,
}

impl Content for Organ {
    const SECTION: &'static str = "organs";
    fn key(&self) -> &str {
        &self.key
    }
}

const HEART: &str = r#"{
  "schema": 1, "id": "heart", "version": "1.0.0", "title": "@heart.title",
  "organs": [{ "key": "heart", "title": "@heart.title", "parts": ["FJ1"] },
             { "key": "aorta", "title": "Aorta" }]
}"#;
const HEART_EN: &str = r#"{ "heart.title": "Heart" }"#;

fn with(packs: &[(&str, &[(&str, &str)])]) -> Registry {
    packs.iter().fold(Registry::default(), |reg, (pack, texts)| {
        reg.add(PackSource { pack, texts }).expect("pack loads")
    })
}

#[test]
fn text_keys_resolve_and_literals_pass_through() {
    let reg = with(&[(HEART, &[("en", HEART_EN)])]);
    let organs = Catalogue::<Organ>::build(&reg);
    assert_eq!(organs.len(), 2);
    assert_eq!(reg.text(&organs.get("heart").unwrap().title), "Heart");
    assert_eq!(reg.text(&organs.get("aorta").unwrap().title), "Aorta");
    assert_eq!(organs.get("heart").unwrap().parts, ["FJ1"]);
    assert!(reg.check().is_empty(), "{:?}", reg.check());
}

#[test]
fn at_at_escapes_a_literal_at_sign() {
    let t: Text = serde_json::from_str(r#""@@home""#).unwrap();
    assert_eq!(t, Text::lit("@home"));
    assert_eq!(serde_json::to_string(&t).unwrap(), r#""@@home""#);
    let k: Text = serde_json::from_str(r#""@a.b""#).unwrap();
    assert_eq!(k, Text::key("a.b"));
}

#[test]
fn other_languages_fall_back_to_english_key_by_key() {
    let de = r#"{ "heart.title": "Herz" }"#;
    let reg = with(&[(HEART, &[("de", de), ("en", HEART_EN)])]);
    assert_eq!(reg.with_lang("de").get("heart.title"), Some("Herz"));
    assert_eq!(reg.with_lang("fr").get("heart.title"), Some("Heart"));
}

#[test]
fn missing_text_is_visible_and_reported() {
    let reg = with(&[(HEART, &[])]);
    let organs = Catalogue::<Organ>::build(&reg);
    assert_eq!(reg.text(&organs.get("heart").unwrap().title), "heart.title");
    assert_eq!(
        reg.check(),
        vec![ContentError::MissingText { pack: Key::new("heart"), key: "heart.title".into() }; 2]
    );
}

#[test]
fn a_newer_schema_is_refused_without_panicking() {
    let future = r#"{ "schema": 99, "id": "x", "version": "1.0.0" }"#;
    let err = Registry::default().add(PackSource { pack: future, texts: &[] }).unwrap_err();
    assert!(matches!(err, ContentError::Pack { .. }), "{err}");
}

#[test]
fn the_same_pack_twice_is_refused() {
    let reg = with(&[(HEART, &[("en", HEART_EN)])]);
    let again = reg.add(PackSource { pack: HEART, texts: &[] }).unwrap_err();
    assert_eq!(again, ContentError::DuplicatePack(Key::new("heart")));
}

#[test]
fn packs_compose_and_duplicate_keys_keep_the_first() {
    let lung = r#"{ "schema": 1, "id": "lung", "version": "1.0.0", "requires": ["heart"],
                    "organs": [{ "key": "lung", "title": "Lung" }, { "key": "aorta", "title": "Other" }] }"#;
    let reg = with(&[(HEART, &[("en", HEART_EN)]), (lung, &[])]);
    let organs = Catalogue::<Organ>::build(&reg);
    assert_eq!(organs.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(), ["heart", "aorta", "lung"]);
    assert_eq!(organs.pack_of(2).as_str(), "lung");
    assert_eq!(reg.text(&organs.get("aorta").unwrap().title), "Aorta");
    assert!(matches!(organs.errors(), [ContentError::DuplicateItem { .. }]));
    assert_eq!(reg.version(), 2);
}

#[test]
fn a_missing_required_pack_is_reported() {
    let lung = r#"{ "schema": 1, "id": "lung", "version": "1.0.0", "requires": ["heart"] }"#;
    let reg = with(&[(lung, &[])]);
    assert_eq!(
        reg.check(),
        [ContentError::MissingPack { pack: Key::new("lung"), requires: Key::new("heart") }]
    );
}

#[test]
fn a_bad_section_is_skipped_and_reported() {
    let bad = r#"{ "schema": 1, "id": "bad", "version": "1.0.0", "organs": [{ "key": 3 }] }"#;
    let reg = with(&[(HEART, &[("en", HEART_EN)]), (bad, &[])]);
    let organs = Catalogue::<Organ>::build(&reg);
    assert_eq!(organs.len(), 2);
    assert!(matches!(organs.errors(), [ContentError::Section { .. }]));
}

#[test]
fn installed_packs_publish_a_new_version_and_catalogues_follow() {
    #[derive(Debug, Deserialize)]
    struct Probe {
        key: String,
    }
    impl Content for Probe {
        const SECTION: &'static str = "test_probes";
        fn key(&self) -> &str {
            &self.key
        }
    }
    let before = catalogue::<Probe>().len();
    let v0 = registry().version();
    let pack = r#"{ "schema": 1, "id": "test-probe", "version": "1.0.0", "test_probes": [{ "key": "p" }] }"#;
    let v1 = install(PackSource { pack, texts: &[] }).unwrap();
    assert!(v1 > v0);
    assert_eq!(catalogue::<Probe>().len(), before + 1);
    assert!(catalogue::<Probe>().get("p").is_some());
}

#[test]
fn shipped_packs_load_cleanly() {
    let reg = Registry::embedded();
    assert!(reg.check().is_empty(), "{:#?}", reg.check());
}

#[test]
fn rejected_download_does_not_change_the_catalogues() {
    let bad = r#"{"schema":1,"id":"bad-refs","version":"1.0.0","title":"@missing.title"}"#;
    assert!(matches!(install(PackSource { pack:bad, texts:&[] }),Err(ContentError::MissingText { .. })));
    assert!(registry().pack("bad-refs").is_none());
}
