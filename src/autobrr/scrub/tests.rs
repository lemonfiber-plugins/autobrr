use super::*;

#[test]
fn every_address_loses_its_query_and_userinfo_and_keeps_the_rest() {
    assert_eq!(
        scrubbed("Post \"http://fake-user:fake-pass@qbittorrent:8080/api/v2/torrents/add?passkey=fake-key\": refused"),
        "Post \"http://…@qbittorrent:8080/api/v2/torrents/add?…\": refused"
    );
    assert_eq!(
        scrubbed("at https://tracker/dl/1?torrent_pass=fake-key, then"),
        "at https://tracker/dl/1?…, then"
    );
    assert_eq!(
        scrubbed("at http://fake-user@host then http://other/x"),
        "at http://…@host then http://other/x"
    );
    assert_eq!(scrubbed("http://a:b@c?d=e"), "http://…@c?…");
}

#[test]
fn what_quotes_no_address_is_said_as_it_was() {
    assert_eq!(scrubbed("did it answer? no"), "did it answer? no");
    assert_eq!(scrubbed(""), "");
    assert_eq!(
        scrubbed("mail me at someone@example.org"),
        "mail me at someone@example.org"
    );
}
