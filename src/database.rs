use pgrx::{
    pg_sys::Oid,
    prelude::*,
    datum::DatumWithOid,
};
use std::{
    ffi::{c_char, CString},
    fmt::Display,
    path::{Path, PathBuf},
};

type Record = Vec<Option<pg_sys::Datum>>;

pub struct Database {
    name: pg_sys::nameData,
    oid: Oid,
    pub dba: Oid,
    pub tablespace: Oid,
}

impl Database {
    pub fn new<T>(name: T, oid: Oid, dba: Oid, tablespace: Oid) -> Self
    where
        T: Into<Vec<u8>> + Display + Copy,
    {
        let mut name_data = [0 as c_char; 64];
        let cstr = CString::new(name)
            .unwrap_or_else(|_| panic!("invalid database name {name}"));
        for (dst, src) in name_data.iter_mut().zip(cstr.as_bytes_with_nul()) {
            *dst = *src as i8;
        }

        Self {
            name: pg_sys::nameData { data: name_data },
            oid,
            dba,
            tablespace,
        }
    }

    pub fn find(name: &str) -> Self {
        let (oid, dba, tablespace) = Spi::get_three_with_args::<Oid, Oid, Oid>(
            "SELECT oid, datdba, dattablespace FROM pg_database WHERE datname = $1",
            &[DatumWithOid::from(name.to_owned())],
        ).expect("error querying pg_database");

        match (oid, dba, tablespace) {
            (Some(o), Some(d), Some(t)) => Self::new(name, o, d, t),
            _ => panic!(r#"database "{name}" does not exist"#),
        }
    }

    pub fn data(&self) -> PathBuf {
        let dir: Option<String> = Spi::get_one(
            "SELECT setting FROM pg_settings WHERE name = 'data_directory'",
        ).expect("error querying pg_settings");

        dir.map(|d| Path::new(&d).join("base").join(self.oid.to_u32().to_string()))
            .expect("no data_directory found")
    }

    pub fn as_record(&mut self) -> Record {
        let name = pg_sys::Datum::from(
            &mut self.name as *mut pg_sys::nameData as pg_sys::Name,
        );

        vec![
            self.oid.into_datum(),
            Some(name),
            self.dba.into_datum(),
            6i32.into_datum(),
            'c'.into_datum(),
            false.into_datum(),
            true.into_datum(),
            (-1i32).into_datum(),
            716i32.into_datum(),
            1i32.into_datum(),
            self.tablespace.into_datum(),
            "C.UTF-8".into_datum(),
            "C.UTF-8".into_datum(),
            None,
            None,
            None,
        ]
    }
}
