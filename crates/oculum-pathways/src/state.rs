//! What is wrong, since when, and in which variant of the anatomy. Has a short, stable text for addresses.

use crate::network::{Kind, Layer, Network, Part};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Organ {
    Heart,
    Eye,
}

impl Organ {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Heart => "heart",
            Self::Eye => "eye",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fault {
    /// Nothing passes: a closed vessel, a cut nerve or bundle.
    Blocked,
    /// Percent of the diameter (vessel) or of the open area (valve) that is lost.
    Narrowed(u8),
    /// Percent of the fibres of a nerve that are lost.
    Weakened(u8),
    /// Everything passes, but this many ms later.
    Delayed(u8),
    /// Single beats do not pass.
    Dropping,
}

impl Fault {
    /// Whether a part can have this fault in the model.
    pub fn fits(self, part: &Part, organ: Organ) -> bool {
        match (part.kind, self) {
            // Heart muscle fails through its vessels, a chamber through its valves.
            (Kind::Muscle | Kind::Chamber, _) => false,
            // Whether a block of the middle fibres alone has a pattern of its own is disputed; the last fibres are spread out.
            (Kind::Conduction, _) if matches!(part.key, "lmf" | "purkinje-r" | "purkinje-l") => false,
            // The model has no circulation that could stop.
            (Kind::Vessel, _) if part.layer == Layer::Blood || part.key == "aorta" => false,
            (Kind::Valve, Self::Narrowed(p)) => (1..=90).contains(&p),
            (Kind::Valve, _) => false,
            (_, Self::Blocked) => true,
            // The flow through a narrow vessel is known for the coronaries, not for those of the eye.
            (Kind::Vessel, Self::Narrowed(p)) => organ == Organ::Heart && (1..100).contains(&p),
            (Kind::Conduction, Self::Delayed(ms)) => ms > 0,
            (Kind::Conduction, Self::Dropping) => matches!(part.key, "av-node" | "his"),
            (Kind::Retina | Kind::Nerve | Kind::Brain, Self::Weakened(p)) => (1..100).contains(&p),
            _ => false,
        }
    }

    fn text(self) -> String {
        match self {
            Self::Blocked => "x".into(),
            Self::Narrowed(p) => format!("n{p}"),
            Self::Weakened(p) => format!("w{p}"),
            Self::Delayed(ms) => format!("d{ms}"),
            Self::Dropping => "s".into(),
        }
    }

    fn parse(s: &str) -> Option<Self> {
        let number = || s.get(1..)?.parse().ok();
        match s.as_bytes().first()? {
            b'x' if s.len() == 1 => Some(Self::Blocked),
            b's' if s.len() == 1 => Some(Self::Dropping),
            b'n' => number().map(Self::Narrowed),
            b'w' => number().map(Self::Weakened),
            b'd' => number().map(Self::Delayed),
            _ => None,
        }
    }
}

/// How long the heart muscle has been without blood.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Stage {
    Minutes,
    #[default]
    Hours,
    Days,
    Old,
}

/// Which artery feeds the back of the heart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Dominance {
    #[default]
    Right,
    Left,
    Balanced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Variants {
    pub dominance: Dominance,
    /// Grown bypasses between the right coronary artery and the front branch of the left.
    pub collaterals: bool,
    /// A branch of the ciliary arteries feeds the middle of the retina: right, left eye.
    pub cilioretinal: (bool, bool),
    /// The middle cerebral artery also reaches the tip of the occipital lobe.
    pub pole_shared: bool,
}

impl Default for Variants {
    fn default() -> Self {
        Self { dominance: Dominance::Right, collaterals: false, cilioretinal: (false, false), pole_shared: true }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    pub organ: Organ,
    pub stage: Stage,
    /// The heart works hard: muscle needs about three times the blood.
    pub effort: bool,
    pub variants: Variants,
    /// Key of the part and what is wrong with it. One fault for each part.
    pub faults: Vec<(&'static str, Fault)>,
}

/// Words of the text and what they set. The usual case is not written.
type Word = (&'static str, fn(&mut State), fn(&State) -> bool);
const WORDS: [Word; 11] = [
    ("minutes", |s| s.stage = Stage::Minutes, |s| s.stage == Stage::Minutes),
    ("days", |s| s.stage = Stage::Days, |s| s.stage == Stage::Days),
    ("old", |s| s.stage = Stage::Old, |s| s.stage == Stage::Old),
    ("effort", |s| s.effort = true, |s| s.effort),
    ("left-dominant", |s| s.variants.dominance = Dominance::Left, |s| s.variants.dominance == Dominance::Left),
    ("balanced", |s| s.variants.dominance = Dominance::Balanced, |s| s.variants.dominance == Dominance::Balanced),
    ("collaterals", |s| s.variants.collaterals = true, |s| s.variants.collaterals),
    ("cilioretinal-r", |s| s.variants.cilioretinal.0 = true, |s| s.variants.cilioretinal.0),
    ("cilioretinal-l", |s| s.variants.cilioretinal.1 = true, |s| s.variants.cilioretinal.1),
    ("pole-single", |s| s.variants.pole_shared = false, |s| !s.variants.pole_shared),
    ("hours", |s| s.stage = Stage::Hours, |_| false),
];

impl State {
    pub fn healthy(organ: Organ) -> Self {
        Self { organ, stage: Stage::Hours, effort: false, variants: Variants::default(), faults: Vec::new() }
    }

    /// Panics if the part cannot have this fault: for states written in code. Use [`Self::set`] for input.
    pub fn with(mut self, part: &str, fault: Fault) -> Self {
        assert!(self.set(part, Some(fault)), "{part} cannot have {fault:?}");
        self
    }

    /// Sets or removes the fault of a part. Returns false, and changes nothing, if the part cannot have it.
    pub fn set(&mut self, part: &str, fault: Option<Fault>) -> bool {
        let network = self.network();
        let Some(p) = network.part(part) else { return false };
        if fault.is_some_and(|f| !f.fits(p, self.organ)) {
            return false;
        }
        self.faults.retain(|f| f.0 != p.key);
        if let Some(f) = fault {
            self.faults.push((p.key, f));
            self.faults.sort_by_key(|f| network.index(f.0));
        }
        true
    }

    pub fn fault(&self, part: &str) -> Option<Fault> {
        self.faults.iter().find(|f| f.0 == part).map(|f| f.1)
    }

    pub fn network(&self) -> Network {
        match self.organ {
            Organ::Heart => crate::heart::parts::network(&self.variants),
            Organ::Eye => crate::eye::parts::network(&self.variants),
        }
    }

    /// `heart.old.left-dominant.rca-mid_x`: organ, words, then parts with their fault.
    /// Letters, digits, `.`, `-` and `_` only, so it needs no escaping in an address.
    pub fn to_text(&self) -> String {
        let words = WORDS.iter().filter(|w| w.2(self)).map(|w| w.0.to_string());
        let faults = self.faults.iter().map(|(k, f)| format!("{k}_{}", f.text()));
        std::iter::once(self.organ.key().to_string()).chain(words).chain(faults).collect::<Vec<_>>().join(".")
    }

    /// `None` if any piece is unknown: a wrong address must not show a wrong case.
    pub fn parse(text: &str) -> Option<Self> {
        let mut pieces = text.split('.');
        let organ = match pieces.next()? {
            "heart" => Organ::Heart,
            "eye" => Organ::Eye,
            _ => return None,
        };
        let mut state = Self::healthy(organ);
        for piece in pieces {
            if let Some((key, fault)) = piece.split_once('_') {
                if state.fault(key).is_some() || !state.set(key, Some(Fault::parse(fault)?)) {
                    return None;
                }
            } else {
                WORDS.iter().find(|w| w.0 == piece)?.1(&mut state);
            }
        }
        Some(state)
    }
}
