//! The manifest, as the core at the pinned commit reads it.

#[test]
fn the_pinned_core_refuses_nothing_in_the_manifest() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/plugin.toml"))
        .unwrap_or_default();
    let read: Result<lemonfiber_plugin::Manifest, _> = toml::from_str(&text);
    let refused: Vec<String> = match read {
        Ok(manifest) => lemonfiber_plugin::refusals(&manifest, &[])
            .into_iter()
            .map(|violation| format!("{}: {}", violation.location, violation.message))
            .collect(),
        Err(why) => vec![why.to_string()],
    };
    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn autobrr_starts_logging_at_info_from_the_file_it_reads_again() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/config/autobrr/config.toml"
    ))
    .unwrap_or_default();
    let config: toml::Table = text.parse().unwrap_or_default();
    assert_eq!(
        config.get("logLevel").and_then(toml::Value::as_str),
        Some("INFO")
    );
}

fn services() -> Vec<toml::Table> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/plugin.toml"))
        .unwrap_or_default();
    let manifest: toml::Table = text.parse().unwrap_or_default();
    manifest
        .get("service")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_table)
        .cloned()
        .collect()
}

fn said<'a>(service: &'a toml::Table, field: &str) -> Option<&'a str> {
    service.get(field).and_then(toml::Value::as_str)
}

fn rehearsals(services: &[toml::Table]) -> Vec<&str> {
    services
        .iter()
        .filter_map(|service| service.get("rehearsal"))
        .filter_map(|rehearsal| rehearsal.get("service"))
        .filter_map(toml::Value::as_str)
        .collect()
}

#[test]
fn every_autobrr_but_the_live_one_is_a_rehearsal_and_each_runs_as_the_operator() {
    let services = services();
    let image = services
        .iter()
        .find(|service| said(service, "id") == Some("autobrr"))
        .and_then(|live| said(live, "image"));
    let autobrrs: Vec<&toml::Table> = services
        .iter()
        .filter(|service| image.is_some() && said(service, "image") == image)
        .collect();
    assert!(!autobrrs.is_empty());
    let rehearsals = rehearsals(&services);
    for autobrr in autobrrs {
        let id = said(autobrr, "id").unwrap_or_default();
        assert!(
            id == "autobrr" || rehearsals.contains(&id),
            "{id} runs autobrr and is no rehearsal"
        );
        assert_eq!(said(autobrr, "user_mode"), Some("uid"), "{id}");
    }
    for adapter in services
        .iter()
        .filter(|service| said(service, "fronts") == Some("autobrr"))
    {
        assert!(
            matches!(said(adapter, "user_mode"), None | Some("uid")),
            "{adapter:?}"
        );
    }
}

#[test]
fn every_rehearsal_is_held_inside_the_stack_publishing_and_reaching_nothing() {
    let services = services();
    let named = |id: &str| {
        services
            .iter()
            .find(|service| said(service, "id") == Some(id))
    };
    for rehearsal in rehearsals(&services) {
        let sibling = named(rehearsal).cloned().unwrap_or_default();
        let held = sibling
            .get("network")
            .and_then(|network| network.get("internal"))
            .and_then(toml::Value::as_bool);
        assert_eq!(held, Some(true), "{rehearsal} is not held inside the stack");
        for open in ["port", "publish", "egress"] {
            assert!(!sibling.contains_key(open), "{rehearsal} declares {open}");
        }
        assert_eq!(said(&sibling, "reaches"), Some(""), "{rehearsal} reaches");
        assert!(
            said(&sibling, "asks_for").is_some_and(|asked| !asked.trim().is_empty()),
            "{rehearsal} does not say what it asks for"
        );
    }
}

/// The core hands a tool what its plugin asks for and nothing else, so each ask here is one of
/// the lists the adapter is handed.
#[test]
fn it_asks_for_everything_the_adapter_is_handed() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/plugin.toml"))
        .unwrap_or_default();
    let manifest: toml::Table = text.parse().unwrap_or_default();
    let said = |ask: &toml::Value, field: &str| {
        ask.get(field)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let asks: Vec<(String, String, bool)> = manifest
        .get("ask")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .map(|ask| {
            (
                said(ask, "service"),
                said(ask, "capability"),
                ask.get("each").and_then(toml::Value::as_bool) == Some(true),
            )
        })
        .collect();
    assert_eq!(
        asks,
        [
            ("autobrr".to_owned(), "download.usenet".to_owned(), true),
            ("autobrr".to_owned(), "download.torrent".to_owned(), true),
            ("autobrr".to_owned(), "library.curate".to_owned(), true),
        ]
    );
}
