use super::*;

#[test]
fn each_line_names_an_indexer_a_setting_and_its_key() {
    let read = read(
        "ipt.passkey = fake-one\n\n  btn.irc.auth.password=fake-two \nBTN.irc.nick=fake-nick\n",
    );
    assert_eq!(
        read.as_deref().map(|keys| keys
            .iter()
            .map(|key| (key.indexer.clone(), key.setting.named()))
            .collect::<Vec<_>>()),
        Ok(vec![
            ("ipt".to_owned(), "passkey".to_owned()),
            ("btn".to_owned(), "irc.auth.password".to_owned()),
            ("btn".to_owned(), "irc.nick".to_owned()),
        ])
    );
    assert_eq!(
        read.as_deref()
            .ok()
            .and_then(|keys| keys.first())
            .map(|key| key.value.as_str()),
        Some("fake-one")
    );
}

#[test]
fn a_line_that_is_not_one_is_refused_by_its_number_and_never_said_back() {
    for (written, number) in [
        ("fake-secret-alone", 1),
        ("ipt.passkey=ok\nfake-secret-no-dot=x", 2),
        ("ipt.=fake-secret", 1),
        (".passkey=fake-secret", 1),
        ("ipt.passkey=", 1),
        ("ip t.passkey=fake-secret", 1),
    ] {
        let refused = read(written);
        let Err(why) = refused else {
            unreachable!("{written}");
        };
        assert!(why.contains(&format!("line {number} ")), "{why}");
        assert!(!why.contains("fake-secret"), "{why}");
    }
}

#[test]
fn an_irc_setting_autobrr_does_not_take_is_refused_naming_those_it_does() {
    let refused = read("ipt.irc.server=fake-secret");
    assert!(refused.as_ref().is_err_and(
        |why| why.contains("nick, pass, invite_command") && !why.contains("fake-secret")
    ));
}

#[test]
fn a_key_never_shows_its_value_when_printed() {
    let read = read("ipt.passkey=fake-secret").unwrap_or_default();
    assert!(!format!("{read:?}").contains("fake-secret"));
}

fn held(answered: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    serde_json::from_value(answered).unwrap_or_default()
}

fn set_to(
    mut answered: serde_json::Map<String, serde_json::Value>,
    setting: &Setting,
) -> serde_json::Value {
    set(&mut answered, setting, "fake-value");
    serde_json::Value::Object(answered)
}

#[test]
fn a_nickserv_password_sets_the_mechanism_where_none_was() {
    let password = || Setting::Network("auth.password".to_owned());
    let none = set_to(
        held(serde_json::json!({ "auth": { "mechanism": "NONE" } })),
        &password(),
    );
    assert_eq!(none["auth"]["mechanism"], NICKSERV);
    let sasl = set_to(
        held(serde_json::json!({ "auth": { "mechanism": "SASL_PLAIN" } })),
        &password(),
    );
    assert_eq!(sasl["auth"]["mechanism"], "SASL_PLAIN");
    let account = set_to(
        held(serde_json::json!({ "auth": {} })),
        &Setting::Network("auth.account".to_owned()),
    );
    assert_eq!(account["auth"]["account"], "fake-value");
    assert!(account["auth"].get("mechanism").is_none());
}

#[test]
fn what_a_setting_is_set_within_is_made_where_autobrr_answered_none() {
    let unauthed = set_to(
        held(serde_json::json!({ "nick": "bot" })),
        &Setting::Network("auth.password".to_owned()),
    );
    assert_eq!(unauthed["auth"]["password"], "fake-value");
    assert_eq!(unauthed["auth"]["mechanism"], NICKSERV);
    let unset = set_to(
        held(serde_json::json!({ "settings": null })),
        &Setting::Indexer("passkey".to_owned()),
    );
    assert_eq!(unset["settings"]["passkey"], "fake-value");
    let kept = set_to(
        held(serde_json::json!({ "settings": { "rsskey": "theirs" } })),
        &Setting::Indexer("passkey".to_owned()),
    );
    assert_eq!(
        kept["settings"],
        serde_json::json!({ "rsskey": "theirs", "passkey": "fake-value" })
    );
    let nick = set_to(
        held(serde_json::json!({ "nick": "bot" })),
        &Setting::Network("nick".to_owned()),
    );
    assert_eq!(nick, serde_json::json!({ "nick": "fake-value" }));
}
