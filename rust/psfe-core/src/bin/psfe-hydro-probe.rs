use psfe_core::polar_hydrodynamics::{
    PolarHydroConfig, PolarHydroInitial, PolarProtoplanetaryHydro,
};
use serde::Deserialize;
use serde_json::json;
use std::io::{self, Read};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProbeInput {
    config: PolarHydroConfig,
    initial: PolarHydroInitial,
    duration_seconds: f64,
    #[serde(default)]
    sample_cells: Vec<[usize; 2]>,
}

fn run() -> Result<(), String> {
    let mut source = String::new();
    io::stdin().read_to_string(&mut source).map_err(|e| e.to_string())?;
    let input: ProbeInput = serde_json::from_str(&source).map_err(|e| e.to_string())?;
    let mut solver = PolarProtoplanetaryHydro::new(input.config, input.initial)?;
    solver.advance(input.duration_seconds)?;
    let snapshot = solver.snapshot()?;
    let mut cells = Vec::with_capacity(input.sample_cells.len());
    for [i, j] in input.sample_cells {
        cells.push(json!({ "i": i, "j": j, "state": solver.cell(i, j)? }));
    }
    serde_json::to_writer(io::stdout(), &json!({
        "snapshot": snapshot,
        "cells": cells,
    })).map_err(|e| e.to_string())?;
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("PSFE hydro probe failed: {error}");
        std::process::exit(1);
    }
}
