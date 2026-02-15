use pgrx::prelude::*;

mod database;
mod fs;

pgrx::pg_module_magic!();

// TODO: branch function
// TODO: fs detection

#[cfg(test)]
pub mod pg_test {
    pub fn setup(_options: Vec<&str>) {}
    pub fn postgresql_conf_options() -> Vec<&'static str> { vec![] }
}
