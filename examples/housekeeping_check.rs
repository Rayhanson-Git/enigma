//! The housekeeping check (34 §10) on a vault copy and a state copy after a completed night: the organizer's and
//! the merge job's bars (34 §8), old model against the vectors the night stored. Prints counts only; never a name,
//! a path, a folder or a text, and a failure only as a fixed sentence. Writes nothing into either copy.
//! Usage: housekeeping_check notes|entities|notes-explore|entities-explore VAULT STATE
//! (the explore commands measure other methods in the new space, chosen on a calibration half: `housekeeping_explore`.)
//! (the copy holds `.smart-env`, so the old baseline is today's; the small model is in the Hugging Face cache.)
use enigma_mcp::embed::Bge;
use enigma_mcp::housekeeping_check::{check_entities, check_notes};
use enigma_mcp::housekeeping_explore::{explore_entities, explore_notes};
use enigma_mcp::vault::Vault;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [cmd, vault, state] = args.as_slice() else {
        eprintln!("usage: housekeeping_check notes|entities|notes-explore|entities-explore VAULT STATE");
        return ExitCode::from(2);
    };
    let Ok(v) = Vault::open(Path::new(vault)) else {
        eprintln!("the vault cannot be opened");
        return ExitCode::from(2);
    };
    let Ok(old) = Bge::load() else {
        eprintln!("the small model cannot be loaded");
        return ExitCode::from(2);
    };
    let lines = match cmd.as_str() {
        "notes" => check_notes(&v, Path::new(state), &old),
        "entities" => check_entities(&v, Path::new(state), &old),
        "notes-explore" => explore_notes(&v, Path::new(state), &old),
        "entities-explore" => explore_entities(&v, Path::new(state), &old),
        _ => {
            eprintln!("usage: housekeeping_check notes|entities|notes-explore|entities-explore VAULT STATE");
            return ExitCode::from(2);
        }
    };
    for line in lines {
        println!("{line}");
    }
    ExitCode::SUCCESS
}
