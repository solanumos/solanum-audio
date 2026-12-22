use solanum_common::run::Limit;

use crate::ask::What;
use crate::level::Now;

const PROGRAM: &str = "wpctl";
const CLASS: &str = "media.class = ";
const PATIENCE: u64 = 3;

fn node(what: What) -> &'static str {
    match what {
        What::Microphone => "@DEFAULT_AUDIO_SOURCE@",
        _ => "@DEFAULT_AUDIO_SINK@",
    }
}

fn wpctl(args: &[&str]) -> Result<String, String> {
    match Limit::secs(PATIENCE).english().capture(PROGRAM, args) {
        Ok(output) if output.ok() => Ok(output.text()),
        Ok(output) => Err(format!("{PROGRAM}: {}", output.errors().trim())),
        Err(error) => Err(format!("{PROGRAM}: {error}")),
    }
}

fn listens() -> Result<(), String> {
    let text = wpctl(&["inspect", node(What::Microphone)])?;
    let class = text
        .lines()
        .find_map(|line| line.trim_start_matches([' ', '*']).strip_prefix(CLASS));
    match class.is_some_and(|class| class.contains("Source") || class.contains("Duplex")) {
        true => Ok(()),
        false => Err(String::from("there's no microphone")),
    }
}

pub fn read(what: What) -> Result<Now, String> {
    if what == What::Microphone {
        listens()?;
    }
    let text = wpctl(&["get-volume", node(what)])?;
    let share = text
        .strip_prefix("Volume: ")
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|word| word.parse::<f64>().ok())
        .ok_or_else(|| format!("{PROGRAM} said {:?}", text.trim()))?;
    Ok(Now {
        percent: (share * 100.0).round() as i32,
        muted: text.contains("[MUTED]"),
    })
}

pub fn set(what: What, was: Now, now: Now) -> Result<(), String> {
    if now.percent != was.percent {
        let share = format!("{:.2}", f64::from(now.percent) / 100.0);
        wpctl(&["set-volume", node(what), &share])?;
    }
    if now.muted != was.muted {
        wpctl(&["set-mute", node(what), if now.muted { "1" } else { "0" }])?;
    }
    Ok(())
}
