//! Helpers for tests over the public fixtures (fetched by scripts/fetch-fixtures.sh).

use std::path::PathBuf;

pub const FIXTURES: [&str; 4] = [
    "02_product_catalog.rpt",
    "22_shared_variables.rpt",
    "SportsTeams.rpt",
    "Top5USAsubCanada.rpt",
];

pub fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/public").join(name)
}

pub fn synthetic_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/synthetic").join(name)
}

pub fn fixture_report(name: &str) -> rpt_model::Report {
    rpt_reader::Rpt::open(fixture_path(name)).expect("fixture opens").report().clone()
}
