use std::env;
use std::process::ExitCode;

use dice_ledger::{Error, Result};

const USAGE: &str = "\
dice-ledger - roll dice and keep an honest record of your luck

USAGE:
    dice-ledger roll <EXPR> [--label <TEXT>] [--seed <N>]
    dice-ledger stats
    dice-ledger help

EXAMPLES:
    dice-ledger roll 4d6kh3
    dice-ledger roll 1d20+5 --label \"attack vs goblin\"
    dice-ledger roll 3d6! --seed 42
";

/// The top-level commands understood by the binary.
#[derive(Debug)]
enum Command {
    Roll {
        expression: String,
        label: Option<String>,
        seed: Option<u64>,
    },
    Stats,
    Help,
}

fn parse_args(args: &[String]) -> Result<Command> {
    let Some(first) = args.first() else {
        return Ok(Command::Help);
    };

    match first.as_str() {
        "help" | "-h" | "--help" => Ok(Command::Help),
        "stats" => Ok(Command::Stats),
        "roll" => {
            let mut expression = None;
            let mut label = None;
            let mut seed = None;
            let mut rest = args[1..].iter();

            while let Some(arg) = rest.next() {
                match arg.as_str() {
                    "--label" => {
                        let value = rest
                            .next()
                            .ok_or_else(|| Error::Usage("--label needs a value".into()))?;
                        label = Some(value.clone());
                    }
                    "--seed" => {
                        let value = rest
                            .next()
                            .ok_or_else(|| Error::Usage("--seed needs a value".into()))?;
                        let parsed = value.parse::<u64>().map_err(|_| {
                            Error::Usage(format!("seed must be a number, got '{}'", value))
                        })?;
                        seed = Some(parsed);
                    }
                    other if expression.is_none() => expression = Some(other.to_string()),
                    other => {
                        return Err(Error::Usage(format!("unexpected argument '{}'", other)))
                    }
                }
            }

            let expression =
                expression.ok_or_else(|| Error::Usage("roll needs a dice expression".into()))?;
            Ok(Command::Roll {
                expression,
                label,
                seed,
            })
        }
        other => Err(Error::Usage(format!("unknown command '{}'", other))),
    }
}

fn run(command: Command) -> Result<()> {
    match command {
        Command::Help => {
            print!("{}", USAGE);
            Ok(())
        }
        Command::Roll {
            expression,
            label,
            seed,
        } => {
            // Parsing, rolling and logging are wired up in upcoming commits.
            println!("roll requested: {}", expression);
            if let Some(label) = label {
                println!("  label: {}", label);
            }
            if let Some(seed) = seed {
                println!("  seed: {}", seed);
            }
            Ok(())
        }
        Command::Stats => {
            println!("no session statistics available yet");
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();

    let result = parse_args(&args).and_then(run);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {}", err);
            if matches!(err, Error::Usage(_)) {
                eprint!("\n{}", USAGE);
            }
            ExitCode::FAILURE
        }
    }
}
