use anyhow::{Context, Result};
use std::path::Path;

pub const DATABASE: &str = "/data/system/locksettings.db";

const CURRENT_PROTECTOR: &str = "sp-handle";

const NO_PROTECTOR: i64 = 0;

pub fn current_protector(database: &Path, user: u32) -> Result<Option<String>> {
    let Some(recorded) = value(database, CURRENT_PROTECTOR, user)? else {
        return Ok(None);
    };
    let id: i64 = recorded.parse().with_context(|| {
        format!(
            "{} records user {user}'s protector as {recorded:?}",
            database.display()
        )
    })?;
    Ok((id != NO_PROTECTOR).then(|| crate::user::protector_name(id)))
}

fn value(database: &Path, name: &str, user: u32) -> Result<Option<String>> {
    let at = format!("file:{}?immutable=1", database.display());
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI;
    let db = rusqlite::Connection::open_with_flags(&at, flags)
        .with_context(|| format!("open {}", database.display()))?;
    let mut query = db
        .prepare("SELECT value FROM locksettings WHERE name = ?1 AND user = ?2")
        .context("ask the lock settings what they keep")?;
    let mut rows = query
        .query((name, user))
        .with_context(|| format!("ask the lock settings what {name} is for user {user}"))?;
    let Some(row) = rows
        .next()
        .with_context(|| format!("read what {} says about {name}", database.display()))?
    else {
        return Ok(None);
    };
    row.get(0)
        .with_context(|| format!("read what {name} is for user {user}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(test: &str, rows: &[(&str, u32, Option<&str>)]) -> std::path::PathBuf {
        let at = std::env::temp_dir().join(format!(
            "skyward-locksettings-{test}-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&at);
        let db = rusqlite::Connection::open(&at).unwrap();
        db.execute("CREATE TABLE locksettings (_id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, user INTEGER, value TEXT)", ()).unwrap();
        for (name, user, value) in rows {
            db.execute(
                "INSERT INTO locksettings (name, user, value) VALUES (?1, ?2, ?3)",
                (name, user, value),
            )
            .unwrap();
        }
        at
    }

    #[test]
    fn the_protector_recorded_for_a_user_is_the_one_named() {
        let at = scratch(
            "recorded",
            &[
                ("sp-handle", 0, Some("623346955855960006")),
                ("sp-handle", 10, Some("-1")),
                ("lockscreen.password_type", 0, Some("65536")),
            ],
        );
        assert_eq!(
            current_protector(&at, 0).unwrap().as_deref(),
            Some("08a692c0f39d97c6")
        );
        assert_eq!(
            current_protector(&at, 10).unwrap().as_deref(),
            Some("ffffffffffffffff")
        );
        assert_eq!(
            current_protector(&at, 11).unwrap(),
            None,
            "a user the phone recorded nothing for"
        );
        std::fs::remove_file(&at).unwrap();
    }

    #[test]
    fn the_number_of_no_protector_and_a_row_holding_nothing_give_none() {
        let at = scratch(
            "none",
            &[("sp-handle", 0, Some("0")), ("sp-handle", 10, None)],
        );
        assert_eq!(current_protector(&at, 0).unwrap(), None);
        assert_eq!(
            current_protector(&at, 10).unwrap(),
            None,
            "a row holding nothing"
        );
        std::fs::remove_file(&at).unwrap();
    }

    #[test]
    fn a_value_that_is_no_number_and_a_database_that_is_not_there_are_errors() {
        let at = scratch("odd", &[("sp-handle", 0, Some("behind the sofa"))]);
        assert!(current_protector(&at, 0).is_err());
        assert!(current_protector(Path::new("/nowhere/locksettings.db"), 0).is_err());
        std::fs::remove_file(&at).unwrap();
    }
}
