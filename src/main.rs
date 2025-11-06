use std::env;
use std::process::ExitCode;

use dice_ledger::DiceExpr;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();

    if args.is_empty() {
        eprintln!("usage: dice-ledger <EXPR>...");
        eprintln!("examples: 3d6  1d20+5  4d6kh3  2d20kl1  3d6!");
        return ExitCode::from(2);
    }

    let mut failed = false;
    for arg in &args {
        match DiceExpr::parse(arg) {
            Ok(expr) => println!("{} -> {}", arg, expr),
            Err(err) => {
                eprintln!("error: {:?}: {}", arg, err);
                failed = true;
            }
        }
    }

    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
