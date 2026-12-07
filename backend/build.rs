use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=migrations");
    let source = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("migrations");
    let mut migrations = Vec::new();
    for item in fs::read_dir(source).unwrap() {
        let path = item.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("sql") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let (version, description) = stem
            .split_once('_')
            .expect("Migrations must be VERSION_DESCRIPTION.sql");
        let version = version
            .parse::<i64>()
            .expect("Migration version must be numeric");
        assert!(version > 0);
        migrations.push((version, description.replace('_', " "), path));
    }
    migrations.sort_by_key(|v| v.0);
    assert!(
        migrations.windows(2).all(|w| w[0].0 != w[1].0),
        "Duplicate migration versions"
    );
    let mut generated =
        String::from("fn embedded_migrations()->Vec<sqlx::migrate::Migration>{vec![\n");
    for (version, description, path) in migrations {
        generated.push_str(&format!("sqlx::migrate::Migration::new({version},{description:?}.into(),sqlx::migrate::MigrationType::Simple,sqlx::SqlSafeStr::into_sql_str(include_str!({:?})),false),\n",path.to_str().unwrap()));
    }
    generated.push_str("]}\n");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("migrations.rs"),
        generated,
    )
    .unwrap();
}
