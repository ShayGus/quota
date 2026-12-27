//! The phone page's settings and paired phones outlive a restart, and a
//! removed phone's key opens nothing.
//!
//! Intent: the phone page is optional and off until it is set up; paired
//! phones are listed and removable; only the hash of a phone's key is kept.

#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test binary holds nothing but tests and compiles without cfg(test)"
)]
#![expect(
    clippy::unwrap_used,
    reason = "test fixtures assert the setup they build, so a broken fixture must fail loudly"
)]

mod support;

use quota_core::ports::{PhonePageConfig, PhonePageRepository, StoredPhone};
use quota_persistence::ports::SqlitePhonePageAdapter;
use quota_persistence::sqlite::open_pool;
use quota_persistence::{SqlitePoolSettings, SqliteRepositories};

use support::{TempDir, at, migrated};

fn iphone() -> StoredPhone {
    StoredPhone {
        id: "phone-1".to_owned(),
        label: "iPhone".to_owned(),
        paired_at: at(1),
        last_seen_at: at(1),
    }
}

#[tokio::test]
async fn settings_and_phones_survive_a_restart() {
    let directory = TempDir::new("phone-restart");
    let config = PhonePageConfig {
        enabled: true,
        port: 47_823,
        host_names: vec!["quota.example.ts.net".to_owned()],
        tailscale_login: Some("person@example.test".to_owned()),
        every_network: true,
    };
    {
        let pool = migrated(&directory).await;
        let page = SqlitePhonePageAdapter::new(SqliteRepositories::new(pool.clone()));
        assert_eq!(page.load_config().await.unwrap(), None);
        // Turned on first, and an address picked after it, as a person does.
        let turned_on = PhonePageConfig {
            every_network: false,
            ..config.clone()
        };
        page.save_config(&turned_on).await.unwrap();
        page.save_config(&config).await.unwrap();
        page.add_phone(&iphone(), "hash-1").await.unwrap();
        page.mark_seen("phone-1", at(5)).await.unwrap();
        pool.close().await;
    }
    let pool = migrated(&directory).await;
    let page = SqlitePhonePageAdapter::new(SqliteRepositories::new(pool));
    assert_eq!(page.load_config().await.unwrap(), Some(config));
    let seen = StoredPhone {
        last_seen_at: at(5),
        ..iphone()
    };
    assert_eq!(page.phones().await.unwrap(), vec![seen.clone()]);
    assert_eq!(page.phone_by_hash("hash-1").await.unwrap(), Some(seen));
}

/// Nobody who set the page up in an earlier version agreed to more networks.
#[tokio::test]
async fn a_page_saved_before_networks_were_a_choice_stays_on_this_computer() {
    let directory = TempDir::new("phone-upgrade");
    let pool = open_pool(&directory.database(), SqlitePoolSettings::default())
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../migrations/0007_phone_page.sql"))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(
        r#"INSERT INTO phone_page VALUES
            (1, 1, 48000, '["quota.example.ts.net"]', 'person@example.test');"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!("../migrations/0009_phone_page_networks.sql"))
        .execute(&pool)
        .await
        .unwrap();
    let page = SqlitePhonePageAdapter::new(SqliteRepositories::new(pool));
    assert_eq!(
        page.load_config().await.unwrap(),
        Some(PhonePageConfig {
            enabled: true,
            port: 48_000,
            host_names: vec!["quota.example.ts.net".to_owned()],
            tailscale_login: Some("person@example.test".to_owned()),
            every_network: false,
        })
    );
}

#[tokio::test]
async fn a_removed_phone_is_found_by_its_key_no_more() {
    let directory = TempDir::new("phone-removed");
    let pool = migrated(&directory).await;
    let page = SqlitePhonePageAdapter::new(SqliteRepositories::new(pool));
    page.add_phone(&iphone(), "hash-1").await.unwrap();
    let other = StoredPhone {
        id: "phone-2".to_owned(),
        ..iphone()
    };
    page.add_phone(&other, "hash-2").await.unwrap();
    page.remove_phone("phone-1").await.unwrap();
    assert_eq!(page.phone_by_hash("hash-1").await.unwrap(), None);
    assert_eq!(page.phones().await.unwrap(), vec![other]);
}
