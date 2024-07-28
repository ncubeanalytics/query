// required to pick up changes in migrations and compile them into the binary
// https://docs.rs/diesel_migrations/latest/diesel_migrations/macro.embed_migrations.html#automatic-rebuilds
fn main() {
    println!("cargo:rerun-if-changed=../../migrations");
}
