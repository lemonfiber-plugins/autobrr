use super::*;

const KEY: &str = "fake-key";

fn stripped_of_the_key(said: &str) -> String {
    let scrubbed = scrubbed(said);
    assert!(!scrubbed.contains(KEY), "{scrubbed}");
    scrubbed
}

#[test]
fn an_address_keeps_its_scheme_and_host_alone() {
    assert_eq!(
        stripped_of_the_key("Post \"http://fake-user:fake-key@qbittorrent:8080/api/v2/torrents/add?passkey=fake-key\": refused"),
        "Post \"http://…@qbittorrent:8080/…\": refused"
    );
    assert_eq!(
        stripped_of_the_key("at https://t.example/dl/1?torrent_pass=fake-key, then"),
        "at https://t.example/…, then"
    );
    assert_eq!(
        stripped_of_the_key("http://a:fake-key@c?d=e"),
        "http://…@c?…"
    );
    assert_eq!(
        scrubbed("at http://fake-user@host then http://other"),
        "at http://…@host then http://other"
    );
}

#[test]
fn a_key_after_a_semicolon_or_a_comma_in_the_query_is_stripped() {
    assert_eq!(
        stripped_of_the_key("https://t.example/rss?a=1;passkey=fake-key"),
        "https://t.example/…"
    );
    assert_eq!(
        stripped_of_the_key("https://t.example/rss?x=1,passkey=fake-key"),
        "https://t.example/…"
    );
}

#[test]
fn a_key_in_a_path_segment_is_stripped() {
    assert_eq!(
        stripped_of_the_key("unrecoverable error downloading torrent (Film) file (https://t.example/torrent/download/1.fake-key) - status code: 403"),
        "unrecoverable error downloading torrent (Film) file (https://t.example/…) - status code: 403"
    );
    assert_eq!(
        stripped_of_the_key("Get \"https://t.example/rss/download/1/fake-key/Film.torrent\": EOF"),
        "Get \"https://t.example/…\": EOF"
    );
}

#[test]
fn an_address_said_without_its_scheme_keeps_its_host_or_its_name_alone() {
    assert_eq!(
        stripped_of_the_key("from t.example/dl?passkey=fake-key"),
        "from t.example/…"
    );
    assert_eq!(
        stripped_of_the_key("from t.example:8443/download/fake-key"),
        "from t.example:8443/…"
    );
    assert_eq!(
        stripped_of_the_key("download.php?passkey=fake-key failed"),
        "download.php?… failed"
    );
}

#[test]
fn an_account_said_without_a_scheme_keeps_its_host_alone() {
    assert_eq!(
        stripped_of_the_key(
            "Post \"fake-user:fake-key@qbittorrent:8080/api/v2/torrents/add\": refused"
        ),
        "Post \"…@qbittorrent:8080/…\": refused"
    );
    assert_eq!(
        stripped_of_the_key("dial fake-user:fake-key@qbittorrent:8080, refused"),
        "dial …@qbittorrent:8080, refused"
    );
}

#[test]
fn what_the_scrubber_before_stripped_is_stripped_and_its_hosts_kept() {
    for (said, kept, secrets) in [
        (
            "Post \"http://fake-user:fake-pass@qbittorrent:8080/api/v2/torrents/add?passkey=fake-key\": refused",
            "Post \"http://…@qbittorrent:8080/…\": refused",
            &["fake-user", "fake-pass", "fake-key"][..],
        ),
        (
            "at https://tracker/dl/1?torrent_pass=fake-key, then",
            "at https://tracker/…, then",
            &["fake-key"][..],
        ),
        (
            "at http://fake-user@host then http://other/x",
            "at http://…@host then http://other/…",
            &["fake-user"][..],
        ),
        ("http://a:b@c?d=e", "http://…@c?…", &["a:b", "d=e"][..]),
    ] {
        let scrubbed = scrubbed(said);
        assert_eq!(scrubbed, kept);
        for secret in secrets {
            assert!(!scrubbed.contains(secret), "{secret} in {scrubbed}");
        }
    }
    for said in [
        "Post \"http://x/a?passkey=fake-key\": refused",
        "at http://x/?a=1&b=fake-key then",
        "(see http://x/a?k=fake-key)",
        "[http://x/a?k=fake-key]",
        "<http://x/a?k=fake-key>",
        "'http://x/a?k=fake-key'",
    ] {
        stripped_of_the_key(said);
    }
}

#[test]
fn what_quotes_no_address_is_said_as_it_was() {
    for said in [
        "nothing to strip",
        "did it answer? no",
        "",
        "mail someone@example.org",
        "mail me at someone@example.org",
        "and/or",
        "ratio 1.5/2",
        "open /config/autobrr.db: permission denied",
        "dial tcp 10.0.0.1:443: connect: refused",
    ] {
        assert_eq!(scrubbed(said), said);
    }
}

#[test]
fn autobrrs_message_is_said_scrubbed_where_it_says_one() {
    assert_eq!(
        message("{\"message\":\"Get \\\"https://t.example/dl/fake-key\\\": EOF\"}"),
        Some("Get \"https://t.example/…\": EOF".to_owned())
    );
    assert_eq!(message("{\"message\":\" \"}"), None);
    assert_eq!(message("{\"message\":3}"), None);
    assert_eq!(message("{}"), None);
    assert_eq!(message("Forbidden"), None);
}
