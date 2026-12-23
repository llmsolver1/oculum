//! Parts and links, and how blood or a signal finds its way through them.

/// What a part is. Decides which faults it can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Vessel,
    Conduction,
    /// Muscle of the heart, as one of the segments.
    Muscle,
    Chamber,
    Valve,
    Retina,
    Nerve,
    Brain,
    /// Muscle that moves the pupil.
    Pupil,
}

/// Which map a part is drawn on. One organ has several maps over the same body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    /// Heart and eye: arteries and what they feed.
    Supply,
    /// Heart: from the sinus node to the last fibres.
    Current,
    /// Heart: chambers, valves and vessels in the order of the blood.
    Blood,
    /// Eye: from the retina to the visual cortex.
    Signal,
    /// Eye: reaction of the pupil to light.
    Pupil,
}

impl Layer {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Supply => "Supply",
            Self::Current => "Current",
            Self::Blood => "Blood",
            Self::Signal => "Signal",
            Self::Pupil => "Pupil",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carries {
    Blood,
    Current,
    Signal,
}

/// Where a part is in the 3D atlas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mesh {
    /// The part itself.
    Own(&'static [&'static str]),
    /// Only a larger mesh that contains it. The interface must say so.
    Within(&'static [&'static str]),
    /// No mesh yet.
    None,
}

#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// Stable: it is written into addresses. Lower-case letters, digits and hyphens.
    pub key: &'static str,
    pub name: &'static str,
    /// Label on the map.
    pub short: &'static str,
    pub kind: Kind,
    pub layer: Layer,
    pub mesh: Mesh,
    /// Place on its map: 0-100 to the right, 0-140 down.
    pub at: (f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Usual,
    /// A bypass counts only as far as the usual way fails, and never feeds the vessel it comes from.
    /// This one reaches the part at its start: a fault in the part itself also stops it.
    BypassBefore,
    /// This one reaches the part beyond its narrow place.
    BypassBehind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    pub from: &'static str,
    pub to: &'static str,
    pub carries: Carries,
    /// Share of what the target needs that this link can bring. Two links of 1.0 are two full supplies:
    /// each is enough alone. 0.6 and 0.4 are two territories in one part.
    pub share: f64,
    pub way: Way,
}

impl Link {
    pub const fn new(from: &'static str, to: &'static str, carries: Carries, share: f64) -> Self {
        Self { from, to, carries, share, way: Way::Usual }
    }
}

/// Parts in the order of the flow: every link except a bypass leads to a later part.
#[derive(Clone, Debug)]
pub struct Network {
    pub parts: Vec<Part>,
    pub links: Vec<Link>,
}

impl Network {
    pub fn index(&self, key: &str) -> Option<usize> {
        self.parts.iter().position(|p| p.key == key)
    }

    pub fn part(&self, key: &str) -> Option<&Part> {
        self.index(key).map(|i| &self.parts[i])
    }

    fn incoming(&self, carries: Carries) -> Vec<Vec<(usize, f64, Way)>> {
        let mut into = vec![Vec::new(); self.parts.len()];
        for l in self.links.iter().filter(|l| l.carries == carries) {
            if let (Some(from), Some(to)) = (self.index(l.from), self.index(l.to)) {
                into[to].push((from, l.share, l.way));
            }
        }
        into
    }

    /// What arrives in each part, 0-1 of its need. `through` says how much of `amount` a part lets on.
    /// Parts without a way in are sources and start with 1.
    pub fn walk(&self, carries: Carries, through: impl Fn(usize, f64) -> f64) -> Vec<f64> {
        let into = self.incoming(carries);
        let run = |bypass_from: Option<&[f64]>| {
            let mut arrives = vec![0.0; self.parts.len()];
            for i in 0..self.parts.len() {
                let usual: Vec<_> = into[i].iter().filter(|l| l.2 == Way::Usual).collect();
                let mut sum = if usual.is_empty() { 1.0 } else { usual.iter().map(|l| l.1 * arrives[l.0]).sum::<f64>().min(1.0) };
                let join = |way: Way, own: f64| match bypass_from {
                    Some(donor) => into[i].iter().filter(|l| l.2 == way).map(|l| l.1 * donor[l.0]).fold(own, f64::max),
                    None => own,
                };
                sum = join(Way::BypassBefore, sum);
                arrives[i] = join(Way::BypassBehind, through(i, sum));
            }
            arrives
        };
        let without = run(None);
        if into.iter().flatten().any(|l| l.2 != Way::Usual) { run(Some(&without)) } else { without }
    }

    /// Everything that lies behind a part, itself included, whatever flows there.
    pub fn behind(&self, key: &str) -> Vec<&'static str> {
        let mut found: Vec<&'static str> = self.part(key).map(|p| p.key).into_iter().collect();
        let mut next = 0;
        while next < found.len() {
            let here = found[next];
            for l in self.links.iter().filter(|l| l.from == here && l.way == Way::Usual) {
                if !found.contains(&l.to) {
                    found.push(l.to);
                }
            }
            next += 1;
        }
        found
    }
}

impl Network {
    /// What a part gets from the vessels that feed it: each brings its share, as far as `f` says it works.
    pub fn fed(&self, to: &str, arrives: &[f64], f: impl Fn(f64) -> f64) -> f64 {
        let sum: f64 = self
            .links
            .iter()
            .filter(|l| l.to == to && l.carries == Carries::Blood && l.way == Way::Usual)
            .filter_map(|l| self.index(l.from).map(|i| l.share * f(arrives[i])))
            .sum();
        sum.min(1.0)
    }
}
