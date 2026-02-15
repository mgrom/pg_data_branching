use pgrx::prelude::*;
use pgrx::PgTupleDesc;
use pgrx::datum::DatumWithOid;

mod database;
mod fs;

pgrx::pg_module_magic!();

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
    let target_oid = unsafe { pg_sys::GetNewObjectId() };
    let target_data = template_data
        .parent().expect("invalid template data path")
        .join(target_oid.to_u32().to_string());

    // auto-detect filesystem
    let fs_type = fs::detect_filesystem(&template_data);
    match fs_type {
        fs::FsType::Btrfs => {
            fs::btrfs::BtrfsBackend::snapshot(template_data, target_data);
        }
        fs::FsType::Zfs => {
            fs::zfs::ZfsBackend::snapshot(template_data, target_data);
        }
        fs::FsType::Unknown(magic) => {
            ereport!(ERROR, PgSqlErrorCode::ERRCODE_FEATURE_NOT_SUPPORTED,
                format!("unsupported filesystem (magic: 0x{:x}). requires btrfs or zfs.", magic));
        }
    }

    let mut entry = database::Database::new(
        target, target_oid, template_db.dba, template_db.tablespace,
    );

    unsafe {
        let rel = pg_sys::table_open(
            pg_sys::DatabaseRelationId,
            pg_sys::AccessExclusiveLock as i32,
        );
        let tupdesc = PgTupleDesc::from_pg_unchecked((*rel).rd_att);
        let heap = PgHeapTuple::from_datums(tupdesc, entry.as_record())
            .expect("failed to create heap tuple");
        pg_sys::CatalogTupleInsert(rel, heap.into_pg());
        pg_sys::table_close(rel, pg_sys::NoLock as i32);
    };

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

#[cfg(test)]
pub mod pg_test {
    pub fn setup(_options: Vec<&str>) {}
    pub fn postgresql_conf_options() -> Vec<&'static str> { vec![] }
}
