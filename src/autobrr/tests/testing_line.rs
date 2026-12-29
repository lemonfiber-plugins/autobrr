use lemonfiber_ports::service::{AnnounceTested, TEST_FILTER};

use super::*;

/// The judge of a decider that catches a line by the test's own filter alone.
fn only_the_test_catches(rig: &Rig) {
    judging(rig, |_, filter| {
        if filter == TEST_FILTER {
            Ok(())
        } else {
            Err("not wanted".to_owned())
        }
    });
}

/// The names of the filters the decider holds.
fn held(rig: &Rig) -> Vec<String> {
    rig.pair
        .decider
        .held()
        .filters
        .iter()
        .map(|filter| filter["name"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[tokio::test]
async fn a_proven_line_is_caught_by_a_filter_of_the_tests_own_that_is_taken_out_again() {
    let rig = Rig::new(&[]);
    judging(&rig, |_, _| Ok(()));

    let tested = rig.autobrr.test_line("IPTorrents").await;

    let line = "[Movies/XviD] The Movie 2010 DVDRip XviD-GROUP FREELEECH - http://www.iptorrents.com/details.php?id=000000 - 7.63 GB";
    same!(
        tested,
        Ok(Some(AnnounceTested {
            line: line.to_owned(),
            filter: TEST_FILTER.to_owned(),
            decision: AnnounceDecision::Caught {
                filter: TEST_FILTER.to_owned(),
            },
        }))
    );
    assert_eq!(held(&rig), ["films", "shows"]);
    let put = asked_of(&rig.pair.decider.asked(), "/api/filters/")
        .into_iter()
        .filter(|(method, _, body)| {
            *method == Method::Put
                && body
                    .as_deref()
                    .is_some_and(|body| body.contains(TEST_FILTER))
        })
        .count();
    assert_eq!(put, 1);
    assert!(rig
        .pair
        .live
        .asked()
        .iter()
        .all(|(_, path, _)| !path.contains("announce/process")));
}

#[tokio::test]
async fn the_operators_filters_are_replayed_as_before_once_a_test_is_done() {
    let rig = Rig::new(&[]);
    films_catch_films(&rig);
    let before = rig.autobrr.replay(&replayed(FILM, None)).await;

    let tested = rig.autobrr.test_line("ipt").await;

    assert!(tested.is_ok_and(|tested| tested.is_some_and(|one| matches!(
        one.decision,
        AnnounceDecision::Uncaught { filters } if filters.len() == 1 && filters[0].filter == TEST_FILTER
    ))));
    same!(rig.autobrr.replay(&replayed(FILM, None)).await, before);
}

#[tokio::test]
async fn a_tracker_that_is_unknown_or_proven_with_no_line_is_not_tested() {
    let rig = Rig::new(&[]);
    only_the_test_catches(&rig);
    same!(rig.autobrr.test_line("Elsewhere").await, Ok(None));

    rig.pair.live.held().indexers[0]["irc"]["channels"][0]["parse"]["lines"][0]["tests"] =
        json!([]);
    same!(rig.autobrr.test_line("IPTorrents").await, Ok(None));
    assert!(rig.pair.decider.asked().is_empty());
}

#[tokio::test]
async fn a_test_that_could_not_be_put_in_is_refused_and_the_decider_is_mirrored_anew() {
    let rig = Rig::new(&[]);
    only_the_test_catches(&rig);
    assert!(rig.autobrr.test_line("IPTorrents").await.is_ok());
    rig.pair.decider.held().refused_filter = Some(TEST_FILTER.to_owned());

    assert!(rig.autobrr.test_line("IPTorrents").await.is_err());

    rig.pair.decider.held().refused_filter = None;
    let asked = rig.pair.decider.asked().len();
    assert!(rig.autobrr.test_line("IPTorrents").await.is_ok());
    let since = rig.pair.decider.asked().split_off(asked);
    assert!(since
        .iter()
        .any(|(method, path, _)| *method == Method::Post && path == "/api/irc"));
    assert_eq!(held(&rig), ["films", "shows"]);
}

#[tokio::test]
async fn a_filter_left_by_a_test_no_longer_waited_for_is_gone_before_the_next_replay() {
    let rig = Rig::new(&[]);
    films_catch_films(&rig);
    let quiet = &rig.pair.decider.quiet;
    quiet.store(true, std::sync::atomic::Ordering::Relaxed);
    let within = std::time::Duration::from_millis(300);
    assert!(
        tokio::time::timeout(within, rig.autobrr.test_line("IPTorrents"))
            .await
            .is_err()
    );
    assert!(held(&rig).contains(&TEST_FILTER.to_owned()));
    quiet.store(false, std::sync::atomic::Ordering::Relaxed);

    let replayed = rig.autobrr.replay(&replayed(FILM, None)).await;

    same!(
        replayed,
        Ok(AnnounceDecision::Caught {
            filter: "films".to_owned()
        })
    );
    assert_eq!(held(&rig), ["films", "shows"]);
}
