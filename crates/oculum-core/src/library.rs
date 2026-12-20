//! Clinical reasoning library: conditions, safe home self-checks, a structured history-question
//! bank and a first-principles analysis of the patient case.
//!
//! EDUCATIONAL CONTENT ONLY. Nothing in this module is a diagnosis, a triage tool or medical
//! advice. It teaches how experienced ophthalmologists and neuro-ophthalmologists reason about
//! flashes, photopsia and other transient visual phenomena. Numbers are quoted as *typical*
//! values; real patients vary. Any sudden visual loss, curtain, new shower of floaters, painful
//! red eye or neurological symptom needs same-day (often emergency) professional examination.
//!
//! The words live in the `library` pack (`apps/web/packs/library`); this module keeps the typed
//! keys code branches on ([`ConditionCategory`], [`Urgency`]) and builds the `'static` records
//! below once per registry version.

mod pack;

use std::collections::BTreeMap;

use oculum_content::{Text, catalogue, tr};
use serde::{Deserialize, Serialize};

pub use pack::*;

use crate::content::{keys, slice, texts};

/// Scenario names exposed by `oculum-vision` (`ScenarioId::as_str`). Conditions reference these
/// by name only so that `oculum-core` does not depend on `oculum-vision`.
pub const VISION_SCENARIOS: [&str; 9] = [
    "healthy",
    "baseline",
    "vasospasm",
    "migraine-aura",
    "susac",
    "vzv",
    "immune",
    "mitochondrial",
    "infectious",
];

/// Broad anatomical / mechanistic family of a condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConditionCategory {
    Vitreoretinal,
    Vascular,
    Neuro,
    Inflammatory,
    OpticNerve,
    Optical,
    Systemic,
    Benign,
}

impl ConditionCategory {
    pub const ALL: [ConditionCategory; 8] = [
        ConditionCategory::Vitreoretinal,
        ConditionCategory::Vascular,
        ConditionCategory::Neuro,
        ConditionCategory::Inflammatory,
        ConditionCategory::OpticNerve,
        ConditionCategory::Optical,
        ConditionCategory::Systemic,
        ConditionCategory::Benign,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            ConditionCategory::Vitreoretinal => "vitreoretinal",
            ConditionCategory::Vascular => "vascular",
            ConditionCategory::Neuro => "neuro",
            ConditionCategory::Inflammatory => "inflammatory",
            ConditionCategory::OpticNerve => "optic-nerve",
            ConditionCategory::Optical => "optical",
            ConditionCategory::Systemic => "systemic",
            ConditionCategory::Benign => "benign",
        }
    }

    pub fn label(self) -> &'static str {
        catalogue::<CategoryDef>().get(self.id()).map_or(self.id(), |d| tr(&d.label))
    }

    pub fn color(self) -> &'static str {
        catalogue::<CategoryDef>().get(self.id()).map_or("#888888", |d| d.color.as_str())
    }
}

/// How quickly a real patient with this picture should be examined (teaching convention).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Urgency {
    /// Call emergency services / go to an emergency department now.
    Emergency,
    /// Same-day (within hours) ophthalmology or neurology assessment.
    Urgent,
    /// Within days to about two weeks.
    Soon,
    /// Routine appointment.
    Routine,
    /// Physiological or benign once a serious cause has been excluded.
    Benign,
}

impl Urgency {
    pub const ALL: [Urgency; 5] =
        [Urgency::Emergency, Urgency::Urgent, Urgency::Soon, Urgency::Routine, Urgency::Benign];

    pub const fn id(self) -> &'static str {
        match self {
            Urgency::Emergency => "emergency",
            Urgency::Urgent => "urgent",
            Urgency::Soon => "soon",
            Urgency::Routine => "routine",
            Urgency::Benign => "benign",
        }
    }

    pub fn label(self) -> &'static str {
        catalogue::<UrgencyDef>().get(self.id()).map_or(self.id(), |d| tr(&d.label))
    }

    pub fn color(self) -> &'static str {
        catalogue::<UrgencyDef>().get(self.id()).map_or("#888888", |d| d.color.as_str())
    }
}

/// One step of a disease-evolution timeline (root cause → symptom) for the 2D/3D views.
#[derive(Clone, Copy, Debug)]
pub struct Stage {
    pub t_label: &'static str,
    pub description: &'static str,
    /// Anatomy ids from [`crate::anatomy::STRUCTURE_IDS`] to highlight at this step.
    pub structures: &'static [&'static str],
}

/// A teaching card for one condition.
#[derive(Clone, Copy, Debug)]
pub struct Condition {
    pub id: &'static str,
    pub name: &'static str,
    pub category: ConditionCategory,
    pub urgency: Urgency,
    pub first_principles: &'static str,
    pub phenomenology: &'static str,
    pub time_course: &'static str,
    pub discriminators: &'static [&'static str],
    /// Ids into [`home_tests`].
    pub home_tests: &'static [&'static str],
    pub clinic_tests: &'static [&'static str],
    pub red_flags: &'static [&'static str],
    pub expert_pearls: &'static [&'static str],
    /// Anatomy ids from [`crate::anatomy::STRUCTURE_IDS`].
    pub structures: &'static [&'static str],
    /// Closest `oculum-vision` scenario name (see [`VISION_SCENARIOS`]).
    pub scenario: Option<&'static str>,
    pub evolution: &'static [Stage],
}

/// One possible result of a home test and what it points towards.
#[derive(Clone, Copy, Debug)]
pub struct TestResult {
    pub finding: &'static str,
    pub meaning: &'static str,
    /// Condition ids this result makes more likely.
    pub points_to: &'static [&'static str],
}

/// A safe, simple self-check or partner check. Educational; never a substitute for examination.
#[derive(Clone, Copy, Debug)]
pub struct HomeTest {
    pub id: &'static str,
    pub name: &'static str,
    pub how_to: &'static [&'static str],
    pub what_it_discriminates: &'static str,
    pub interpretation: &'static [TestResult],
    pub safety_note: &'static str,
}

/// One answer option of a history question; `shifts` are qualitative log-likelihood nudges
/// (−3 … +3) applied to condition ids.
#[derive(Clone, Copy, Debug)]
pub struct Answer {
    pub label: &'static str,
    pub shifts: &'static [(&'static str, i8)],
}

/// A structured history question about flashes / transient visual phenomena.
#[derive(Clone, Copy, Debug)]
pub struct CaseQuestion {
    pub id: &'static str,
    pub question: &'static str,
    pub why_it_matters: &'static str,
    pub answers: &'static [Answer],
}

/// One ranked root-cause candidate for the patient case.
#[derive(Clone, Copy, Debug)]
pub struct RankedCause {
    pub rank: u8,
    pub condition_id: &'static str,
    /// Short qualitative label, e.g. "leading for the transient episodes".
    pub standing: &'static str,
    pub reasoning: &'static str,
    pub supports: &'static [&'static str],
    pub against: &'static [&'static str],
    pub best_next_test: &'static str,
}

/// One level of the visual signal chain and where candidate mechanisms inject a false signal.
#[derive(Clone, Copy, Debug)]
pub struct SignalLevel {
    pub level: &'static str,
    pub structures: &'static [&'static str],
    pub normal: &'static str,
    /// Condition ids whose false signal originates at this level.
    pub injected_by: &'static [&'static str],
    pub prediction: &'static str,
}

/// Educational reasoning about the patient case in [`crate::case::dossier`] — not a diagnosis.
#[derive(Clone, Copy, Debug, Default)]
pub struct PatientCaseAnalysis {
    pub title: &'static str,
    pub disclaimer: &'static str,
    pub key_facts: &'static [&'static str],
    pub ranked: &'static [RankedCause],
    pub generation_narrative: &'static str,
    pub signal_chain: &'static [SignalLevel],
    /// Condition id of the top candidate; equals `ranked[0].condition_id`.
    pub top_candidate: &'static str,
    pub top_evolution: &'static [Stage],
    pub next_steps: &'static [&'static str],
}

/// The library's records, built from the `library` pack once per registry version.
struct LibraryTables {
    conditions: Vec<Condition>,
    home_tests: Vec<HomeTest>,
    questions: Vec<CaseQuestion>,
    analysis: PatientCaseAnalysis,
    disclaimer: &'static str,
    emergency_red_flags: &'static [&'static str],
}

fn tables() -> &'static LibraryTables {
    oculum_content::derive(|reg| {
        let s = move |t: &'static Text| reg.text(t);
        let list = move |v: &'static [Text]| texts(reg, v);
        let stages = move |v: &'static [StageDef]| {
            slice(v.iter().map(|st| Stage {
                t_label: s(&st.t_label),
                description: s(&st.description),
                structures: keys(&st.structures),
            }))
        };
        let conditions = catalogue::<ConditionDef>()
            .iter()
            .map(|c| Condition {
                id: &c.key,
                name: s(&c.name),
                category: c.category,
                urgency: c.urgency,
                first_principles: s(&c.first_principles),
                phenomenology: s(&c.phenomenology),
                time_course: s(&c.time_course),
                discriminators: list(&c.discriminators),
                home_tests: keys(&c.home_tests),
                clinic_tests: list(&c.clinic_tests),
                red_flags: list(&c.red_flags),
                expert_pearls: list(&c.expert_pearls),
                structures: keys(&c.structures),
                scenario: c.scenario.as_deref(),
                evolution: stages(&c.evolution),
            })
            .collect();
        let home_tests = catalogue::<HomeTestDef>()
            .iter()
            .map(|t| HomeTest {
                id: &t.key,
                name: s(&t.name),
                how_to: list(&t.how_to),
                what_it_discriminates: s(&t.what_it_discriminates),
                interpretation: slice(t.interpretation.iter().map(|r| TestResult {
                    finding: s(&r.finding),
                    meaning: s(&r.meaning),
                    points_to: keys(&r.points_to),
                })),
                safety_note: s(&t.safety_note),
            })
            .collect();
        let questions = catalogue::<QuestionDef>()
            .iter()
            .map(|q| CaseQuestion {
                id: &q.key,
                question: s(&q.question),
                why_it_matters: s(&q.why_it_matters),
                answers: slice(q.answers.iter().map(|a| Answer {
                    label: s(&a.label),
                    shifts: slice(a.shifts.iter().map(|(c, w)| (c.as_str(), *w))),
                })),
            })
            .collect();
        let analysis =
            catalogue::<AnalysisDef>().get("patient").map_or_else(PatientCaseAnalysis::default, |a| {
                PatientCaseAnalysis {
                    title: s(&a.title),
                    disclaimer: s(&a.disclaimer),
                    key_facts: list(&a.key_facts),
                    ranked: slice(a.ranked.iter().map(|r| RankedCause {
                        rank: r.rank,
                        condition_id: &r.condition_id,
                        standing: s(&r.standing),
                        reasoning: s(&r.reasoning),
                        supports: list(&r.supports),
                        against: list(&r.against),
                        best_next_test: s(&r.best_next_test),
                    })),
                    generation_narrative: s(&a.generation_narrative),
                    signal_chain: slice(a.signal_chain.iter().map(|l| SignalLevel {
                        level: s(&l.level),
                        structures: keys(&l.structures),
                        normal: s(&l.normal),
                        injected_by: keys(&l.injected_by),
                        prediction: s(&l.prediction),
                    })),
                    top_candidate: &a.top_candidate,
                    top_evolution: stages(&a.top_evolution),
                    next_steps: list(&a.next_steps),
                }
            });
        let notice = catalogue::<NoticeDef>().get("home-tests");
        LibraryTables {
            conditions,
            home_tests,
            questions,
            analysis,
            disclaimer: notice.map_or("", |n| s(&n.disclaimer)),
            emergency_red_flags: notice.map(|n| list(&n.emergency_red_flags)).unwrap_or_default(),
        }
    })
}

/// Every condition, in library order.
pub fn conditions() -> &'static [Condition] {
    &tables().conditions
}

/// Every home test, in library order.
pub fn home_tests() -> &'static [HomeTest] {
    &tables().home_tests
}

/// Every history question, in library order.
pub fn case_questions() -> &'static [CaseQuestion] {
    &tables().questions
}

/// The reasoning about the patient case (empty if the pack has none).
pub fn patient_case_analysis() -> &'static PatientCaseAnalysis {
    &tables().analysis
}

/// Shown with every home test.
pub fn home_test_disclaimer() -> &'static str {
    tables().disclaimer
}

/// Symptoms that require emergency care (call emergency services or go to an emergency department).
pub fn emergency_red_flags() -> &'static [&'static str] {
    tables().emergency_red_flags
}

/// Look up a condition by id.
pub fn condition(id: &str) -> Option<&'static Condition> {
    conditions().iter().find(|c| c.id == id)
}

/// Look up a home test by id.
pub fn home_test(id: &str) -> Option<&'static HomeTest> {
    home_tests().iter().find(|t| t.id == id)
}

/// Look up a history question by id.
pub fn case_question(id: &str) -> Option<&'static CaseQuestion> {
    case_questions().iter().find(|q| q.id == id)
}

/// All conditions in one category, in library order.
pub fn conditions_in_category(category: ConditionCategory) -> Vec<&'static Condition> {
    conditions().iter().filter(|c| c.category == category).collect()
}

/// Sum the qualitative weight shifts of the chosen answers.
///
/// `answers` holds `(question_id, answer_index)` pairs; unknown questions or out-of-range
/// indices are ignored. Returns every condition touched by at least one chosen answer with its
/// summed score, sorted by score (descending) then id. Scores are teaching nudges, not
/// probabilities.
pub fn score_answers(answers: &[(&str, usize)]) -> Vec<(&'static str, i32)> {
    let mut totals: BTreeMap<&'static str, i32> = BTreeMap::new();
    for &(qid, idx) in answers {
        let Some(answer) = case_question(qid).and_then(|q| q.answers.get(idx)) else {
            continue;
        };
        for &(cid, w) in answer.shifts {
            *totals.entry(cid).or_insert(0) += i32::from(w);
        }
    }
    let mut out: Vec<(&'static str, i32)> = totals.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anatomy::STRUCTURE_IDS;
    use std::collections::BTreeSet;

    #[test]
    fn shipped_library_sections_and_order() {
        use crate::content::check_section;
        let errors = oculum_content::Registry::embedded().check();
        assert!(errors.is_empty(), "{errors:?}");
        check_section::<CategoryDef>(&ConditionCategory::ALL.map(ConditionCategory::id));
        check_section::<UrgencyDef>(&Urgency::ALL.map(Urgency::id));
        check_section::<AnalysisDef>(&["patient"]);
        check_section::<NoticeDef>(&["home-tests"]);
        for cat in ConditionCategory::ALL {
            assert!(!cat.label().is_empty() && cat.color().starts_with('#'));
        }
        for urgency in Urgency::ALL {
            assert!(!urgency.label().is_empty() && urgency.color().starts_with('#'));
        }
        let conditions = oculum_content::catalogue::<ConditionDef>();
        let tests = oculum_content::catalogue::<HomeTestDef>();
        let questions = oculum_content::catalogue::<QuestionDef>();
        for errors in [conditions.errors(), tests.errors(), questions.errors()] {
            assert!(errors.is_empty(), "{errors:?}");
        }
        assert_eq!((conditions.len(), tests.len(), questions.len()), (60, 17, 29));
        assert_eq!(conditions.position("posterior-vitreous-detachment"), Some(0));
        assert_eq!(tests.position("cover-each-eye"), Some(0));
        assert_eq!(questions.position("q-cover-test"), Some(0));
    }

    fn anatomy_ok(ids: &[&str], ctx: &str) {
        for s in ids {
            assert!(
                STRUCTURE_IDS.contains(s) && crate::structure(s).is_some(),
                "{ctx}: unknown anatomy id {s}"
            );
        }
    }

    #[test]
    fn ids_are_unique_and_kebab_case() {
        let mut seen = BTreeSet::new();
        for c in conditions() {
            assert!(seen.insert(c.id), "duplicate condition id {}", c.id);
            assert!(
                c.id.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-'),
                "condition id not kebab-case: {}",
                c.id
            );
        }
        let mut seen = BTreeSet::new();
        for t in home_tests() {
            assert!(seen.insert(t.id), "duplicate home test id {}", t.id);
        }
        let mut seen = BTreeSet::new();
        for q in case_questions() {
            assert!(seen.insert(q.id), "duplicate question id {}", q.id);
        }
    }

    #[test]
    fn library_sizes_meet_the_brief() {
        assert!(conditions().len() >= 40, "only {} conditions", conditions().len());
        assert!((12..=18).contains(&home_tests().len()));
        assert!((20..=30).contains(&case_questions().len()));
        for cat in ConditionCategory::ALL {
            assert!(!conditions_in_category(cat).is_empty(), "empty category {}", cat.id());
        }
        for need in [
            "posterior-vitreous-detachment",
            "retinal-tear",
            "rhegmatogenous-retinal-detachment",
            "vitreous-haemorrhage",
            "migraine-aura-typical",
            "retinal-migraine",
            "persistent-aura-without-infarction",
            "visual-snow-syndrome",
            "occipital-tia",
            "occipital-stroke",
            "occipital-epilepsy",
            "amaurosis-fugax",
            "central-retinal-artery-occlusion",
            "branch-retinal-artery-occlusion",
            "retinal-vein-occlusion",
            "giant-cell-arteritis",
            "retinal-vasospasm",
            "susac-syndrome",
            "azoor",
            "mewds",
            "acute-macular-neuroretinopathy",
            "central-serous-chorioretinopathy",
            "optic-neuritis",
            "papilloedema-iih",
            "naion",
            "acute-angle-closure",
            "uveitis",
            "endophthalmitis",
            "autoimmune-retinopathy",
            "retinitis-pigmentosa",
            "charles-bonnet-syndrome",
            "digoxin-toxicity",
            "pde5-inhibitor-effects",
            "hydroxychloroquine-retinopathy",
            "pressure-phosphenes",
            "moore-lightning-streaks",
            "entoptic-phenomena",
            "photostress-afterimage",
            "dry-amd",
            "wet-amd",
            "poag",
            "diabetic-retinopathy",
            "keratoconus",
            "dry-eye",
            "hypoglycaemia",
            "orthostatic-hypotension",
        ] {
            assert!(condition(need).is_some(), "missing required condition {need}");
        }
    }

    #[test]
    fn every_condition_is_complete_and_cross_references_resolve() {
        for c in conditions() {
            assert!(!c.name.is_empty() && c.first_principles.len() > 80, "{}", c.id);
            assert!(!c.phenomenology.is_empty() && !c.time_course.is_empty(), "{}", c.id);
            assert!(!c.discriminators.is_empty(), "{} lacks discriminators", c.id);
            assert!(!c.clinic_tests.is_empty(), "{} lacks clinic tests", c.id);
            assert!(!c.red_flags.is_empty(), "{} lacks red flags", c.id);
            assert!(c.expert_pearls.len() >= 2, "{} needs ≥2 pearls", c.id);
            assert!(!c.home_tests.is_empty(), "{} needs ≥1 home test", c.id);
            assert!(c.evolution.len() >= 2, "{} needs ≥2 evolution stages", c.id);
            assert!(!c.structures.is_empty(), "{} lacks structures", c.id);
            for t in c.home_tests {
                assert!(home_test(t).is_some(), "{}: unknown home test {t}", c.id);
            }
            anatomy_ok(c.structures, c.id);
            for st in c.evolution {
                assert!(!st.t_label.is_empty() && !st.description.is_empty(), "{}", c.id);
                anatomy_ok(st.structures, c.id);
            }
            if let Some(s) = c.scenario {
                assert!(VISION_SCENARIOS.contains(&s), "{}: unknown scenario {s}", c.id);
            }
        }
    }

    #[test]
    fn home_tests_are_complete_and_point_to_real_conditions() {
        assert!(home_test_disclaimer().contains("educational"));
        assert!(emergency_red_flags().len() >= 5);
        for t in home_tests() {
            assert!(t.how_to.len() >= 2, "{}: needs numbered steps", t.id);
            assert!(!t.what_it_discriminates.is_empty() && !t.safety_note.is_empty(), "{}", t.id);
            assert!(t.interpretation.len() >= 2, "{}: needs normal + abnormal results", t.id);
            for r in t.interpretation {
                for cid in r.points_to {
                    assert!(condition(cid).is_some(), "{}: unknown condition {cid}", t.id);
                }
            }
            assert!(
                conditions().iter().any(|c| c.home_tests.contains(&t.id)),
                "home test {} is never used by a condition",
                t.id
            );
        }
    }

    #[test]
    fn questions_reference_real_conditions_with_bounded_weights() {
        for q in case_questions() {
            assert!(q.answers.len() >= 2, "{}", q.id);
            assert!(!q.why_it_matters.is_empty(), "{}", q.id);
            for a in q.answers {
                for &(cid, w) in a.shifts {
                    assert!(condition(cid).is_some(), "{}: unknown condition {cid}", q.id);
                    assert!((-3..=3).contains(&w), "{}: weight {w} out of range", q.id);
                }
            }
        }
    }

    #[test]
    fn score_answers_sums_and_sorts() {
        // Monocular + brief arcs + new floaters should put the vitreoretinal family on top.
        let monocular = case_question("q-cover-test")
            .unwrap()
            .answers
            .iter()
            .position(|a| a.label.starts_with("Only one eye"))
            .unwrap();
        let brief = case_question("q-duration")
            .unwrap()
            .answers
            .iter()
            .position(|a| a.label.starts_with("Under a second"))
            .unwrap();
        let floaters = case_question("q-floaters")
            .unwrap()
            .answers
            .iter()
            .position(|a| a.label.starts_with("Yes"))
            .unwrap();
        let scores = score_answers(&[
            ("q-cover-test", monocular),
            ("q-duration", brief),
            ("q-floaters", floaters),
            ("does-not-exist", 0),
            ("q-duration", 999),
        ]);
        assert!(!scores.is_empty());
        for w in scores.windows(2) {
            assert!(w[0].1 >= w[1].1, "not sorted: {:?}", scores);
        }
        let top: Vec<&str> = scores.iter().take(3).map(|s| s.0).collect();
        assert!(
            top.iter().any(|id| matches!(
                *id,
                "posterior-vitreous-detachment" | "retinal-tear" | "rhegmatogenous-retinal-detachment"
            )),
            "unexpected top: {top:?}"
        );
        let mig = scores.iter().find(|s| s.0 == "migraine-aura-typical").map(|s| s.1);
        assert!(mig.unwrap_or(0) < 0, "monocular brief flashes should argue against cortical aura");
        assert!(score_answers(&[]).is_empty());
    }

    #[test]
    fn patient_analysis_is_consistent() {
        let a = patient_case_analysis();
        assert!(a.disclaimer.to_lowercase().contains("not a diagnosis"));
        assert!(a.ranked.len() >= 3);
        assert_eq!(a.top_candidate, a.ranked[0].condition_id);
        for (i, r) in a.ranked.iter().enumerate() {
            assert_eq!(usize::from(r.rank), i + 1);
            assert!(condition(r.condition_id).is_some(), "unknown ranked id {}", r.condition_id);
            assert!(!r.supports.is_empty() && !r.against.is_empty(), "{}", r.condition_id);
            assert!(!r.best_next_test.is_empty());
        }
        assert!(a.signal_chain.len() >= 5);
        for lvl in a.signal_chain {
            anatomy_ok(lvl.structures, lvl.level);
            for cid in lvl.injected_by {
                assert!(condition(cid).is_some(), "signal chain: unknown condition {cid}");
            }
        }
        assert!(a.top_evolution.len() >= 4);
        for st in a.top_evolution {
            anatomy_ok(st.structures, st.t_label);
        }
        assert!(a.generation_narrative.contains("V1"));
    }

    #[test]
    fn expert_review_corrections_are_encoded() {
        // Crescendo TMVL: "several times a day" must raise embolic amaurosis fugax, not only spasm.
        let q = case_question("q-frequency").unwrap();
        let several = q.answers.iter().find(|a| a.label.starts_with("Several times")).unwrap();
        assert!(several.shifts.iter().any(|&(c, w)| c == "amaurosis-fugax" && w > 0));
        // Eyes closed only excludes optics: neutral for retinal and cortical mechanisms.
        let q = case_question("q-eyes-closed").unwrap();
        assert!(q.why_it_matters.contains("Negative phenomena"));
        let yes = &q.answers[0];
        for id in ["migraine-aura-typical", "retinal-vasospasm"] {
            assert!(yes.shifts.iter().all(|&(c, w)| c != id || w == 0), "{id} must be 0");
        }
        // VZV vasculopathy exists and outranks acute retinal necrosis in the case analysis.
        assert!(condition("vzv-vasculopathy").is_some());
        let rank_of =
            |id: &str| patient_case_analysis().ranked.iter().find(|r| r.condition_id == id).map(|r| r.rank);
        assert!(rank_of("vzv-vasculopathy").unwrap() < rank_of("acute-retinal-necrosis").unwrap());
        for id in ["antiphospholipid-syndrome", "melas", "carotid-low-flow", "big-blind-spot-syndrome"] {
            assert!(rank_of(id).is_some(), "{id} should be discussed in the analysis");
        }
        // First next step is the urgent TMVL / stroke-equivalent work-up, independent of ranking.
        let first = patient_case_analysis().next_steps[0];
        for needle in [
            "arch-to-vertex",
            "dissection",
            "rhythm",
            "bubble",
            "lupus anticoagulant",
            "anti-β2GPI",
            "12 weeks",
            "homocysteine",
            "syphilis",
        ] {
            assert!(first.contains(needle), "first next step lacks {needle}");
        }
        // Canonical half-field fact.
        assert!(
            patient_case_analysis()
                .key_facts
                .iter()
                .any(|f| f.contains("duration and degree of recovery are unknown"))
        );
        assert!(
            !include_str!("../../../apps/web/packs/library/text/en.json")
                .contains("Full recovery is implied")
        );
        // A normal photostress result must not point to optic neuritis.
        let ps = home_test("photostress-recovery").unwrap();
        assert!(ps.interpretation[0].points_to.is_empty());
        // Monocular cover-test result includes optic-nerve causes.
        let cover = home_test("cover-each-eye").unwrap();
        assert!(cover.interpretation[0].points_to.contains(&"optic-neuritis"));
        assert!(cover.interpretation[0].points_to.contains(&"papilloedema-iih"));
    }

    #[test]
    fn privacy_no_personal_name_in_library_sources() {
        // Build the needle at runtime so this test file does not itself contain it.
        let needle: String = ['V', 'i', 'c', 't', 'o', 'r'].iter().collect();
        let sources = [
            include_str!("../../../apps/web/packs/library/pack.json"),
            include_str!("../../../apps/web/packs/library/text/en.json"),
        ];
        for src in sources {
            assert!(!src.contains(needle.as_str()), "personal name found in library source");
            assert!(!src.to_lowercase().contains(&needle.to_lowercase()), "personal name found");
        }
    }
}
