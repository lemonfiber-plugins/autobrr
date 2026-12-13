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

#[test]
fn every_rehearsal_is_held_inside_the_stack_publishing_and_reaching_nothing() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/plugin.toml"))
        .unwrap_or_default();
    let manifest: toml::Table = text.parse().unwrap_or_default();
    let services: Vec<&toml::Table> = manifest
        .get("service")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_table)
        .collect();
    let named = |id: &str| {
        services
            .iter()
            .find(|service| service.get("id").and_then(toml::Value::as_str) == Some(id))
            .copied()
    };
    for rehearsal in services
        .iter()
        .filter_map(|service| service.get("rehearsal"))
        .filter_map(|rehearsal| rehearsal.get("service"))
        .filter_map(toml::Value::as_str)
    {
        let sibling = named(rehearsal);
        let held = sibling
            .and_then(|sibling| sibling.get("network"))
            .and_then(|network| network.get("internal"))
            .and_then(toml::Value::as_bool);
        assert_eq!(held, Some(true), "{rehearsal} is not held inside the stack");
        for open in ["port", "publish", "reaches", "asks_for", "egress"] {
            assert!(
                sibling.is_some_and(|sibling| !sibling.contains_key(open)),
                "{rehearsal} declares {open}"
            );
        }
    }
}
