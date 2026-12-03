use super::Db;

const MIGRATION_001: &str = include_str!("../../migrations/001_initial.sql");
const MIGRATION_002: &str = include_str!("../../migrations/002_sync_v2.sql");
const MIGRATION_003: &str = include_str!("../../migrations/003_client_status.sql");
const MIGRATION_004: &str = include_str!("../../migrations/004_image_hashes.sql");
const MIGRATION_005: &str = include_str!("../../migrations/005_wishlist.sql");
const MIGRATION_006: &str = include_str!("../../migrations/006_hltb.sql");
const MIGRATION_007: &str = include_str!("../../migrations/007_wishlist_price_settings.sql");
const MIGRATION_008: &str = include_str!("../../migrations/008_wishlist_order.sql");

pub fn run(db: &Db) -> Result<(), rusqlite::Error> {
    let conn = db.lock().unwrap();

    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS _migrations (
            id      INTEGER PRIMARY KEY,
            name    TEXT NOT NULL,
            applied TEXT NOT NULL DEFAULT (datetime('now'))
        );
    ",
    )?;

    let migrations: &[(i64, &str, &str)] = &[
        (1, "001_initial", MIGRATION_001),
        (2, "002_sync_v2", MIGRATION_002),
        (3, "003_client_status", MIGRATION_003),
        (4, "004_image_hashes", MIGRATION_004),
        (5, "005_wishlist", MIGRATION_005),
        (6, "006_hltb", MIGRATION_006),
        (7, "007_wishlist_price_settings", MIGRATION_007),
        (8, "008_wishlist_order", MIGRATION_008),
        (
            9,
            "009_game_changes",
            include_str!("../../migrations/009_game_changes.sql"),
        ),
    ];

    for (id, name, sql) in migrations {
        let applied: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM _migrations WHERE id = ?1",
            [id],
            |row| row.get(0),
        )?;

        if !applied {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.execute(
                "INSERT INTO _migrations (id, name) VALUES (?1, ?2)",
                rusqlite::params![id, name],
            )?;
            tx.commit()?;
            tracing::info!("Applied migration {name}");
        }
    }

    Ok(())
}
