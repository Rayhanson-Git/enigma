//! The housekeeping check (34 §10) on a vault copy and a state copy after a completed night: the organizer's and
//! the merge job's bars (34 §8), old model against the vectors the night stored. Prints counts only; never a name,
//! a path, a folder or a text, and a failure only as a fixed sentence. Writes nothing into either copy.
//! Usage: housekeeping_check notes|entities|notes-explore|entities-explore VAULT STATE
//!        housekeeping_check notes-explore VAULT STATE SHAPE K CENTRED MIN NEIGHBOURS   (e.g. first 5 yes 0.74 1)
//!        housekeeping_check entities-explore VAULT STATE SHAPE K MIN MUTUAL            (e.g. mean 2 0.83 yes)
//! (the explore commands measure other methods in the new space, chosen on a calibration half: `housekeeping_explore`;
//! with a chosen method they count it on both halves and print the `enigma-mcp switch` lines that record it.)
//! (the copy holds `.smart-env`, so the old baseline is today's; the small model is in the Hugging Face cache.)
use enigma_mcp::embed::Bge;
use enigma_mcp::housekeeping_check::{check_entities, check_notes};
use enigma_mcp::housekeeping_explore::{explore_entities_with, explore_notes_with, note_choice, rule_choice};
use enigma_mcp::vault::Vault;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: housekeeping_check notes|entities|notes-explore|entities-explore VAULT STATE, or notes-explore VAULT STATE SHAPE K CENTRED MIN NEIGHBOURS, or entities-explore VAULT STATE SHAPE K MIN MUTUAL";
    let (Some([cmd, vault, state]), choice) = (args.get(..3).and_then(|a| <&[String; 3]>::try_from(a).ok()), args.get(3..).unwrap_or_default()) else {
        eprintln!("{usage}");
        return ExitCode::from(2);
    };
    let (note, rule) = (note_choice(choice), rule_choice(choice));
    let bad_choice = !choice.is_empty() && !matches!((cmd.as_str(), note, rule), ("notes-explore", Some(_), _) | ("entities-explore", _, Some(_)));
    if bad_choice {
        eprintln!("{usage}");
        return ExitCode::from(2);
    }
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
        "notes-explore" => explore_notes_with(&v, Path::new(state), &old, note),
        "entities-explore" => explore_entities_with(&v, Path::new(state), &old, rule),
        _ => {
            eprintln!("{usage}");
            return ExitCode::from(2);
        }
    };
    for line in lines {
        println!("{line}");
    }
    ExitCode::SUCCESS
}
