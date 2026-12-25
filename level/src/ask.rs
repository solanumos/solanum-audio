#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Volume,
    Microphone,
    Brightness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    By(i32),
    Mute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub what: What,
    pub change: Change,
}

const WORDS: [(&str, What); 3] = [
    ("volume", What::Volume),
    ("microphone", What::Microphone),
    ("brightness", What::Brightness),
];
const MUTE: &str = "mute";
const MOST: u32 = 100;

impl What {
    pub const ALL: [What; 3] = [What::Volume, What::Microphone, What::Brightness];

    pub fn title(self) -> &'static str {
        match self {
            What::Volume => "Volume",
            What::Microphone => "Microphone",
            What::Brightness => "Brightness",
        }
    }

    pub fn missing(self) -> &'static str {
        match self {
            What::Volume => "No speaker",
            What::Microphone => "No microphone",
            What::Brightness => "Screen can't dim",
        }
    }
}

fn by(word: &str) -> Option<i32> {
    let up = match word.as_bytes().first()? {
        b'+' => true,
        b'-' => false,
        _ => return None,
    };
    let digits = &word[1..];
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let size = digits.parse::<u32>().ok()?;
    let size = i32::try_from(size)
        .ok()
        .filter(|_| (1..=MOST).contains(&size))?;
    Some(if up { size } else { -size })
}

impl Ask {
    pub fn read(words: &[&str]) -> Option<Ask> {
        let [what, change] = words else {
            return None;
        };
        let (_, what) = WORDS.iter().find(|(word, _)| word == what)?;
        let change = match *change {
            MUTE if *what == What::Brightness => return None,
            MUTE => Change::Mute,
            word => Change::By(by(word)?),
        };
        Some(Ask {
            what: *what,
            change,
        })
    }

    pub fn line(self) -> String {
        let word = WORDS
            .iter()
            .find(|(_, what)| *what == self.what)
            .map_or("", |(word, _)| word);
        match self.change {
            Change::By(size) => format!("{word} {size:+}"),
            Change::Mute => format!("{word} {MUTE}"),
        }
    }
}
