use std::path::PathBuf;

use ac_game_server::balance::{
    batch,
    http::Service,
    model::{Snapshot, Suite},
};
use anyhow::{Context, Result, bail};

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !(3..=4).contains(&args.len()) || !["batch", "serve"].contains(&args[0].as_str()) {
        bail!(
            "Usage: ac-balance batch <snapshot.json> <suite.json> [output-dir]\n       ac-balance serve <snapshot.json> <suite.json> [port=6211]"
        );
    }
    let snapshot: Snapshot =
        serde_json::from_slice(&std::fs::read(&args[1]).context("read snapshot")?)?;
    let suite: Suite = serde_json::from_slice(&std::fs::read(&args[2]).context("read suite")?)?;
    suite.validate(&snapshot)?;
    if args[0] == "batch" {
        let output = PathBuf::from(args.get(3).map_or("balance-results", String::as_str));
        let report =
            tokio::task::spawn_blocking(move || batch::run(&snapshot, &suite, &output)).await??;
        println!(
            "{} paired runs; snapshot {}",
            report.pairs.len(),
            report.snapshot_hash
        );
    } else {
        let port: u16 = args.get(3).map_or(Ok(6211), |p| p.parse())?;
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
        println!("Balance lab: http://127.0.0.1:{port}; no database or account connection");
        axum::serve(listener, Service::new(snapshot, suite)?.router()).await?;
    }
    Ok(())
}
