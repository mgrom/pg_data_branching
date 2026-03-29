use pgrx::{
    pg_sys::Oid,
    prelude::*,
    datum::DatumWithOid,
};
use std::path::{Path, PathBuf};

pub struct Database {
    pub oid: Oid,
}

impl Database {
    pub fn find(name: &str) -> Self {
        let oid = Spi::get_one_with_args::<Oid>(
            "SELECT oid FROM pg_database WHERE datname = $1",
            &[DatumWithOid::from(name.to_owned())],
        ).expect("error querying pg_database");

        match oid {
            Some(o) => Self { oid: o },
            None => panic!(r#"database "{name}" does not exist"#),
        }
    }

    pub fn data(&self) -> PathBuf {
        let dir: Option<String> = Spi::get_one(
            "SELECT setting FROM pg_settings WHERE name = 'data_directory'",
        ).expect("error querying pg_settings");

        dir.map(|d| Path::new(&d).join("base").join(self.oid.to_u32().to_string()))
            .expect("no data_directory found")
    }
}
