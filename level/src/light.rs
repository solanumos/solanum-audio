use std::cmp::Ordering;

use solanum_common::run::Limit;

use crate::level::Now;

const PROGRAM: &str = "brightnessctl";
const IDLE: &str = "solanum-idle";
const PATIENCE: u64 = 3;

pub struct Light {
    device: String,
    now: i64,
    top: i64,
}

pub fn read() -> Result<Light, String> {
    let _ = Limit::secs(PATIENCE).capture(IDLE, &["undim"]);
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

impl Light {
    pub fn level(&self) -> Now {
        Now {
            percent: ((self.now * 200 + self.top) / (self.top * 2)) as i32,
            muted: false,
        }
    }

    pub fn toward(&self, percent: i32) -> Light {
        let wanted = (i64::from(percent) * self.top + 50) / 100;
        let now = match percent.cmp(&self.level().percent) {
            Ordering::Greater => wanted.max(self.now + 1),
            Ordering::Less => wanted.min(self.now - 1),
            Ordering::Equal => self.now,
        };
        Light {
            device: self.device.clone(),
            now: now.clamp(1, self.top),
            top: self.top,
        }
    }

    pub fn set(&self) -> Result<(), String> {
        let value = self.now.to_string();
        let args = ["-q", "-c", "backlight", "-d", &self.device, "set", &value];
        match Limit::secs(PATIENCE).english().capture(PROGRAM, &args) {
            Ok(output) if output.ok() => Ok(()),
            Ok(output) => Err(format!("{PROGRAM}: {}", output.errors().trim())),
            Err(error) => Err(format!("{PROGRAM}: {error}")),
        }
    }
}
