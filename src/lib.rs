use pgrx::prelude::*;
use pgrx::PgTupleDesc;
use pgrx::datum::DatumWithOid;

mod database;
mod fs;

pgrx::pg_module_magic!();

#[pg_guard]
pub extern "C" fn _PG_init() {
    // During initdb, PGDATA/base does not exist yet. If we let the extension
    // do anything at this point it will crash because the catalog is not there.
    // Return silently and let branch() / branch_fs_type() run later when
    // the user actually calls them.
    let base_exists = unsafe {
        if pg_sys::DataDir.is_null() {
            false
        } else {
            let data_dir = std::ffi::CStr::from_ptr(pg_sys::DataDir).to_string_lossy();
            std::path::Path::new(data_dir.as_ref()).join("base").exists()
        }
    };

    if !base_exists {
        return;
    }
}

#[pg_extern]
fn branch(target: &str, template: Option<&str>) -> String {
    let template = template.unwrap_or("template1");

    let exists: bool = Spi::connect(|client| {
        let result = client.select(
            "SELECT oid FROM pg_database WHERE datname = $1",
            Some(1),
            &[DatumWithOid::from(target.to_owned())],
        );
        match result {
            Ok(table) => !table.is_empty(),
            Err(_) => false,
        }
    });

    if exists {
        ereport!(ERROR, PgSqlErrorCode::ERRCODE_DUPLICATE_DATABASE,
            format!(r#"database "{target}" already exists"#));
    }

    let template_db = database::Database::find(template);
    let template_data = template_db.data();

    unsafe {
        let rel = pg_sys::table_open(
            pg_sys::DatabaseRelationId,
            pg_sys::AccessExclusiveLock as i32,
        );

        // Use the OID index to guarantee no collision with existing databases.
        // Anum_pg_database_oid is always 1 across all supported PG versions.
        let target_oid = pg_sys::GetNewOidWithIndex(
            rel,
            pg_sys::DatabaseOidIndexId,
            1,
        );

        let target_data = template_data
            .parent()
            .expect("invalid template data path")
            .join(target_oid.to_u32().to_string());

        // Flush dirty shared buffers so the snapshot captures a consistent state
        // that does not require crash recovery on first start.
        // CHECKPOINT_IMMEDIATE(0x04) | CHECKPOINT_FORCE(0x08) | CHECKPOINT_WAIT(0x100)
        pg_sys::RequestCheckpoint(0x10C);

        match fs::detect_filesystem(&template_data) {
            fs::FsType::Btrfs => fs::btrfs::BtrfsBackend::snapshot(template_data, target_data),
            fs::FsType::Zfs => fs::zfs::ZfsBackend::snapshot(template_data, target_data),
            fs::FsType::Unknown(magic) => {
                pg_sys::table_close(rel, pg_sys::NoLock as i32);
                ereport!(ERROR, PgSqlErrorCode::ERRCODE_FEATURE_NOT_SUPPORTED,
                    format!("unsupported filesystem (magic: 0x{:x}). requires btrfs or zfs.", magic));
            }
        }

        // Pull the template's pg_database tuple from the syscache and use it
        // as a base. This copies encoding, locale, and all other catalog fields
        // correctly across every PG version without any hardcoded values.
        let template_tpl = pg_sys::SearchSysCache1(
            pg_sys::SysCacheIdentifier_DATABASEOID as i32,
            template_db.oid.into_datum().unwrap(),
        );
        if template_tpl.is_null() {
            pg_sys::table_close(rel, pg_sys::NoLock as i32);
            panic!("template '{}' disappeared from syscache", template);
        }

        let tupdesc = PgTupleDesc::from_pg_unchecked((*rel).rd_att);
        let natts = tupdesc.len();

        let mut values = vec![0 as pg_sys::Datum; natts];
        let mut isnull = vec![false; natts];
        let mut doreplace = vec![false; natts];

        // Replace oid (Anum_pg_database_oid = 1, index 0 in all PG versions)
        values[0] = target_oid.into_datum().unwrap();
        doreplace[0] = true;

        // Replace datname (Anum_pg_database_datname = 2, index 1 in all PG versions)
        let mut target_name: pg_sys::nameData = std::mem::zeroed();
        for (i, &b) in target.as_bytes().iter()
            .take(pg_sys::NAMEDATALEN as usize - 1)
            .enumerate()
        {
            target_name.data[i] = b as i8;
        }
        values[1] = pg_sys::Datum::from(
            &mut target_name as *mut pg_sys::nameData as pg_sys::Name,
        );
        doreplace[1] = true;

        // Reset datistemplate to false. Look it up by name so the index
        // does not need to be hardcoded per PG version.
        if let Some(idx) = tupdesc.iter().position(|a| a.name() == "datistemplate") {
            values[idx] = false.into_datum().unwrap();
            doreplace[idx] = true;
        }

        let new_tpl = pg_sys::heap_modify_tuple(
            template_tpl,
            tupdesc.as_ptr(),
            values.as_mut_ptr(),
            isnull.as_mut_ptr(),
            doreplace.as_mut_ptr(),
        );

        pg_sys::ReleaseSysCache(template_tpl);
        pg_sys::CatalogTupleInsert(rel, new_tpl);
        pg_sys::pfree(new_tpl as *mut std::ffi::c_void);

        // Make the new row visible within this transaction and signal
        // other backends via the standard invalidation mechanism.
        pg_sys::CommandCounterIncrement();

        // Hold the lock until end of transaction (NoLock = don't release on close)
        // so concurrent CREATE DATABASE with the same name cannot slip through.
        pg_sys::table_close(rel, pg_sys::NoLock as i32);
    }

    format!("branch '{}' created from '{}'", target, template)
}

#[pg_extern]
fn branch_fs_type() -> String {
    let data_dir: Option<String> = Spi::get_one(
        "SELECT setting FROM pg_settings WHERE name = 'data_directory'",
    ).expect("failed to get data_directory");

    let path = std::path::PathBuf::from(data_dir.expect("no data_directory"));
    match fs::detect_filesystem(&path) {
        fs::FsType::Btrfs => "btrfs".to_string(),
        fs::FsType::Zfs => "zfs".to_string(),
        fs::FsType::Unknown(m) => format!("unknown (0x{:x})", m),
    }
}

#[cfg(any(test, feature = "pg_test"))]
pub mod pg_test {
    pub fn setup(_options: Vec<&str>) {}
    pub fn postgresql_conf_options() -> Vec<&'static str> { vec![] }

    #[pg_test]
    fn test_branch_fs_type_returns_valid_string() {
        let result = crate::branch_fs_type();
        assert!(
            result == "btrfs" || result == "zfs" || result.starts_with("unknown"),
            "unexpected branch_fs_type output: {}",
            result
        );
    }

    #[pg_test]
    #[should_panic(expected = "already exists")]
    fn test_branch_rejects_existing_target() {
        // template1 always exists, so using it as the target must fail
        crate::branch("template1", None);
    }

    #[pg_test]
    #[should_panic(expected = "does not exist")]
    fn test_branch_rejects_missing_template() {
        crate::branch("new_db", Some("this_template_does_not_exist_xyz"));
    }

    #[pg_test]
    fn test_branch_copies_encoding_and_locale() {
        // Only runs when the filesystem actually supports snapshots.
        // On an unsupported filesystem this is a no-op rather than a failure.
        let fs = crate::branch_fs_type();
        if !matches!(fs.as_str(), "btrfs" | "zfs") {
            return;
        }

        let db_name = "pg_branching_test_encoding";
        crate::branch(db_name, Some("template1"));

        let branch_enc: Option<i32> = pgrx::Spi::get_one(
            &format!("SELECT encoding FROM pg_database WHERE datname = '{}'", db_name),
        ).expect("query failed");
        let tmpl_enc: Option<i32> = pgrx::Spi::get_one(
            "SELECT encoding FROM pg_database WHERE datname = 'template1'",
        ).expect("query failed");
        assert_eq!(branch_enc, tmpl_enc, "encoding must match template1");

        let branch_collate: Option<String> = pgrx::Spi::get_one(
            &format!("SELECT datcollate FROM pg_database WHERE datname = '{}'", db_name),
        ).expect("query failed");
        let tmpl_collate: Option<String> = pgrx::Spi::get_one(
            "SELECT datcollate FROM pg_database WHERE datname = 'template1'",
        ).expect("query failed");
        assert_eq!(branch_collate, tmpl_collate, "datcollate must match template1");

        // DROP DATABASE cannot run inside a transaction block (which SPI always is),
        // so cleanup is skipped here. The test database persists until manually dropped.
    }
}
