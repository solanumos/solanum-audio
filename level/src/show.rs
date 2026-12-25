use std::env;
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use solanum_common::log;
use solanum_common::pixels::{
    self, Act, Canvas, Edge, Face, Layer, Place, Program, Rect, Screen, Sender, Surface, Tone,
};
use solanum_common::run::{self, Limit};
use solanum_common::sway::Sway;
use solanum_common::theme::{Colour, Theme};
use solanum_common::words::t;

use crate::ask::{Ask, What};
use crate::level::{self, Level, Now};
use crate::one::Waiting;

const MUTED: &str = "Muted";
const STAY: Duration = Duration::from_millis(1500);
const BUMP: Duration = Duration::from_millis(80);
const SETTLED: Duration = Duration::from_millis(300);
const TRIES: usize = 500;
const PAUSE: Duration = Duration::from_millis(10);
const LETTERS: f64 = 22.0;
const GRID: f64 = 11.0;
const ADVANCE: u32 = 7;
const LINE: i32 = 2;
const SIDE: i32 = 16;
const ABOVE: i32 = 10;
const BETWEEN: i32 = 8;
const BELOW: i32 = 16;
const TEXT: i32 = 28;
const BLOCK: i32 = 8;
const GAP: i32 = 4;
const BLOCKS: i32 = 20;
const FULL: i32 = 100;
const DOT: i32 = 2;
const UNIT: i32 = 4;
const FROM_THE_RIGHT: [&str; 10] = ["ar", "ckb", "dv", "fa", "he", "ps", "sd", "ug", "ur", "yi"];

pub struct Asks {
    pub first: Ask,
    pub more: Receiver<Ask>,
    pub waiting: Arc<Waiting>,
}

enum Post {
    Kept(Option<Level>),
    Sent(Sender<Level>),
}

struct Colours {
    ground: Colour,
    lit: Colour,
    quiet: Colour,
    dark: Colour,
}

struct Show {
    post: Arc<Mutex<Post>>,
    waiting: Arc<Waiting>,
    level: Option<Level>,
    pushed: i32,
    screen: Option<String>,
    size: u32,
    words: i32,
    mirrored: bool,
    colours: Colours,
}

fn factor() -> f64 {
    let args = ["get", "org.gnome.desktop.interface", "text-scaling-factor"];
    let said = Limit::secs(1).english().capture("gsettings", &args);
    let said = said.ok().filter(|output| output.ok());
    said.and_then(|output| output.text().trim().parse::<f64>().ok())
        .filter(|factor| (0.5..=4.0).contains(factor))
        .unwrap_or(1.0)
}

fn from_the_right() -> bool {
    let set = |name: &&str| env::var(name).ok().filter(|value| !value.is_empty());
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(set);
    let locale = locale.unwrap_or_default();
    let language = locale.split(['_', '.', '@']).next().unwrap_or_default();
    FROM_THE_RIGHT.contains(&language)
}

fn focused() -> Option<String> {
    let mut sway = Sway::connect().ok()?;
    let workspaces = sway.workspaces().ok()?;
    let focused = workspaces.into_iter().find(|workspace| workspace.focused)?;
    Some(focused.output)
}

fn words(size: u32) -> i32 {
    let long = |word: &str| t(word, &[]).chars().count();
    let line = |what: &What| (long(what.title()) + 1 + long(MUTED)).max(long(what.missing()));
    let letters = What::ALL.iter().map(line).max().unwrap_or(0);
    letters as i32 * (size * ADVANCE / GRID as u32) as i32
}

fn value(now: Now) -> String {
    match now.muted {
        true => t(MUTED, &[]),
        false => format!("{}%", now.percent),
    }
}

fn aloud(level: Level) {
    let me = unsafe { libc::geteuid() }.to_string();
    let reads = Limit::secs(1).capture("pgrep", &["-xu", &me, "orca"]);
    if !reads.is_ok_and(|output| output.ok()) {
        return;
    }
    let words = match level.now {
        Some(now) => format!("{} {}", t(level.what.title(), &[]), value(now)),
        None => t(level.what.missing(), &[]),
    };
    if let Err(error) = run::detach("spd-say", &["--", &words]) {
        log::warn(format_args!("the level can't be read aloud: {error}"));
    }
}

fn tell(post: &Mutex<Post>, level: Level) {
    match &mut *post.lock().unwrap_or_else(PoisonError::into_inner) {
        Post::Kept(kept) => *kept = Some(level),
        Post::Sent(sender) => {
            sender.send(level);
        }
    }
}

fn work(asks: Asks, post: &Mutex<Post>) {
    let mut held = vec![asks.first];
    let mut unsaid = None;
    loop {
        let count = held.len();
        while let Some(first) = held.first().copied() {
            let same = held.iter().take_while(|ask| ask.what == first.what).count();
            let these: Vec<Ask> = held.drain(..same).collect();
            let told = |level| {
                unsaid = Some(level);
                tell(post, level);
            };
            if let Err(why) = level::change(&these, told) {
                log::warn(why);
            }
        }
        asks.waiting.done(count);
        let next = match asks.more.recv_timeout(SETTLED) {
            Ok(next) => next,
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                unsaid.take().into_iter().for_each(aloud);
                let Ok(next) = asks.more.recv() else {
                    return;
                };
                next
            }
        };
        held.push(next);
        held.extend(asks.more.try_iter());
    }
}

impl Show {
    fn grown(&self, length: i32) -> i32 {
        (f64::from(length) * f64::from(self.size) / LETTERS).round() as i32
    }

    fn wide(&self) -> i32 {
        let blocks = self.grown(BLOCK) * BLOCKS + self.grown(GAP) * (BLOCKS - 1);
        blocks.max(self.words) + 2 * (self.grown(SIDE) + LINE)
    }

    fn high(&self) -> i32 {
        let inside = [ABOVE, TEXT, BETWEEN, BLOCK, BELOW].map(|part| self.grown(part));
        inside.iter().sum::<i32>() + 2 * LINE
    }

    fn along(&self, distance: i32, width: i32) -> i32 {
        match self.mirrored {
            true => self.wide() - distance - width,
            false => distance,
        }
    }

    fn blocks(&self, canvas: &mut Canvas<'_>, level: &Level, start: i32, top: i32) {
        let (block, gap) = (self.grown(BLOCK), self.grown(GAP));
        let (percent, muted) = level.now.map_or((0, true), |now| (now.percent, now.muted));
        let share = FULL / BLOCKS;
        for at in 0..BLOCKS {
            let area = Rect {
                x: self.along(start + at * (block + gap), block),
                y: top,
                width: block,
                height: block,
            };
            canvas.rect(area, self.colours.dark);
            let lit = (percent - at * share).clamp(0, share);
            if lit == 0 {
                continue;
            }
            match (muted, lit == share) {
                (true, _) => canvas.dither(area, Tone::Half, self.grown(DOT), self.colours.quiet),
                (false, true) => canvas.rect(area, self.colours.lit),
                (false, false) => {
                    let tone = Tone::Step((lit * 16 / share) as u8);
                    canvas.dither(area, tone, self.grown(DOT), self.colours.lit);
                }
            }
        }
    }
}

impl Program for Show {
    type Message = Level;

    fn start(&mut self, sender: Sender<Level>) -> Act {
        let mut post = self.post.lock().unwrap_or_else(PoisonError::into_inner);
        if let Post::Kept(Some(level)) = *post {
            sender.send(level);
        }
        *post = Post::Sent(sender);
        Act::NONE.after(STAY)
    }

    fn surfaces(&mut self, screen: &Screen, screens: &[Screen]) -> Vec<Surface> {
        let known = screens
            .iter()
            .any(|each| Some(&each.name) == self.screen.as_ref());
        let here = match known {
            true => Some(&screen.name) == self.screen.as_ref(),
            false => screens.first().is_some_and(|first| first == screen),
        };
        if !here {
            return Vec::new();
        }
        let size = (self.wide(), self.high() + screen.area.height / 10);
        vec![
            Surface::new(Layer::Overlay)
                .edges(&[Edge::Bottom])
                .size(size.0 as u32, size.1 as u32)
                .click_through(),
        ]
    }

    fn draw(&mut self, _: &Place, canvas: &mut Canvas<'_>) {
        canvas.clear();
        let Some(level) = self.level else {
            return;
        };
        let whole = Rect {
            x: 0,
            y: 0,
            width: self.wide(),
            height: self.high(),
        };
        canvas.rect(whole, self.colours.ground);
        canvas.frame(whole, LINE, self.colours.lit);
        let start = LINE + self.grown(SIDE);
        let top = LINE + self.grown(ABOVE);
        let lit = self.colours.lit;
        let title = match level.now {
            Some(_) => level.what.title(),
            None => level.what.missing(),
        };
        let title = t(title, &[]);
        let (width, _) = canvas.measure(Face::Display, self.size, &title);
        let x = self.along(start, width);
        canvas.text(Face::Display, self.size, x, top, &title, lit);
        if let Some(now) = level.now {
            let value = value(now);
            let (width, _) = canvas.measure(Face::Display, self.size, &value);
            let x = self.along(whole.width - start - width, width);
            canvas.text(Face::Display, self.size, x, top, &value, lit);
        }
        let row = top + self.grown(TEXT) + self.grown(BETWEEN);
        self.blocks(canvas, &level, start + self.pushed * self.grown(UNIT), row);
    }

    fn message(&mut self, level: Level) -> Act {
        self.level = Some(level);
        self.pushed = level.against;
        match self.pushed {
            0 => Act::REDRAW.after(STAY),
            _ => Act::REDRAW.after(BUMP),
        }
    }

    fn tick(&mut self) -> Act {
        if self.pushed != 0 {
            self.pushed = 0;
            return Act::REDRAW.after(STAY);
        }
        match self.waiting.close() {
            true => Act::QUIT,
            false => Act::NONE.after(STAY),
        }
    }
}

pub fn run(asks: Asks) -> io::Result<()> {
    let waiting = Arc::clone(&asks.waiting);
    let post = Arc::new(Mutex::new(Post::Kept(None)));
    let theirs = Arc::clone(&post);
    thread::spawn(move || work(asks, &theirs));
    let factor = thread::spawn(factor);
    let screen = thread::spawn(focused);
    let theme = Theme::current();
    let factor = factor.join().unwrap_or(1.0);
    let size = ((LETTERS * factor / GRID).round().max(1.0) * GRID) as u32;
    let show = Show {
        post,
        waiting: Arc::clone(&waiting),
        level: None,
        pushed: 0,
        screen: screen.join().ok().flatten(),
        size,
        words: words(size),
        mirrored: from_the_right(),
        colours: Colours {
            ground: theme.colour("bg"),
            lit: theme.colour("fg"),
            quiet: theme.colour("fg-2"),
            dark: theme.colour("line"),
        },
    };
    let shown = pixels::layers("solanum-level", show);
    for _ in 0..TRIES {
        if waiting.close() {
            break;
        }
        thread::sleep(PAUSE);
    }
    shown
}
