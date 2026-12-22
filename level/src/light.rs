use solanum_common::run::Limit;

use crate::level::Now;

const PROGRAM: &str = "brightnessctl";
const PATIENCE: u64 = 3;

struct Light {
    device: String,
    now: i64,
    top: i64,
}

fn light() -> Result<Light, String> {
    let output = Limit::secs(PATIENCE)
        .english()
        .capture(PROGRAM, &["-m", "-c", "backlight"])
        .map_err(|error| format!("{PROGRAM}: {error}"))?;
    let text = output.text();
    let words: Vec<&str> = text.lines().next().unwrap_or("").split(',').collect();
    let number = |at: usize| words.get(at).and_then(|word| word.parse::<i64>().ok());
    match (words.first(), number(2), number(4)) {
        (Some(device), Some(now), Some(top)) if output.ok() && top > 0 => Ok(Light {
            device: device.to_string(),
            now,
            top,
        }),
        _ => Err(format!("{PROGRAM}: {}", output.errors().trim())),
    }
}

pub fn read() -> Result<Now, String> {
    let light = light()?;
    Ok(Now {
        percent: ((light.now * 200 + light.top) / (light.top * 2)) as i32,
        muted: false,
    })
}

pub fn set(percent: i32) -> Result<(), String> {
    let light = light()?;
    let value = ((i64::from(percent) * light.top + 50) / 100).max(1);
    let value = value.to_string();
    let args = ["-q", "-c", "backlight", "-d", &light.device, "set", &value];
    match Limit::secs(PATIENCE).english().capture(PROGRAM, &args) {
        Ok(output) if output.ok() => Ok(()),
        Ok(output) => Err(format!("{PROGRAM}: {}", output.errors().trim())),
        Err(error) => Err(format!("{PROGRAM}: {error}")),
    }
}
