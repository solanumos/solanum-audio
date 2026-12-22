use crate::ask::{Ask, Change, What};
use crate::{light, sound};

const FULL: i32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub percent: i32,
    pub muted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    pub what: What,
    pub now: Option<Now>,
    pub against: i32,
}

impl What {
    fn least(self) -> i32 {
        match self {
            What::Brightness => 1,
            _ => 0,
        }
    }
}

fn step(percent: i32, by: i32, least: i32) -> i32 {
    let size = by.abs().max(1);
    if by > 0 {
        return ((percent / size + 1) * size).min(FULL.max(percent));
    }
    ((percent - 1).max(0) / size * size).max(least.min(percent))
}

fn next(now: Now, change: Change, least: i32) -> Now {
    match change {
        Change::Mute => Now {
            muted: !now.muted,
            ..now
        },
        Change::By(size) => Now {
            percent: step(now.percent, size, least),
            muted: now.muted && size < 0,
        },
    }
}

fn against(change: Change, now: Now, least: i32) -> i32 {
    match change {
        Change::By(size) if size > 0 && now.percent >= FULL => 1,
        Change::By(size) if size < 0 && now.percent <= least => -1,
        _ => 0,
    }
}

pub fn change(asks: &[Ask], told: impl FnOnce(Level)) -> Result<(), String> {
    let Some(what) = asks.first().map(|ask| ask.what) else {
        return Ok(());
    };
    let read = match what {
        What::Brightness => light::read(),
        what => sound::read(what),
    };
    let was = match read {
        Ok(was) => was,
        Err(why) => {
            told(Level {
                what,
                now: None,
                against: 0,
            });
            return Err(why);
        }
    };
    let mut now = was;
    let mut end = 0;
    for ask in asks {
        end = against(ask.change, now, what.least());
        now = next(now, ask.change, what.least());
    }
    told(Level {
        what,
        now: Some(now),
        against: if now == was { end } else { 0 },
    });
    if now == was {
        return Ok(());
    }
    match what {
        What::Brightness => light::set(now.percent),
        what => sound::set(what, was, now),
    }
}
