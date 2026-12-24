//! Day-ahead prices with their components side by side, decoded from an invented OASIS file.
//! Offline: `cargo run --example showcase`.

use caiso::{parse_csv, pivot_lmp, FromRecord, LmpRow};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rows = parse_csv(include_bytes!("../tests/fixtures/prc_lmp_dam.csv"))?
        .iter()
        .map(LmpRow::from_record)
        .collect::<Result<Vec<_>, _>>()?;
    println!("CAISO day-ahead LMP, $/MWh");
    println!(
        "{:<17} {:<17} {:>7} {:>7} {:>10} {:>7} {:>7}",
        "start (UTC)", "node", "LMP", "energy", "congestion", "losses", "GHG"
    );
    for p in pivot_lmp(rows) {
        println!(
            "{:<17} {:<17} {:>7.2} {:>7.2} {:>10.2} {:>7.2} {:>7.2}",
            p.interval_start.format("%Y-%m-%d %H:%M"),
            p.node,
            p.lmp.unwrap_or_default(),
            p.energy.unwrap_or_default(),
            p.congestion.unwrap_or_default(),
            p.loss.unwrap_or_default(),
            p.ghg.unwrap_or_default(),
        );
    }
    Ok(())
}
