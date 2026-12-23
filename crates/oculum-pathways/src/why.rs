//! Why something fails: one short text for each rule of the model, with its sources.
//!
//! The effect names the rules that took part. The texts explain the model; they say nothing about a person.

use crate::eye;
use crate::heart::{self, rhythm::Kind as Beat};
use crate::network::{Kind, Layer, Network};
use crate::state::{Fault, Stage, State};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub key: &'static str,
    /// First authors, year.
    pub authors: &'static str,
    pub year: u16,
    pub title: &'static str,
    /// PubMed number.
    pub pmid: u32,
}

const fn source(key: &'static str, authors: &'static str, year: u16, title: &'static str, pmid: u32) -> Source {
    Source { key, authors, year, title, pmid }
}

/// Title, authors and year were compared with PubMed on 2026-12-23.
#[rustfmt::skip]
pub const SOURCES: [Source; 42] = [
    source("durrer", "Durrer D, van Dam RT, Freud GE", 1970, "Total excitation of the isolated human heart", 5482907),
    source("cerqueira", "Cerqueira MD, Weissman NJ, Dilsizian V", 2002, "Standardized myocardial segmentation and nomenclature for tomographic imaging of the heart", 11815441),
    source("ortiz-perez", "Ortiz-Pérez JT, Rodríguez J, Meyers SN", 2008, "Correspondence between the 17-segment model and coronary arterial anatomy using contrast-enhanced cardiac magnetic resonance imaging", 19356440),
    source("surawicz", "Surawicz B, Childers R, Deal BJ", 2009, "AHA/ACCF/HRS recommendations for the standardization and interpretation of the electrocardiogram: part III: intraventricular conduction disturbances", 19228822),
    source("wagner", "Wagner GS, Macfarlane P, Wellens H", 2009, "AHA/ACCF/HRS recommendations for the standardization and interpretation of the electrocardiogram: part VI: acute ischemia/infarction", 19228819),
    source("zimetbaum", "Zimetbaum PJ, Josephson ME", 2003, "Use of the electrocardiogram in acute myocardial infarction", 12621138),
    source("engelen", "Engelen DJ, Gorgels AP, Cheriex EC", 1999, "Value of the electrocardiogram in localizing the occlusion site in the left anterior descending coronary artery in acute anterior myocardial infarction", 10440150),
    source("birnbaum", "Birnbaum Y, Hasdai D, Sclarovsky S", 1996, "Acute myocardial infarction entailing ST-segment elevation in lead aVL: electrocardiographic differentiation among occlusion of the left anterior descending, first diagonal, and first obtuse marginal coronary arteries", 8554017),
    source("yamaji", "Yamaji H, Iwasaki K, Kusachi S", 2001, "Prediction of acute left main coronary artery obstruction by 12-lead electrocardiography", 11691506),
    source("li", "Li D, Li CY, Yong AC", 1998, "Source of electrocardiographic ST changes in subendocardial ischemia", 9598593),
    source("dunn", "Dunn RF, Freedman B, Bailey IK", 1981, "Localization of coronary artery disease with exercise electrocardiography", 7304431),
    source("gould", "Gould KL, Lipscomb K, Hamilton GW", 1974, "Physiologic basis for assessing critical coronary stenosis", 4808557),
    source("uren", "Uren NG, Melin JA, De Bruyne B", 1994, "Relation between myocardial blood flow and the severity of coronary-artery stenosis", 8190154),
    source("bayes", "Bayés de Luna A, Wagner G, Birnbaum Y", 2006, "A new terminology for left ventricular walls and location of myocardial infarcts that present Q wave based on the standard of cardiac magnetic resonance imaging", 17043179),
    source("holland", "Holland RP, Brooks H", 1977, "TQ-ST segment mapping: critical review and analysis of current concepts", 327784),
    source("yan", "Yan GX, Antzelevitch C", 1998, "Cellular basis for the normal T wave and the electrocardiographic manifestations of the long-QT syndrome", 9799215),
    source("vassallo", "Vassallo JA, Cassidy DM, Marchlinski FE", 1984, "Endocardial activation of left bundle branch block", 6705167),
    source("elizari", "Elizari MV, Acunzo RS, Ferreiro M", 2007, "Hemiblocks revisited", 17339573),
    source("kusumoto", "Kusumoto FM, Schoenfeld MH, Barrett C", 2019, "2018 ACC/AHA/HRS Guideline on the Evaluation and Management of Patients With Bradycardia and Cardiac Conduction Delay", 30586772),
    source("frink", "Frink RJ, James TN", 1973, "Normal blood supply to the human His bundle and proximal bundle branches", 4686608),
    source("kuniewicz", "Kuniewicz M, Ostrowski P, Bonczar M", 2023, "The anatomy of the atrioventricular nodal artery: A meta-analysis with implications for cardiothoracic surgery and ablation procedures", 37245092),
    source("vikse", "Vikse J, Henry BM, Roy J", 2016, "Anatomical Variations in the Sinoatrial Nodal Artery: A Meta-Analysis and Clinical Considerations", 26849441),
    source("rentrop", "Rentrop KP, Cohen M, Blanke H", 1985, "Changes in collateral channel filling immediately after controlled coronary artery occlusion by an angioplasty balloon in human subjects", 3156171),
    source("kosuge", "Kosuge M, Kimura K, Ishikawa T", 1998, "New electrocardiographic criteria for predicting the site of coronary artery occlusion in inferior wall acute myocardial infarction", 9856912),
    source("nable", "Nable JV, Brady W", 2009, "The evolution of electrocardiographic changes in ST-segment elevation myocardial infarction", 19751632),
    source("gorlin", "Gorlin R, Gorlin SG", 1951, "Hydraulic formula for calculation of the area of the stenotic mitral valve, other cardiac valves, and central circulatory shunts", 14799435),
    source("hayreh-crao", "Hayreh SS, Zimmerman MB", 2005, "Central retinal artery occlusion: visual outcome", 16138997),
    source("hayreh-brao", "Hayreh SS, Podhajsky PA, Zimmerman MB", 2009, "Branch retinal artery occlusion: natural history of visual outcome", 19376586),
    source("hayreh-pca", "Hayreh SS", 2004, "Posterior ciliary artery circulation in health and disease: the Weisenfeld lecture", 14985286),
    source("hayreh-aion", "Hayreh SS, Zimmerman B", 2005, "Visual field abnormalities in nonarteritic anterior ischemic optic neuropathy: their pattern and prevalence at initial examination", 16286618),
    source("birol", "Birol G, Wang S, Budzynski E", 2007, "Oxygen distribution and consumption in the macaque retina", 17557923),
    source("justice", "Justice J Jr, Lehmann RP", 1976, "Cilioretinal arteries. A study based on review of stereo fundus photographs and fluorescein angiographic findings", 949278),
    source("tanaka", "Tanaka T, Doijiri R, Saito K", 2014, "Validation of ultrasound parameters to assess collateral flow via ophthalmic artery in internal carotid artery occlusion", 24268102),
    source("garway-heath", "Garway-Heath DF, Poinoosawmy D, Fitzke FW", 2000, "Mapping the visual field to the optic disc in normal tension glaucoma eyes", 11013178),
    source("keltner", "Keltner JL, Johnson CA, Spurr JO", 1993, "Baseline visual field profile of optic neuritis", 8431161),
    source("karanjia", "Karanjia N, Jacobson DM", 1999, "Compression of the prechiasmatic optic nerve produces a junctional scotoma", 10458197),
    source("horton-knee", "Horton JC", 2020, "Wilbrand's Knee: To Be or Not to Be a Knee?", 32796340),
    source("oconnell", "O'Connell JE, Du Boulay EP", 1973, "Binasal hemianopia", 4753868),
    source("zhang", "Zhang X, Kedar S, Lynn MJ", 2006, "Homonymous hemianopias: clinical-anatomic correlations in 904 cases", 16567710),
    source("barton", "Barton JJ, Hefter R, Chang B", 2005, "The field defects of anterior temporal lobectomy: a quantitative reassessment of Meyer's loop", 15917289),
    source("horton-map", "Horton JC, Hoyt WF", 1991, "The representation of the visual field in human striate cortex. A revision of the classic Holmes map", 2043069),
    source("horton-sparing", "Horton JC, Economides JR, Adams DL", 2021, "The Mechanism of Macular Sparing", 33979527),
];

/// Sources used in tests and pupil rules, kept apart to keep the table above readable.
#[rustfmt::skip]
pub const MORE_SOURCES: [Source; 18] = [
    source("lepore", "Lepore FE", 2001, "The preserved temporal crescent: the clinical implications of an \"endangered\" finding", 11723292),
    source("miki", "Miki A, Liu GT, Raz J", 2000, "Contralateral monocular dominance in anterior visual cortex confirmed by functional magnetic resonance imaging", 11124303),
    source("newman-wasser", "Newman-Wasser S, Akella SS, Schultz J", 2019, "Occipital tip injury with homonymous central scotoma: OCT-NFL and RGC correlation", 30766939),
    source("kardon-tract", "Kardon R, Kawasaki A, Miller NR", 2006, "Origin of the relative afferent pupillary defect in optic tract lesions", 16877073),
    source("kawasaki", "Kawasaki A, Miller NR, Kardon R", 2010, "Pupillographic investigation of the relative afferent pupillary defect associated with a midbrain lesion", 19923003),
    source("kardon-light", "Kardon R", 1995, "Pupillary light reflex", 10160414),
    source("kerr", "Kerr FW, Hollowell OW", 1964, "Location of pupillomotor and accommodation fibres in the oculomotor nerve: experimental observations on paralytic mydriasis", 14213479),
    source("mason", "Mason JW, Ramseth DJ, Chanter DO", 2007, "Electrocardiographic reference ranges derived from 79,743 ambulatory subjects", 17276451),
    source("sapin", "Sapin PM, Musselman DR, Dehmer GJ", 1992, "Implications of inferior ST-segment elevation accompanying anterior wall acute myocardial infarction for the angiographic morphology of the left anterior descending coronary artery morphology and site of occlusion", 1550013),
    source("brady", "Brady WJ", 1998, "Acute posterior wall myocardial infarction: electrocardiographic manifestations", 9672466),
    source("zhou", "Zhou P, Wu Y, Wang M", 2023, "Identifying the culprit artery via 12-lead electrocardiogram in inferior wall ST-segment elevation myocardial infarction: A meta-analysis", 36317727),
    source("celesia", "Celesia GG, Brigell MG, Vaphiades MS", 1997, "Hemianopic anosognosia", 9222175),
    source("zur", "Zur D, Ullman S", 2003, "Filling-in of retinal scotomas", 12676241),
    source("triantafyllou", "Triantafyllou G, Paschopoulos I, Piagkou M", 2026, "Global prevalence and clinical implications of coronary artery dominance: a meta-analysis", 42805498),
    source("diego", "Di Diego JM, Antzelevitch C", 2003, "Cellular basis for ST-segment changes observed during ischemia", 14716579),
    source("mcfadzean", "McFadzean R, Brosnahan D, Hadley D", 1994, "Representation of the visual field in the occipital striate cortex", 8148333),
    source("engblom", "Engblom H, Foster JE, Martin TN", 2005, "The relationship between electrical axis by 12-lead electrocardiogram and anatomical axis of the heart by cardiac magnetic resonance in healthy subjects", 16169332),
    source("dower", "Dower GE, Machado HB, Osborne JA", 1980, "On deriving the electrocardiogram from vectoradiographic leads", 6993081),
];

pub fn source_by_key(key: &str) -> Option<&'static Source> {
    SOURCES.iter().chain(&MORE_SOURCES).find(|s| s.key == key)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub key: &'static str,
    pub text: &'static str,
    pub sources: &'static [&'static str],
}

const fn rule(key: &'static str, text: &'static str, sources: &'static [&'static str]) -> Rule {
    Rule { key, text, sources }
}

#[rustfmt::skip]
pub const RULES: [Rule; 47] = [
    // Heart: supply
    rule("closed-artery", "No blood passes a closed artery. Everything it feeds beyond that point goes short; what branches off before it is spared.", &["cerqueira", "ortiz-perez"]),
    rule("narrow-rest", "At rest a narrowed artery still brings enough, until about 85 % of its width is gone.", &["gould", "uren"]),
    rule("narrow-effort", "Working muscle needs about three times the blood. A narrowed artery cannot follow, although it was wide enough at rest.", &["gould", "uren"]),
    rule("bypass", "Small connections from another coronary artery have grown wide enough to feed the muscle at rest.", &["rentrop"]),
    rule("dominance", "Which artery reaches the back of the heart differs between people. In about four of five it is the right one.", &["triantafyllou"]),
    rule("tissue-at-risk", "The artery of this conduction tissue is closed. It may fail, often it does not: the model only marks it.", &["frink", "kuniewicz", "vikse", "engelen"]),
    // Heart: muscle and leads
    rule("st-up", "Muscle without blood holds less charge than its neighbours. Between them a current flows that points to the hurt wall. Leads that look at this wall from outside rise after the QRS complex.", &["holland", "diego", "wagner"]),
    rule("st-mirror", "Leads on the other side of the heart see the same current from behind and sink. Their own wall can be healthy.", &["holland", "wagner"]),
    rule("st-down-everywhere", "With too little blood, but not none, the inner layer suffers. The current points inwards, so most leads sink and aVR rises. This does not show which artery is narrow.", &["li", "dunn", "yamaji"]),
    rule("right-ventricle", "The free wall of the right ventricle lies at the front right, nearest to V1. The usual twelve leads see it poorly; a lead on the right side of the chest sees it better.", &["zimetbaum", "kosuge"]),
    rule("tall-t", "In the first minutes the hurt muscle recovers earlier than the rest. The T wave over it grows tall and wide.", &["nable"]),
    rule("late-t", "After days the living outer layer recovers late. The T wave over it turns over.", &["nable", "yan"]),
    rule("q-wave", "Dead muscle makes no current. The healthy wall opposite is no longer balanced and draws a Q wave in the leads over the scar.", &["bayes"]),
    rule("hidden-scar", "A scar in this place does not reach the size of a Q wave in the usual leads.", &["bayes"]),
    // Heart: current
    rule("right-bundle", "The right ventricle is not reached by its own bundle. The current comes through the septum from the left, late: a second rise in V1, a wide S in I and V6.", &["surawicz"]),
    rule("left-bundle", "The left ventricle is reached only through the septum, from the right. QRS gets wide, its first part points to the left, and the recovery runs the other way round too.", &["surawicz", "vassallo"]),
    rule("front-fibres", "The front fibres of the left bundle are cut. The current starts at the lower wall and runs up to the front wall last: the axis turns to the left.", &["surawicz", "elizari"]),
    rule("rear-fibres", "The rear fibres of the left bundle are cut. The current starts at the front wall and runs down to the lower wall last: the axis turns to the right.", &["surawicz", "elizari"]),
    rule("late-bundle", "The bundle conducts, but late. The muscle it serves is partly reached from the other side.", &["surawicz"]),
    rule("slow-node", "Every beat passes, but later: the PR interval is long.", &["kusumoto"]),
    rule("longer-then-lost", "The AV node needs longer for each beat until one is lost. Then it starts again.", &["kusumoto"]),
    rule("suddenly-lost", "Below the AV node beats are lost without warning. The PR interval of the others stays the same.", &["kusumoto"]),
    rule("no-passage", "Nothing passes from the atria to the ventricles. Both beat on their own, the ventricles more slowly.", &["kusumoto"]),
    rule("reserve-near", "A reserve rhythm starts near the AV node and uses the usual bundles: slow, but with a narrow QRS.", &["kusumoto"]),
    rule("reserve-far", "The reserve rhythm starts far down in the ventricles. It is slower, less sure, and spreads through muscle: QRS is wide. The place of the start is a guess of the model.", &["kusumoto"]),
    rule("silent-sinus", "The sinus node gives no beat. There is no P wave; the region of the AV node leads.", &["kusumoto"]),
    // Heart: valves
    rule("narrow-valve", "The same blood has to pass a smaller opening. The chamber before it presses harder: half the area costs four times the pressure.", &["gorlin"]),
    // Eye: supply
    rule("inner-retina", "The central retinal artery feeds the inner layers of the retina. Without it the light cells still work, but their signal is not passed on.", &["hayreh-crao", "birol"]),
    rule("retinal-branch", "Each branch feeds one quarter of the retina. The picture on the retina is upside down and reversed, so the missing field lies opposite.", &["hayreh-brao"]),
    rule("outer-retina", "The choroid feeds the light cells. Its arteries, the ciliary arteries, divide it into a nasal and a temporal part.", &["hayreh-pca", "birol"]),
    rule("cilioretinal", "In about a third of eyes a branch of the ciliary arteries reaches the retina. Here it feeds the macula, which stays alive when the central artery is closed.", &["justice", "hayreh-crao"]),
    rule("disc-halves", "The optic disc is fed by the ciliary arteries, not by the central retinal artery. If one half fails, the upper or lower half of the field is lost.", &["hayreh-pca", "hayreh-aion"]),
    rule("eye-bypass", "Blood from the external carotid artery can enter the ophthalmic artery from the front. Whether it is enough differs between people.", &["tanaka"]),
    // Eye: signal
    rule("fibre-arch", "Fibres from the temporal retina run in an arch around the macula and never cross the horizontal line. The missing field is an arch that stops there.", &["garway-heath"]),
    rule("macula-bundle", "The bundle of the macula carries the sharpest vision. Without it a spot is missing in the middle, up to the blind spot.", &["keltner"]),
    rule("one-nerve", "Before the chiasm each nerve carries one eye. Only this eye loses field.", &["keltner"]),
    rule("crossing", "In the chiasm the fibres of both nasal halves of the retina cross. They see the outer halves of the field.", &["horton-knee"]),
    rule("junction", "Where the nerve meets the chiasm, a lesion takes this eye and also crossing fibres of the other: there the upper outer part is missing.", &["karanjia", "horton-knee"]),
    rule("outer-chiasm", "Fibres of the temporal half of the retina stay on their side, at the outer edge of the chiasm. They see the inner half of the field.", &["oconnell"]),
    rule("behind-chiasm", "Behind the chiasm each side carries the opposite half of the field, from both eyes.", &["zhang"]),
    rule("radiation", "The lower part of the radiation swings forward through the temporal lobe and carries the upper field. The upper part carries the lower field.", &["barton"]),
    rule("cortex-banks", "The lower bank of the visual cortex sees the upper field, the upper bank the lower field. The macula lies at the tip, the outermost field at the front end.", &["horton-map"]),
    rule("macula-spared", "The tip of the lobe, where the macula lies, is also fed by the middle cerebral artery in many people. The middle of the field stays.", &["horton-sparing"]),
    rule("filled-in", "What is missing is often not seen as black. The brain fills the gap, and many do not notice it.", &["celesia", "zur"]),
    // Pupils
    rule("weaker-light", "Light in this eye sends less signal to the brain stem. When the light swings over from the other eye, both pupils widen.", &["kardon-tract", "kardon-light"]),
    rule("pupil-spared", "The fibres for the pupil leave before the lateral geniculate body. Damage further back leaves the light reaction normal.", &["kardon-light"]),
    rule("fixed-pupil", "The way back to the iris is broken. This pupil stays wide whichever eye is lit; the other one reacts to both.", &["kerr", "kardon-light"]),
];

/// A rule that took part, and the parts it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Reason {
    pub rule: &'static Rule,
    pub parts: Vec<&'static str>,
}

#[derive(Default)]
struct List(Vec<Reason>);

impl List {
    fn add(&mut self, when: bool, key: &str, parts: &[&'static str]) {
        let Some(rule) = RULES.iter().find(|r| r.key == key).filter(|_| when) else { return };
        match self.0.iter_mut().find(|r| r.rule.key == key) {
            Some(r) => r.parts.extend(parts.iter().filter(|p| !r.parts.contains(p)).copied().collect::<Vec<_>>()),
            None => self.0.push(Reason { rule, parts: parts.to_vec() }),
        }
    }
}

pub fn heart(state: &State, network: &Network, e: &heart::Effect) -> Vec<Reason> {
    let mut list = List::default();
    let stopped = |s: std::ops::RangeInclusive<usize>| s.clone().any(|i| e.supply.stopped[i] > 0.0);
    let left_stopped = stopped(1..=17);
    for &(key, fault) in &state.faults {
        let kind = network.part(key).map(|p| p.kind);
        match (kind, fault) {
            (Some(Kind::Vessel), Fault::Blocked) => list.add(true, "closed-artery", &[key]),
            (Some(Kind::Vessel), _) => list.add(true, if state.effort && e.muscle_short > 0.0 { "narrow-effort" } else { "narrow-rest" }, &[key]),
            (Some(Kind::Valve), _) => list.add(true, "narrow-valve", &[key]),
            _ => {}
        }
    }
    list.add(state.variants.collaterals && !state.faults.is_empty(), "bypass", &[]);
    list.add(state.variants.dominance != crate::state::Dominance::Right, "dominance", &[]);
    let injury = matches!(state.stage, Stage::Minutes | Stage::Hours);
    let rises = e.numbers.st_mv.iter().any(|&v| v >= 0.1);
    list.add(left_stopped && injury && rises, "st-up", &[]);
    list.add(left_stopped && injury && rises && e.numbers.st_mv.iter().any(|&v| v <= -0.05), "st-mirror", &[]);
    list.add(left_stopped && state.stage == Stage::Minutes, "tall-t", &[]);
    list.add(left_stopped && state.stage == Stage::Days, "late-t", &[]);
    let has_q = e.shapes.iter().enumerate().any(|(i, s)| i != 3 && s.q_ms >= 30.0 && s.q > 0.1);
    list.add(left_stopped && !injury && has_q, "q-wave", &[]);
    list.add(left_stopped && state.stage == Stage::Old && !has_q, "hidden-scar", &[]);
    list.add(e.supply.stopped[18..=20].iter().any(|&s| s > 0.6), "right-ventricle", &["rv-base", "rv-middle", "rv-tip"]);
    list.add(e.supply.short[1..=17].iter().any(|&s| s > 0.0), "st-down-everywhere", &[]);
    list.add(!e.at_risk.is_empty(), "tissue-at-risk", &e.at_risk);

    let off = |key: &str| heart::blocked(state, key);
    let whole_left = off("lbb") || (off("laf") && off("lpf"));
    if e.rhythm.kind != Beat::ReserveFar {
        list.add(off("rbb"), "right-bundle", &["rbb"]);
        list.add(whole_left, "left-bundle", &["lbb"]);
        list.add(off("laf") && !whole_left, "front-fibres", &["laf"]);
        list.add(off("lpf") && !whole_left, "rear-fibres", &["lpf"]);
    }
    for key in ["rbb", "lbb", "laf", "lpf"] {
        if let (Some(Fault::Delayed(_)), Some(p)) = (state.fault(key), network.part(key)) {
            list.add(true, "late-bundle", &[p.key]);
        }
    }
    for key in ["av-node", "his", "atria-paths"] {
        if let (Some(Fault::Delayed(_)), Some(p)) = (state.fault(key), network.part(key)) {
            list.add(true, "slow-node", &[p.key]);
        }
    }
    match e.rhythm.kind {
        Beat::Conducted => {}
        Beat::LongerThenLost => list.add(true, "longer-then-lost", &["av-node"]),
        Beat::SuddenlyLost => list.add(true, "suddenly-lost", &["his"]),
        Beat::ReserveNear => {
            list.add(true, "no-passage", &["av-node"]);
            list.add(true, "reserve-near", &["his"]);
        }
        Beat::ReserveFar => {
            list.add(true, "no-passage", &[]);
            list.add(true, "reserve-far", &[]);
        }
        Beat::NoSinus => {
            list.add(true, "silent-sinus", &["sinus-node"]);
            list.add(true, "reserve-near", &["his"]);
        }
    }
    list.0
}

pub fn eye(state: &State, network: &Network, e: &eye::Effect) -> Vec<Reason> {
    let mut list = List::default();
    let stem = |key: &'static str| key.strip_suffix("-r").or_else(|| key.strip_suffix("-l")).unwrap_or(key);
    // Only what fails by itself and has a healthy way before it: the place where the signal stops.
    for (i, part) in network.parts.iter().enumerate() {
        if e.left[i] >= 0.999 {
            continue;
        }
        let rule = match (part.layer, stem(part.key)) {
            (Layer::Supply, "inner-ut" | "inner-un" | "inner-lt" | "inner-ln" | "inner-m") => {
                let eye = if part.key.ends_with("-r") { "r" } else { "l" };
                let whole = ["inner-ut", "inner-un", "inner-lt", "inner-ln"].iter().all(|s| network.index(&format!("{s}-{eye}")).is_some_and(|k| e.left[k] == 0.0));
                if whole { "inner-retina" } else { "retinal-branch" }
            }
            (Layer::Supply, "outer-t" | "outer-n") => "outer-retina",
            (_, "fib-u" | "fib-l" | "fib-n") => "fibre-arch",
            (_, "fib-m") => "macula-bundle",
            (_, "disc-u" | "disc-l") => "disc-halves",
            (_, "nerve") => "one-nerve",
            (_, "junction") => "junction",
            (_, "crossing") => "crossing",
            (_, "side") => "outer-chiasm",
            (_, "tract" | "lgn") => "behind-chiasm",
            (_, "rad-u" | "rad-l") => "radiation",
            (_, "v1-u" | "v1-l" | "v1-front" | "v1-tip") => "cortex-banks",
            _ => continue,
        };
        list.add(true, rule, &[part.key]);
    }
    for side in ["r", "l"] {
        let left = |s: &str| network.index(&format!("{s}-{side}")).map_or(1.0, |i| e.left[i]);
        let eye = usize::from(side == "l");
        list.add(left("cra") == 0.0 && eye::variant(state, eye) && left("inner-m") > 0.0, "cilioretinal", &[]);
        list.add(left("ica") == 0.0 && left("oa") > 0.0, "eye-bypass", &[]);
        list.add(left("pca") == 0.0 && left("v1-tip") > 0.0, "macula-spared", &[]);
    }
    let field_lost = e.cells.iter().any(|c| c.1 < 0.5);
    list.add(field_lost, "filled-in", &[]);
    list.add(e.pupils.weaker.is_some(), "weaker-light", &[]);
    let far_back = network.parts.iter().enumerate().any(|(i, p)| e.left[i] < 0.5 && matches!(stem(p.key), "lgn" | "rad-u" | "rad-l" | "v1-u" | "v1-l" | "v1-front" | "v1-tip"));
    list.add(far_back && e.pupils.weaker.is_none() && !e.pupils.fixed.contains(&true), "pupil-spared", &[]);
    list.add(e.pupils.fixed.contains(&true), "fixed-pupil", &[]);
    list.0
}
