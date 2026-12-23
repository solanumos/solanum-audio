use crate::ask::{Ask, Change, What};
use crate::light::{self, Light};
use crate::sound;

const FULL: i32 = 100;

enum Next {
    Light(Light),
    Sound(Now, Now),
}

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

fn asked(asks: &[Ask], was: Now, least: i32) -> (Now, i32) {
    let (mut now, mut end) = (was, 0);
    for ask in asks {
        end = against(ask.change, now, least);
        now = next(now, ask.change, least);
    }
    (now, end)
}

pub fn change(asks: &[Ask], told: impl FnOnce(Level)) -> Result<(), String> {
    let Some(what) = asks.first().map(|ask| ask.what) else {
        return Ok(());
    };
    let done = match what {
        What::Brightness => light::read().map(|light| {
            let (now, end) = asked(asks, light.level(), what.least());
            let next = light.toward(now.percent);
            let same = next.level() == light.level();
            let down = now.percent < light.level().percent;
            let end = if same && down { -1 } else { end };
            (next.level(), same, end, Next::Light(next))
        }),
        what => sound::read(what).map(|was| {
            let (now, end) = asked(asks, was, what.least());
            (now, now == was, end, Next::Sound(was, now))
        }),
    };
    let (now, same, end, next) = match done {
        Ok(done) => done,
        Err(why) => {
            told(Level {
                what,
                now: None,
                against: 0,
            });
            return Err(why);
        }
    };
    told(Level {
        what,
        now: Some(now),
        against: if same { end } else { 0 },
    });
    match next {
        _ if same => Ok(()),
        Next::Light(light) => light.set(),
        Next::Sound(was, now) => sound::set(what, was, now),
    }
}
