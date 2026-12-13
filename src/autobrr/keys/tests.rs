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

#[test]
fn a_nickserv_password_sets_the_mechanism_where_none_was() {
    let mut network = serde_json::json!({ "auth": { "mechanism": "NONE" } });
    set(
        &mut network,
        &Setting::Network("auth.password".to_owned()),
        "fake",
    );
    assert_eq!(network["auth"]["mechanism"], NICKSERV);
    let mut sasl = serde_json::json!({ "auth": { "mechanism": "SASL_PLAIN" } });
    set(
        &mut sasl,
        &Setting::Network("auth.password".to_owned()),
        "fake",
    );
    assert_eq!(sasl["auth"]["mechanism"], "SASL_PLAIN");
    let mut account = serde_json::json!({ "auth": {} });
    set(
        &mut account,
        &Setting::Network("auth.account".to_owned()),
        "fake",
    );
    assert_eq!(account["auth"]["account"], "fake");
}
