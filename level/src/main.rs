mod ask;
mod level;
mod light;
mod one;
mod show;
mod sound;

use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;

use solanum_common::log;
use solanum_common::words::{self, t};

use ask::Ask;
use show::Asks;

const USAGE: &str = "usage: solanum-level volume +NUMBER|-NUMBER|mute
       solanum-level microphone +NUMBER|-NUMBER|mute
       solanum-level brightness +NUMBER|-NUMBER

Turns the sound, the microphone or the screen's light up or down by NUMBER
percent, or the sound on or off, and shows the level for a moment.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let help = matches!(args[..], ["-h" | "--help"]);
    let Some(ask) = Ask::read(&args) else {
        words::start("audio");
        let usage = t(USAGE, &[]);
        if help {
            println!("{usage}");
            return ExitCode::SUCCESS;
        }
        eprintln!("{usage}");
        return ExitCode::from(2);
    };
    let held = match one::hand_over(&ask.line()) {
        Ok(None) => return ExitCode::SUCCESS,
        Ok(Some(held)) => held,
        Err(error) => {
            log::start("solanum-level");
            log::error(format_args!("the level can't be changed: {error}"));
            return ExitCode::FAILURE;
        }
    };
    log::start("solanum-level");
    words::start("audio");
    let (sender, more) = mpsc::channel();
    let asks = Asks {
        first: ask,
        more,
        waiting: held.waiting(),
    };
    thread::spawn(move || {
        held.listen(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            Ask::read(&words).is_some_and(|ask| sender.send(ask).is_ok())
        });
    });
    match show::run(asks) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error(format_args!("the level can't be shown: {error}"));
            ExitCode::FAILURE
        }
    }
}
