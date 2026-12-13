use super::*;

const WRITTEN: &str = concat!(
    r#"{"level":"debug","module":"irc","message":"got message"}"#,
    "\n",
    r#"{"level":"debug","filter":"films","rejections":"[max downloads] not matching","message":"filter rejected release"}"#,
    "\n",
    r#"{"level":"debug","filter":"shows","rejections":["size too big","wrong year"],"message":"filter rejected release"}"#,
    "\n",
    r#"{"level":"debug","filter":"odd","rejections":7,"message":"filter rejected release"}"#,
    "\n",
    r#"{"level":"debug","message":"filter rejected release"}"#,
    "\n",
    "not json at all\n",
    r#"{"level":"info","filter":"albums","message":"filter matched!"}"#,
    "\n",
    r#"{"level":"info","message":"filter matched!"}"#,
    "\n",
    r#"{"level":"debug","line":"x","message":"line did not match expected regex pattern"}"#,
    "\n",
    r#"{"level":"debug","message":"error parsing extract for line"}"#,
    "\n",
    r#"{"level":"debug","message":"announce: could not parse announce for release"}"#,
    "\n",
    r#"{"level":"debug","message":"no active filters found for indexer"}"#,
    "\n",
    r#"{"level":"debug","message":"indexer disabled, skipping announce"}"#,
    "\n",
);

#[test]
fn each_thing_the_decider_records_of_a_line_is_read_in_order() {
    assert_eq!(
        seen(WRITTEN),
        vec![
            Seen::Rejected {
                filter: "films".to_owned(),
                why: "[max downloads] not matching".to_owned(),
            },
            Seen::Rejected {
                filter: "shows".to_owned(),
                why: "size too big; wrong year".to_owned(),
            },
            Seen::Rejected {
                filter: "odd".to_owned(),
                why: String::new(),
            },
            Seen::Matched {
                filter: "albums".to_owned(),
            },
            Seen::Unparsed,
            Seen::Unparsed,
            Seen::Unparsed,
            Seen::NoFilters,
            Seen::Disabled,
        ]
    );
}

#[tokio::test]
async fn the_log_is_read_past_where_it_was_and_whole_where_it_was_begun_anew() {
    let directory = std::env::temp_dir().join(format!("autobrr-log-{}", std::process::id()));
    let logs = directory.join(DIRECTORY);
    assert!(std::fs::create_dir_all(&logs).is_ok());
    let log = Log::in_directory(&Shared::at(&directory));
    assert_eq!(log.read().await, Ok(Vec::new()));
    assert!(std::fs::write(logs.join(FILE), "first\nsecond\n").is_ok());
    assert_eq!(log.since(6).await.as_deref(), Ok("second\n"));
    assert_eq!(log.since(400).await.as_deref(), Ok("first\nsecond\n"));
    let _ = std::fs::remove_dir_all(&directory);
}
