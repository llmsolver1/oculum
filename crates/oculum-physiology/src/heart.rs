//! The cardiac cycle: volumes, flows, valves and the movement of the wall.
//!
//! Sources
//! - Intervals: Alhakak et al. 2023, "Age- and sex-based normal reference ranges of the cardiac time
//!   intervals: the Copenhagen City Heart Study", doi:10.1007/s00392-023-02269-2 (heart-rate equations,
//!   whole population).
//! - Volumes and filling: OpenStax, Anatomy & Physiology 2e, sections 19.3 and 19.4 (130 ml before
//!   contraction, 70 ml ejected, atrial systole 100 ms adding 20–30% of filling).
//! - Atria, annular descent, wall thickness: Kawel-Boehm et al. 2020, doi:10.1186/s12968-020-00683-3.
//! - Right ventricle: volume relative to the left from doi:10.1186/s12968-021-00819-z; wall 3.0 mm from
//!   Prakash 1978, doi:10.1136/hrt.40.11.1257; annular descent 23 mm from doi:10.31729/jnma.5302.
//! - Venous return: 68 ± 8 % of the stroke volume enters the atria during ventricular systole and
//!   29 ± 10 % during diastole, at any resting rate. Steding-Ehrenborg et al. 2013, doi:10.1111/cpf.12020.
//! - Speed of the aortic cusps (21 cm/s): Leyh et al. 1999, doi:10.1161/01.cir.100.21.2153.
//!
//! Simplified: the right side keeps the left side's timing (its valves really open a little earlier
//! and close a little later), veins never flow backwards, not even during atrial systole, and no
//! valve leaks.

use crate::smooth;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HeartSide {
    /// Body → right heart → lungs.
    Right,
    /// Lungs → left heart → body.
    Left,
}

impl HeartSide {
    pub const ALL: [Self; 2] = [Self::Right, Self::Left];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Chamber {
    RightAtrium,
    RightVentricle,
    LeftAtrium,
    LeftVentricle,
}

impl Chamber {
    pub const ALL: [Self; 4] = [Self::RightAtrium, Self::RightVentricle, Self::LeftAtrium, Self::LeftVentricle];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Valve {
    Tricuspid,
    Pulmonary,
    Mitral,
    Aortic,
}

impl Valve {
    pub const ALL: [Self; 4] = [Self::Tricuspid, Self::Pulmonary, Self::Mitral, Self::Aortic];

    /// Inlet of a ventricle, as opposed to its outlet.
    pub const fn is_inlet(self) -> bool {
        matches!(self, Self::Tricuspid | Self::Mitral)
    }
}

/// Phases of the ventricles, in the order they follow each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    IsovolumicContraction,
    Ejection,
    IsovolumicRelaxation,
    RapidFilling,
    SlowFilling,
    AtrialSystole,
}

impl Phase {
    pub const ALL: [Self; 6] = [
        Self::IsovolumicContraction,
        Self::Ejection,
        Self::IsovolumicRelaxation,
        Self::RapidFilling,
        Self::SlowFilling,
        Self::AtrialSystole,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::IsovolumicContraction => "Isovolumic contraction",
            Self::Ejection => "Ejection",
            Self::IsovolumicRelaxation => "Isovolumic relaxation",
            Self::RapidFilling => "Rapid filling",
            Self::SlowFilling => "Slow filling",
            Self::AtrialSystole => "Atrial systole",
        }
    }
}

/// Moments of one beat in seconds. The beat starts when the inlet valves have closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// Outlet valves start to open.
    pub ejection: f64,
    /// Outlet valves have closed.
    pub relaxation: f64,
    /// Inlet valves start to open.
    pub filling: f64,
    pub slow_filling: f64,
    pub atrial_systole: f64,
    /// Inlet valves have closed: the next beat.
    pub end: f64,
}

/// One side of the heart. Volumes in ml, taken when the inlet valve closes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SideVolumes {
    ventricle: f64,
    atrium: f64,
    /// Largest volume of the atrium at rest, just before its valve opens.
    atrium_full: f64,
    /// Ventricle: length at its largest and descent of its base, mm.
    length_mm: f64,
    descent_mm: f64,
    /// Ventricle: wall thickness at its largest volume, mm.
    wall_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardiacCycle {
    pub rate_bpm: f64,
    /// Volume each ventricle ejects. Both sides eject the same.
    pub stroke_ml: f64,
    right: SideVolumes,
    left: SideVolumes,
}

/// Share of filling delivered by each wave.
const SLOW_SHARE: f64 = 0.07;
const ATRIAL_SHARE: f64 = 0.25;
/// Share of the venous return that flows evenly, and of the wave while the ventricles contract. The
/// rest follows when the inlet valves open.
const STEADY_RETURN: f64 = 0.16;
const SYSTOLIC_RETURN: f64 = 0.6;
const ATRIAL_SYSTOLE_S: f64 = 0.1;
/// Leaflets need about 50 ms to swing open: 1 cm at the measured 21 cm/s. Closing is taken as equal.
const LEAFLET_S: f64 = 0.05;
/// Opening of the inlet valves between the two filling waves.
const HALF_CLOSED: f64 = 0.4;

/// Fraction of a wave delivered at `u` (0..1) of its duration, and its rate. Early peak, at a third.
fn early_wave(u: f64) -> (f64, f64) {
    let u = u.clamp(0.0, 1.0);
    (u * u * (6.0 - 8.0 * u + 3.0 * u * u), 12.0 * u * (1.0 - u) * (1.0 - u))
}

/// The same for a wave that rises and falls evenly.
fn even_wave(u: f64) -> (f64, f64) {
    let u = u.clamp(0.0, 1.0);
    (smooth(u), 6.0 * u * (1.0 - u))
}

impl CardiacCycle {
    /// A resting adult at [`crate::HEART_RATE_BPM`].
    pub const RESTING: Self = Self {
        rate_bpm: crate::HEART_RATE_BPM,
        stroke_ml: 70.0,
        right: SideVolumes {
            // 86 against 74 ml/m² on the left.
            ventricle: 150.0,
            // Mean of men 46 and 89 ml; 14–79 and 46–132 are normal.
            atrium: 46.0,
            atrium_full: 94.0,
            length_mm: 93.0,
            descent_mm: 23.0,
            wall_mm: 3.0,
        },
        left: SideVolumes {
            ventricle: 130.0,
            // Mean of men 32 and 78 ml; 14–50 and 42–115 are normal.
            atrium: 32.0,
            atrium_full: 80.0,
            length_mm: 101.0,
            // Mean of the septal (15) and lateral (18) descent.
            descent_mm: 16.5,
            wall_mm: 8.0,
        },
    };

    /// The same heart at another rate. Shorter beats lose slow filling first.
    pub const fn at_rate(self, rate_bpm: f64) -> Self {
        Self { rate_bpm, ..self }
    }

    pub fn period_s(&self) -> f64 {
        60.0 / self.rate_bpm
    }

    pub fn timing(&self) -> Timing {
        let bpm = self.rate_bpm;
        let ejection = (49.0 - 0.15 * bpm) / 1000.0;
        let relaxation = ejection + (381.0 - 1.4 * bpm) / 1000.0;
        let filling = relaxation + (113.0 - 0.27 * bpm) / 1000.0;
        let end = self.period_s();
        let atrial_systole = end - ATRIAL_SYSTOLE_S;
        // The early wave takes 0.21 s at rest and gives way first when the beat shortens.
        let slow_filling = (filling + 0.21).min(filling + 0.9 * (atrial_systole - filling));
        Timing { ejection, relaxation, filling, slow_filling, atrial_systole, end }
    }

    /// Start and end of a phase within the beat, in seconds.
    pub fn span(&self, phase: Phase) -> (f64, f64) {
        let t = self.timing();
        match phase {
            Phase::IsovolumicContraction => (0.0, t.ejection),
            Phase::Ejection => (t.ejection, t.relaxation),
            Phase::IsovolumicRelaxation => (t.relaxation, t.filling),
            Phase::RapidFilling => (t.filling, t.slow_filling),
            Phase::SlowFilling => (t.slow_filling, t.atrial_systole),
            Phase::AtrialSystole => (t.atrial_systole, t.end),
        }
    }

    /// A moment that shows a phase at its clearest, for still pictures.
    pub fn still(&self, phase: Phase) -> f64 {
        let (from, to) = self.span(phase);
        from + 0.4 * (to - from)
    }

    fn side(&self, side: HeartSide) -> &SideVolumes {
        match side {
            HeartSide::Right => &self.right,
            HeartSide::Left => &self.left,
        }
    }

    pub fn at(&self, seconds: f64) -> CardiacState {
        let period = self.period_s();
        let beats = (seconds / period).floor();
        let now = (seconds - beats * period).clamp(0.0, period);
        let t = self.timing();
        let part = |from: f64, to: f64| (now - from) / (to - from);

        // Share of the stroke volume through outlet and inlet since the beat began, and its rate.
        let (ejected, eject_rate) = early_wave(part(t.ejection, t.relaxation));
        let (early, early_rate) = early_wave(part(t.filling, t.slow_filling));
        let (slow, slow_rate) = even_wave(part(t.filling, t.atrial_systole));
        let (kick, kick_rate) = even_wave(part(t.atrial_systole, t.end));
        let early_share = 1.0 - SLOW_SHARE - ATRIAL_SHARE;
        let filled = early_share * early + SLOW_SHARE * slow + ATRIAL_SHARE * kick;
        let fill_rate = early_share * early_rate / (t.slow_filling - t.filling)
            + SLOW_SHARE * slow_rate / (t.atrial_systole - t.filling)
            + ATRIAL_SHARE * kick_rate / (t.end - t.atrial_systole);

        let swing = |from: f64| smooth((now - from) / LEAFLET_S);
        let shut = |by: f64| smooth((now - by + LEAFLET_S) / LEAFLET_S);
        let outlet = swing(t.ejection) * (1.0 - shut(t.relaxation));
        let half = 1.0 - (1.0 - HALF_CLOSED) * smooth(part(t.filling + LEAFLET_S, t.slow_filling + LEAFLET_S))
            * (1.0 - swing(t.atrial_systole - 0.5 * LEAFLET_S));
        let inlet = swing(t.filling) * half * (1.0 - shut(t.end));

        let phase = Phase::ALL
            .into_iter()
            .rev()
            .find(|&p| now >= self.span(p).0)
            .unwrap_or(Phase::IsovolumicContraction);
        // The descending valve plane draws blood from the veins, until the ventricles relax. A second
        // wave follows the opening of the inlet valves.
        let calm = 0.5 * (t.relaxation + t.filling);
        let (drawn, drawn_rate) = even_wave(part(0.0, calm));
        let (late, late_rate) = early_wave(part(t.filling, t.atrial_systole));
        let late_share = 1.0 - STEADY_RETURN - SYSTOLIC_RETURN;
        let returned = STEADY_RETURN * now / period + SYSTOLIC_RETURN * drawn + late_share * late;
        let return_rate = STEADY_RETURN / period + SYSTOLIC_RETURN * drawn_rate / calm
            + late_share * late_rate / (t.atrial_systole - t.filling);
        let flow = {
            SideFlow {
                returned: self.stroke_ml * (beats + returned),
                filled: self.stroke_ml * (beats + filled),
                ejected: self.stroke_ml * (beats + ejected),
                return_ml_s: self.stroke_ml * return_rate,
                fill_ml_s: self.stroke_ml * fill_rate,
                eject_ml_s: self.stroke_ml * eject_rate / (t.relaxation - t.ejection),
            }
        };
        CardiacState {
            cycle: *self,
            phase,
            beat: now / period,
            inlet,
            outlet,
            right: flow,
            left: flow,
        }
    }
}

/// Totals since time zero (ml) and present rates (ml/s) at the three gates of one side.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SideFlow {
    returned: f64,
    filled: f64,
    ejected: f64,
    return_ml_s: f64,
    fill_ml_s: f64,
    eject_ml_s: f64,
}

/// Scale of a chamber against its shape at reference volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChamberShape {
    /// Across the long axis.
    pub radial: f64,
    /// Along the long axis.
    pub long: f64,
}

/// How the walls stand now. Volumes follow from it: reference volume × radial² × long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallShape {
    /// Against the volume when the inlet valve closes. The apex stays where it is.
    pub ventricle: ChamberShape,
    /// Against the largest volume, at the end of ejection. The roof stays where it is.
    pub atrium: ChamberShape,
    /// Descent of the valve plane towards the apex, mm.
    pub base_descent_mm: f64,
    /// Ventricular wall thickness, mm. Muscle keeps its volume, so it thickens as the cavity shrinks.
    pub wall_mm: f64,
}

/// The heart at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardiacState {
    cycle: CardiacCycle,
    pub phase: Phase,
    /// Position in the beat, 0..1, from the closure of the inlet valves.
    pub beat: f64,
    inlet: f64,
    outlet: f64,
    right: SideFlow,
    left: SideFlow,
}

impl CardiacState {
    fn side(&self, side: HeartSide) -> &SideFlow {
        match side {
            HeartSide::Right => &self.right,
            HeartSide::Left => &self.left,
        }
    }

    /// Volume each ventricle ejects per beat, ml.
    pub fn stroke_ml(&self) -> f64 {
        self.cycle.stroke_ml
    }

    /// Blood in a chamber, ml.
    pub fn volume(&self, chamber: Chamber) -> f64 {
        let (side, atrium) = match chamber {
            Chamber::RightAtrium => (HeartSide::Right, true),
            Chamber::RightVentricle => (HeartSide::Right, false),
            Chamber::LeftAtrium => (HeartSide::Left, true),
            Chamber::LeftVentricle => (HeartSide::Left, false),
        };
        let (flow, start) = (self.side(side), self.cycle.side(side));
        if atrium { start.atrium + flow.returned - flow.filled } else { start.ventricle + flow.filled - flow.ejected }
    }

    /// Flow through a valve, ml/s. Never negative.
    pub fn flow(&self, valve: Valve) -> f64 {
        match valve {
            Valve::Tricuspid => self.right.fill_ml_s,
            Valve::Pulmonary => self.right.eject_ml_s,
            Valve::Mitral => self.left.fill_ml_s,
            Valve::Aortic => self.left.eject_ml_s,
        }
    }

    /// Venous return into the atrium of a side, ml/s.
    pub fn venous_return(&self, side: HeartSide) -> f64 {
        self.side(side).return_ml_s
    }

    /// Blood that has passed a valve since time zero, ml. Constant while the valve is closed.
    pub fn passed(&self, valve: Valve) -> f64 {
        match valve {
            Valve::Tricuspid => self.right.filled,
            Valve::Pulmonary => self.right.ejected,
            Valve::Mitral => self.left.filled,
            Valve::Aortic => self.left.ejected,
        }
    }

    /// 0 closed, 1 fully open.
    pub fn opening(&self, valve: Valve) -> f64 {
        if valve.is_inlet() { self.inlet } else { self.outlet }
    }

    /// Shortening of the ventricular muscle, 0 at rest and 1 at the end of ejection.
    pub fn contraction(&self) -> f64 {
        let full = self.cycle.left.ventricle;
        ((full - self.volume(Chamber::LeftVentricle)) / self.cycle.stroke_ml).clamp(0.0, 1.0)
    }

    /// Twist of the left ventricle, 0 at rest and 1 at the end of ejection. It winds up with the
    /// contraction and is let go like a spring: about 37 % is undone before the mitral valve opens
    /// (doi:10.1152/ajpheart.00131.2010), the rest during rapid filling.
    pub fn twist(&self) -> f64 {
        let t = self.cycle.timing();
        let now = self.beat * self.cycle.period_s();
        if now < t.relaxation {
            return self.contraction();
        }
        let part = |now: f64| ((now - t.relaxation) / (t.slow_filling - t.relaxation)).clamp(0.0, 1.0);
        // smooth(0.41) = 0.37
        let bend = 0.41f64.ln() / part(t.filling).ln();
        1.0 - smooth(part(now).powf(bend))
    }

    /// Blood that has come back into the atrium of a side since time zero, ml.
    pub fn returned(&self, side: HeartSide) -> f64 {
        self.side(side).returned
    }

    pub fn wall(&self, side: HeartSide) -> WallShape {
        let s = self.cycle.side(side);
        let (ventricle, atrium) = match side {
            HeartSide::Right => (Chamber::RightVentricle, Chamber::RightAtrium),
            HeartSide::Left => (Chamber::LeftVentricle, Chamber::LeftAtrium),
        };
        let volume = self.volume(ventricle);
        // The base follows the volume: down with ejection, back in two steps with the filling waves.
        let descent = s.descent_mm * ((s.ventricle - volume) / self.cycle.stroke_ml);
        let long = 1.0 - descent / s.length_mm;
        let radial = (volume / s.ventricle / long).sqrt();
        // Atria are about half as long as the ventricles and stretch by the same descent.
        let atrium_long = 1.0 + 2.0 * descent / s.length_mm;
        let largest = s.atrium_full;
        WallShape {
            ventricle: ChamberShape { radial, long },
            atrium: ChamberShape { radial: (self.volume(atrium) / largest / atrium_long).sqrt(), long: atrium_long },
            base_descent_mm: descent,
            wall_mm: wall_thickness(s, radial, long),
        }
    }
}

/// Thickness that keeps the muscle's volume: half an ellipsoid with its base at the valve plane,
/// whose mean radius follows from the volume and length at the start of the beat.
fn wall_thickness(s: &SideVolumes, radial: f64, long: f64) -> f64 {
    // V = 2/3·π·r²·L for a half ellipsoid, in mm and mm³.
    let radius = (s.ventricle * 1000.0 / (2.0 / 3.0 * std::f64::consts::PI * s.length_mm)).sqrt();
    let shell = |r: f64, l: f64, h: f64| (r + h) * (r + h) * (l + h) - r * r * l;
    let muscle = shell(radius, s.length_mm, s.wall_mm);
    let (r, l) = (radius * radial, s.length_mm * long);
    let (mut low, mut high) = (0.0, 4.0 * s.wall_mm);
    for _ in 0..40 {
        let mid = 0.5 * (low + high);
        if shell(r, l, mid) < muscle { low = mid } else { high = mid }
    }
    0.5 * (low + high)
}
