use super::*;

#[test]
fn session_actions_persist_only_the_requested_change() {
    let dir = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(dir.path().join("sessions.json"));
    let mut store = SessionStore::default();
    store.add_group("Production").unwrap();
    let mut profile = SessionProfile::new("Database", "db.example.com", "alice");
    profile.group_name = "Production".into();
    store.upsert(profile.clone());
    config.save(&store).unwrap();

    let Outcome::Clipboard(json) = Operation::CopyGroup("Production".into())
        .execute(&config)
        .unwrap()
    else {
        panic!("copy must return clipboard text");
    };
    assert!(json.contains("axssh-session-export"));
    assert!(!json.contains(&profile.id.to_string()));
    assert_eq!(config.load().unwrap().sessions, vec![profile.clone()]);

    Operation::DuplicateGroup("Production".into())
        .execute(&config)
        .unwrap();
    Operation::SaveGroup {
        previous: Some("Production".into()),
        name: "Primary".into(),
    }
    .execute(&config)
    .unwrap();
    Operation::RemoveGroup("Primary".into())
        .execute(&config)
        .unwrap();
    let updated = config.load().unwrap();
    let original = find_profile(&updated, profile.id).unwrap();
    assert!(original.group_name.is_empty());
    assert_eq!(updated.groups, ["Production Copy"]);
    assert_eq!(updated.sessions.len(), 2);
    assert!(
        Operation::RemoveServer(Box::new(profile))
            .execute(&config)
            .is_err()
    );
    Operation::RemoveServer(Box::new(original.clone()))
        .execute(&config)
        .unwrap();
    assert_eq!(config.load().unwrap().sessions.len(), 1);
}
