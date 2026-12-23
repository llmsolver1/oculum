//! Short anatomy rounds. The same catalogue meshes drive the tour, recognition
//! choices, pointer grading and the explanation following each answer.
use super::*;
mod curriculum;
mod storage;
use curriculum::{Section, path, units};
use std::collections::BTreeMap;

struct Card {
    key: String,
    name: &'static str,
    cue: &'static str,
    fact: &'static str,
}

type Ledger = BTreeMap<String, Progress>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Discover,
    Name,
    Point,
}
use Stage::*;

impl Stage {
    fn label(self) -> &'static str {
        match self {
            Discover => prompt("discover"),
            Name => prompt("name"),
            Point => prompt("point"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Task {
    lesson: usize,
    index: usize,
    stage: Stage,
}

impl Task {
    fn card(self) -> &'static Card {
        &path()[self.lesson].cards[self.index]
    }

    fn mesh(self) -> usize {
        path()[self.lesson].ids[self.index]
    }
}

// Store individual successes, so revisiting a round never awards duplicate
// credit. A later miss queues that specific skill for another attempt.
#[derive(serde::Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
struct Progress {
    seen: bool,
    named: bool,
    located: bool,
    retry_name: bool,
    retry_point: bool,
}

impl Progress {
    fn record(&mut self, stage: Stage, correct: bool) {
        match stage {
            Discover => self.seen = true,
            Name => {
                self.named |= correct;
                self.retry_name = !correct;
            }
            Point => {
                self.located |= correct;
                self.retry_point = !correct;
            }
        }
    }
    fn done(self, stage: Stage) -> bool {
        match stage {
            Discover => self.seen,
            Name => self.named,
            Point => self.located,
        }
    }
}

#[derive(Default)]
enum Page {
    #[default]
    Map,
    Preview,
    Round,
    Summary,
}

enum Answer {
    Correct,
    Miss(usize),
    Revealed,
}

pub(super) struct Learning {
    page: Page,
    lesson: usize,
    progress: Ledger,
    tasks: Vec<Task>,
    cursor: usize,
    answer: Option<Answer>,
    hint: bool,
    missed: Vec<Task>,
    // A mixed round draws from multiple lessons and has no next stage.
    course: Option<Stage>,
    seed: u32,
    search: TextEdit,
    results_page: usize,
    practice: bool,
    timed: bool,
    split: Option<f64>,
    elapsed: f64,
}

impl Default for Learning {
    fn default() -> Self {
        Self {
            page: Page::Map,
            lesson: 0,
            progress: storage::load(),
            tasks: Vec::new(),
            cursor: 0,
            answer: None,
            hint: false,
            missed: Vec::new(),
            course: None,
            seed: 0x3271_ae19,
            search: TextEdit::new(""),
            results_page: 0,
            practice: false,
            timed: false,
            split: None,
            elapsed: 0.,
        }
    }
}

impl Learning {
    fn record(&mut self, task: Task, correct: bool) {
        self.progress
            .entry(task.card().key.clone())
            .or_default()
            .record(task.stage, correct);
        #[cfg(target_arch = "wasm32")]
        storage::save(&self.progress);
    }

    fn count(&self, lesson: usize, stage: Stage) -> usize {
        path()[lesson]
            .cards
            .iter()
            .filter_map(|card| self.progress.get(&card.key))
            .filter(|p| p.done(stage))
            .count()
    }

    fn review(&self) -> Vec<Task> {
        let mut tasks = Vec::new();
        for (lesson, topic) in path().iter().enumerate() {
            for (index, card) in topic.cards.iter().enumerate() {
                let Some(p) = self.progress.get(&card.key) else {
                    continue;
                };
                for (stage, retry) in [(Name, p.retry_name), (Point, p.retry_point)] {
                    if retry {
                        tasks.push(Task {
                            lesson,
                            index,
                            stage,
                        });
                    }
                }
            }
        }
        tasks
    }
}

pub(super) fn open(s: &mut AppState) {
    s.dissect = false;
    let b = &mut s.body;
    b.other = false;
    b.library.active = false;
    b.resources = false;
    b.listing = false;
    b.plane = 0;
    b.orbit = false;
    b.bone_opacity = 1.;
    b.restore();
    b.question = Some(0);
    b.phone = phone::Sheet::Quiz;
    b.learning.page = Page::Map;
}

fn close(s: &mut AppState) {
    let b = &mut s.body;
    b.question = None;
    b.phone = phone::Sheet::None;
    b.restore();
}

fn frame(b: &mut Body, task: Task, solo: bool, highlight: bool) {
    let lesson = &path()[task.lesson];
    b.system = lesson.system;
    b.mask = SYSTEMS[lesson.system].1;
    b.plane = 0;
    b.hidden.clear();
    b.region(0);
    let ids = if solo {
        vec![task.mesh()]
    } else {
        lesson.ids.clone()
    };
    // A lesson on organs of one sex brings that body with it.
    if let Some(sex) = ids.iter().find_map(|&i| catalog().parts[i].sex) {
        b.variant = sex.index();
    }
    b.isolate(ids);
    b.selected = highlight.then(|| task.mesh());
    b.phone = phone::Sheet::Quiz;
}

fn preview(b: &mut Body, lesson: usize) {
    b.learning.lesson = lesson;
    b.learning.page = Page::Preview;
    frame(
        b,
        Task {
            lesson,
            index: 0,
            stage: Discover,
        },
        false,
        false,
    );
}

fn show(b: &mut Body) {
    let l = &mut b.learning;
    l.answer = None;
    l.hint = false;
    let Some(&task) = l.tasks.get(l.cursor) else {
        l.page = Page::Summary;
        return;
    };
    if task.stage == Discover {
        l.record(task, true);
    }
    l.split = l.timed.then(now);
    frame(b, task, false, task.stage != Point);
}

fn start(b: &mut Body, mut tasks: Vec<Task>, course: Option<Stage>) {
    let l = &mut b.learning;
    if course != Some(Discover) {
        // Vary order on each replay without a platform-specific RNG.
        l.seed ^= (b.last_frame * 1000.) as u32;
        for i in (1..tasks.len()).rev() {
            l.seed = l.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            tasks.swap(i, (l.seed >> 8) as usize % (i + 1));
        }
    }
    l.course = course;
    l.timed = false;
    l.elapsed = 0.;
    l.split = None;
    l.tasks = tasks;
    l.cursor = 0;
    l.missed.clear();
    l.page = Page::Round;
    show(b);
}

fn stage(b: &mut Body, stage: Stage) {
    let lesson = b.learning.lesson;
    let tasks = (0..path()[lesson].cards.len())
        .map(|index| Task {
            lesson,
            index,
            stage,
        })
        .collect();
    start(b, tasks, Some(stage));
}

fn grade(b: &mut Body, choice: Option<usize>) {
    let l = &mut b.learning;
    if !matches!(l.page, Page::Round) || l.answer.is_some() {
        return;
    }
    let task = l.tasks[l.cursor];
    if let Some(started) = l.split.take() {
        l.elapsed += (now() - started).max(0.);
    }
    let correct = choice == Some(task.index);
    l.answer = Some(match choice {
        Some(_) if correct => Answer::Correct,
        Some(index) => Answer::Miss(index),
        None => Answer::Revealed,
    });
    if !correct {
        l.missed.push(task);
    }
    l.record(task, correct);
    if b.only
        .as_ref()
        .is_some_and(|ids| !ids.contains(&task.mesh()))
    {
        frame(b, task, true, true);
    } else {
        b.selected = Some(task.mesh());
        b.phone = phone::Sheet::Quiz;
    }
}

pub(super) fn pick(b: &mut Body, id: usize) {
    let l = &b.learning;
    if !matches!(l.page, Page::Round) || l.answer.is_some() {
        return;
    }
    let task = l.tasks[l.cursor];
    // Ignore stale picks from the previous GPU frame or unrelated scenes.
    let Some(index) = path()[task.lesson].ids.iter().position(|&mesh| mesh == id) else {
        return;
    };
    match task.stage {
        Point => grade(b, Some(index)),
        Discover => {
            b.learning.cursor = index;
            show(b);
        }
        Name => {}
    }
}

fn action(label: impl Into<String>, primary: bool, f: impl Fn(&mut AppState) + 'static) -> El {
    let label = label.into();
    col()
        .role("button")
        .focusable(true)
        .label(label.clone())
        .w_full()
        .min_h(42.)
        .padding(10.)
        .radius(10.)
        .fill(if primary { GOLD_BG } else { CARD })
        .border(1., if primary { GOLD } else { BORDER })
        .hover_fill(CARD_HI)
        .child(para(label, 11.5, if primary { ACCENT_INK } else { TEXT }))
        .on_press(f)
}

fn controls() -> El {
    row().w_full().flex_wrap().center_y().gap(6.)
}

// Measure only the answer intervals. Feedback and review can take as long as
// the learner needs, and a background animation loop isn't needed for timing.
fn now() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() / 1000.
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: OnceLock<std::time::Instant> = OnceLock::new();
        START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_secs_f64()
    }
}

fn filtered(l: &Learning) -> Vec<usize> {
    let query = l.search.text.trim().to_lowercase();
    let topics = path();
    let Some(current) = topics.get(l.lesson) else {
        return vec![];
    };
    topics
        .iter()
        .enumerate()
        .filter(|(_, topic)| {
            if query.is_empty() {
                topic.unit == current.unit
            } else {
                query
                    .split_whitespace()
                    .all(|word| topic.search.contains(word))
            }
        })
        .map(|(i, _)| i)
        .collect()
}

fn practice(b: &mut Body, mode: Option<Stage>, timed: bool) {
    let mut tasks = Vec::new();
    let mut seed = b.learning.seed ^ (b.last_frame * 1000.) as u32;
    for lesson in filtered(&b.learning) {
        let n = path()[lesson].cards.len();
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let pick = (seed >> 8) as usize % n;
        // Unit tests sample one structure per lesson. Free practice draws
        // without replacement from the entire selected pool.
        for index in 0..n {
            if mode.is_none() && index != pick {
                continue;
            }
            let stage = mode.unwrap_or(if tasks.len() % 2 == 0 { Name } else { Point });
            tasks.push(Task {
                lesson,
                index,
                stage,
            });
        }
    }
    if tasks.is_empty() {
        return;
    }
    start(b, tasks, None);
    if mode.is_some() {
        b.learning.tasks.truncate(10);
    }
    if timed {
        b.learning.timed = true;
        b.learning.split = Some(now());
    }
}

fn map(l: &Learning, mut ui: El) -> El {
    // Keep unavailable cards in storage, but count only the current curriculum.
    let cards = path().iter().flat_map(|t| &t.cards);
    let total = cards.clone().count();
    let active = cards.filter_map(|card| l.progress.get(&card.key));
    let mastered = active.clone().filter(|p| p.named && p.located).count();
    let seen = active.filter(|p| p.seen).count();
    let review = l.review().len();
    ui = ui.child(section_title(prompt("path"))).child(lead(message(
        "progress",
        &[&units().count(), &path().len(), &seen, &mastered, &total],
    )));
    if review > 0 {
        ui = ui.child(action(message("review", &[&review]), true, |s| {
            let tasks = s.body.learning.review();
            start(&mut s.body, tasks, None);
        }));
    }
    ui = ui
        .child(
            controls()
                .child(
                    chip(prompt("lessons"), !l.practice, |s| {
                        s.body.learning.practice = false
                    })
                    .h(38.),
                )
                .child(
                    chip(prompt("free-practice"), l.practice, |s| {
                        s.body.learning.practice = true
                    })
                    .h(38.),
                ),
        )
        .child(
            text_input(&l.search, style(11.5, 450.))
                .key("learning-search")
                .label(prompt("search"))
                .placeholder(prompt("search-placeholder"), MUTED)
                .single_line()
                .w_full()
                .h(42.)
                .padding(10.)
                .radius(10.)
                .fill(INSET)
                .border(1., BORDER)
                .color(TEXT)
                .on_edit(|s: &mut AppState| {
                    s.body.learning.results_page = 0;
                    &mut s.body.learning.search
                }),
        );
    let topics = path();
    let current = &topics[l.lesson];
    let matches = filtered(l);
    let search = !l.search.text.trim().is_empty();
    if search {
        ui = ui.child(
            controls()
                .child(lead(message("matches", &[&matches.len()])))
                .child(chip(prompt("clear"), false, |s| {
                    s.body.learning.search = TextEdit::new("");
                    s.body.learning.results_page = 0;
                })),
        );
        if matches.is_empty() {
            return ui.child(note(prompt("no-results"), MUTED));
        }
    } else {
        let mut sections = controls();
        let mut groups = controls();
        for &Section {
            title: name,
            first,
            last,
        } in curriculum::sections()
        {
            let active = (first..=last).contains(&current.unit);
            sections = sections.child(
                chip(name, active, move |s| {
                    if let Some((i, _)) = units().find(|(_, u)| (first..=last).contains(&u.unit)) {
                        s.body.learning.lesson = i;
                    }
                })
                .h(38.),
            );
            if active {
                for (i, unit) in units().filter(|(_, u)| (first..=last).contains(&u.unit)) {
                    groups = groups.child(
                        chip(
                            format!("{:02}", unit.unit),
                            unit.unit == current.unit,
                            move |s| {
                                s.body.learning.lesson = i;
                            },
                        )
                        .label(unit.group)
                        .h(40.),
                    );
                }
            }
        }
        ui = ui
            .child(sections)
            .child(rule_line())
            .child(groups)
            .child(para(
                message(
                    "unit",
                    &[&format_args!("{:02}", current.unit), &current.group],
                ),
                13.,
                ACCENT_INK,
            ));
    }
    let pool: usize = matches.iter().map(|&i| topics[i].cards.len()).sum();
    let done: usize = matches
        .iter()
        .map(|&i| l.count(i, Name) + l.count(i, Point))
        .sum();
    ui = ui.child(note(message("marks", &[&pool, &done, &(pool * 2)]), MUTED));
    if l.practice {
        ui = ui.child(lead(message("draw", &[&pool.min(10)])));
        for timed in [false, true] {
            if timed {
                ui = ui
                    .child(eyebrow(prompt("time-trial")))
                    .child(note(prompt("trial-rules"), MUTED));
            }
            let mut options = controls();
            for mode in [Name, Point] {
                options = options.child(
                    chip(mode.label(), timed, move |s| {
                        practice(&mut s.body, Some(mode), timed)
                    })
                    .h(42.),
                );
            }
            ui = ui.child(options);
        }
        return ui;
    }
    if !search {
        ui = ui.child(action(
            message("unit-test", &[&matches.len()]),
            false,
            |s| practice(&mut s.body, None, false),
        ));
    }
    const PER_PAGE: usize = 10;
    let page = if search {
        l.results_page.min((matches.len() - 1) / PER_PAGE)
    } else {
        0
    };
    let limit = if search { PER_PAGE } else { matches.len() };
    let mut previous = 0;
    for &i in matches.iter().skip(page * PER_PAGE).take(limit) {
        let lesson = &topics[i];
        if search && previous != lesson.unit {
            previous = lesson.unit;
            ui = ui.child(note(
                message("unit-heading", &[&previous, &lesson.group]),
                GOLD,
            ));
        }
        let done = l.count(i, Name) + l.count(i, Point);
        ui = ui.child(action(
            format!(
                "{:02}   {}  ·  {done}/{}",
                i + 1,
                lesson.title,
                lesson.cards.len() * 2
            ),
            i == l.lesson,
            move |s| preview(&mut s.body, i),
        ));
    }
    if search && matches.len() > PER_PAGE {
        let mut nav = controls();
        if page > 0 {
            nav = nav.child(chip(prompt("previous"), false, move |s| {
                s.body.learning.results_page = page - 1
            }));
        }
        if (page + 1) * PER_PAGE < matches.len() {
            nav = nav.child(chip(prompt("more"), true, move |s| {
                s.body.learning.results_page = page + 1
            }));
        }
        return ui.child(nav);
    }
    if search {
        return ui;
    }
    ui.child(action(prompt("mixed-test"), false, |s| {
        let mut seed = s.body.learning.seed ^ (s.body.last_frame * 1000.) as u32;
        let mut draw = |count: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as usize % count
        };
        let tasks = (0..SYSTEMS.len())
            .filter_map(|system| {
                let lessons: Vec<usize> = topics
                    .iter()
                    .enumerate()
                    .filter(|(_, lesson)| lesson.system == system)
                    .map(|(i, _)| i)
                    .collect();
                if lessons.is_empty() {
                    return None;
                }
                let lesson = lessons[draw(lessons.len())];
                Some(Task {
                    lesson,
                    index: draw(topics[lesson].cards.len()),
                    stage: if system % 2 == 0 { Name } else { Point },
                })
            })
            .collect();
        start(&mut s.body, tasks, None);
    }))
}

fn preview_view(l: &Learning, mut ui: El) -> El {
    let lesson = &path()[l.lesson];
    ui = ui
        .child(para(lesson.title, 15., TEXT))
        .child(lead(
            lesson
                .cards
                .iter()
                .map(|card| card.name)
                .collect::<Vec<_>>()
                .join("  ·  "),
        ))
        .child(note(prompt("preview"), MUTED));
    for mode in [Discover, Name, Point] {
        ui = ui.child(action(
            format!(
                "{}    {}/{}",
                mode.label(),
                l.count(l.lesson, mode),
                lesson.cards.len()
            ),
            mode == Discover,
            move |s| stage(&mut s.body, mode),
        ));
    }
    ui
}

fn next(b: &mut Body) {
    b.learning.cursor += 1;
    show(b);
}

fn round(b: &Body, mut ui: El) -> El {
    let l = &b.learning;
    let task = l.tasks[l.cursor];
    let Card {
        name, cue, fact, ..
    } = *task.card();
    let lesson = &path()[task.lesson];
    let last = l.cursor + 1 == l.tasks.len();
    ui = ui.child(note(
        format!(
            "{}   ·   {}   {}/{}",
            lesson.title,
            task.stage.label(),
            l.cursor + 1,
            l.tasks.len()
        ),
        MUTED,
    ));
    if l.timed {
        let score = l.elapsed + 3. * l.missed.len() as f64;
        ui = ui.child(eyebrow(if l.answer.is_some() {
            message("paused", &[&format_args!("{score:.1}")])
        } else {
            message("last-split", &[&format_args!("{score:.1}")])
        }));
    }
    if let Some(answer) = &l.answer {
        ui = ui.child(match answer {
            Answer::Correct => para(prompt("correct"), 13., GREEN),
            Answer::Miss(index) => {
                let Card {
                    name: wrong,
                    cue: clue,
                    ..
                } = lesson.cards[*index];
                para(message("wrong", &[&wrong, &clue]), 11.5, WARN)
            }
            Answer::Revealed => para(prompt("revealed"), 11.5, GOLD),
        });
    }
    if task.stage == Discover || l.answer.is_some() {
        let solo = b.only.as_ref().is_some_and(|ids| ids.len() == 1);
        ui = ui
            .child(para(name, 14., ACCENT_INK))
            .child(lead(if cue.ends_with('.') {
                cue.to_string()
            } else {
                message("look-for", &[&cue])
            }))
            .child(lead(fact));
        let mut buttons = controls();
        if task.stage == Discover && l.cursor > 0 {
            buttons = buttons.child(
                chip(prompt("back"), false, |s| {
                    s.body.learning.cursor -= 1;
                    show(&mut s.body);
                })
                .h(40.),
            );
        }
        return ui
            .child(
                buttons
                    .child(
                        chip(
                            if solo {
                                prompt("group")
                            } else {
                                prompt("isolate")
                            },
                            false,
                            move |s| frame(&mut s.body, task, !solo, true),
                        )
                        .h(40.),
                    )
                    .child(
                        chip(
                            if last {
                                prompt("finish")
                            } else {
                                prompt("next")
                            },
                            true,
                            |s| next(&mut s.body),
                        )
                        .h(40.),
                    ),
            )
            .child(note(prompt("rotate"), MUTED));
    }
    if task.stage == Point {
        ui = ui.child(para(message("find", &[&name]), 14., TEXT));
        // All four/five real meshes stay eligible when a capsule, nerve or
        // deeper surface is hidden. Order doesn't depend on the correct answer.
        let solo = b.only.as_deref().and_then(|ids| match ids {
            [id] => lesson.ids.iter().position(|mesh| mesh == id),
            _ => None,
        });
        if let Some(index) = solo {
            let id = lesson.ids[index];
            ui = ui
                .child(lead(message("shape", &[&(index + 1), &lesson.ids.len()])))
                .child(action(prompt("choose"), true, move |s| {
                    pick(&mut s.body, id)
                }))
                .child(
                    controls()
                        .child(
                            chip(prompt("next-shape"), false, move |s| {
                                let index = (index + 1) % lesson.ids.len();
                                frame(&mut s.body, Task { index, ..task }, true, false);
                            })
                            .h(40.),
                        )
                        .child(
                            chip(prompt("group"), false, move |s| {
                                frame(&mut s.body, task, false, false)
                            })
                            .h(40.),
                        ),
                );
        } else {
            ui = ui
                .child(lead(prompt("tap")))
                .child(action(prompt("locate"), true, move |s| {
                    frame(&mut s.body, task, false, false);
                    s.body.phone = phone::Sheet::None;
                }))
                .child(action(prompt("compare"), false, move |s| {
                    frame(&mut s.body, Task { index: 0, ..task }, true, false)
                }));
        }
    } else {
        let solo = b.only.as_ref().is_some_and(|ids| ids.len() == 1);
        ui = ui
            .child(lead(if solo {
                prompt("name-solo")
            } else {
                prompt("name-highlighted")
            }))
            .child(chip(
                if solo {
                    prompt("show-group")
                } else {
                    prompt("isolate-target")
                },
                false,
                move |s| frame(&mut s.body, task, !solo, true),
            ));
        for (index, card) in lesson.cards.iter().enumerate() {
            ui = ui.child(action(card.name, false, move |s| {
                grade(&mut s.body, Some(index))
            }));
        }
    }
    if l.hint {
        ui = ui.child(para(cue, 11.5, GOLD));
    }
    ui.child(
        controls()
            .child(
                chip(prompt("hint"), l.hint, |s| {
                    s.body.learning.hint = !s.body.learning.hint
                })
                .h(40.),
            )
            .child(chip(prompt("reveal"), false, |s| grade(&mut s.body, None)).h(40.)),
    )
}

fn summary(l: &Learning, mut ui: El) -> El {
    let total = l.tasks.len();
    let missed = l.missed.len();
    ui = ui.child(section_title(if l.course == Some(Discover) {
        prompt("complete").to_string()
    } else {
        message("score", &[&(total - missed), &total])
    }));
    if l.timed {
        let adjusted = l.elapsed + 3. * missed as f64;
        ui = ui
            .child(para(
                format!(
                    "{adjusted:.1} s  ·  {}",
                    if adjusted <= 60. {
                        prompt("met")
                    } else {
                        prompt("target")
                    }
                ),
                14.,
                GOLD,
            ))
            .child(note(
                message(
                    "penalty",
                    &[&format_args!("{:.1}", l.elapsed), &(missed * 3)],
                ),
                MUTED,
            ));
    }
    if missed > 0 {
        ui = ui
            .child(lead(
                l.missed
                    .iter()
                    .map(|task| task.card().name)
                    .collect::<Vec<_>>()
                    .join("  ·  "),
            ))
            .child(action(message("retry", &[&missed]), true, |s| {
                let tasks = s.body.learning.missed.clone();
                let course = s.body.learning.course;
                start(&mut s.body, tasks, course);
            }));
    }
    match l.course {
        Some(Discover) => {
            ui = ui.child(action(prompt("practise"), true, |s| {
                stage(&mut s.body, Name)
            }))
        }
        Some(Name) => {
            ui = ui.child(action(prompt("master"), missed == 0, |s| {
                stage(&mut s.body, Point)
            }))
        }
        Some(Point) if l.lesson + 1 < path().len() => {
            let i = l.lesson + 1;
            ui = ui.child(action(
                message("next-lesson", &[&path()[i].title]),
                missed == 0,
                move |s| preview(&mut s.body, i),
            ));
        }
        _ => {}
    }
    ui.child(action(prompt("repeat"), false, |s| {
        let tasks = s.body.learning.tasks.clone();
        let course = s.body.learning.course;
        let timed = s.body.learning.timed;
        start(&mut s.body, tasks, course);
        s.body.learning.timed = timed;
        s.body.learning.split = timed.then(now);
    }))
}

pub(super) fn view(b: &Body) -> El {
    let l = &b.learning;
    let mut ui = col()
        .w_full()
        .gap(9.)
        .child(heading(prompt("heading"), close));
    // Keep the close button available even if no lessons resolved.
    if l.lesson >= path().len() {
        return ui;
    }
    if !matches!(l.page, Page::Map) {
        let mut nav = controls().child(chip(prompt("path-tab"), false, open));
        if !matches!(l.page, Page::Preview) && l.course.is_some() {
            nav = nav.child(chip(prompt("lesson"), false, |s| {
                let i = s.body.learning.lesson;
                preview(&mut s.body, i);
            }));
        }
        ui = ui.child(nav);
    }
    match l.page {
        Page::Map => map(l, ui),
        Page::Preview => preview_view(l, ui),
        Page::Round => round(b, ui),
        Page::Summary => summary(l, ui),
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PromptDef {
    key: String,
    text: oculum_content::Text,
}

impl oculum_content::Content for PromptDef {
    const SECTION: &'static str = "learning_prompts";
    fn key(&self) -> &str {
        &self.key
    }
}

pub(super) fn prompt(key: &'static str) -> &'static str {
    oculum_content::catalogue::<PromptDef>()
        .get(key)
        .map_or(key, |p| oculum_content::tr(&p.text))
}

/// Substitute the supplied values in order. Numeric precision and padding belong to the caller.
pub(super) fn message(key: &'static str, values: &[&dyn std::fmt::Display]) -> String {
    use std::fmt::Write;
    let mut rest = prompt(key);
    let mut out = String::new();
    for value in values {
        let Some((before, after)) = rest.split_once('{') else {
            break;
        };
        let Some((_, tail)) = after.split_once('}') else {
            break;
        };
        let _ = write!(out, "{before}{value}");
        rest = tail;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learning_pack_and_prompt_text_resolve() {
        let reg = oculum_content::Registry::embedded();
        assert!(reg.pack("learning").is_some());
        assert!(reg.check().is_empty(), "{:?}", reg.check());
        let prompts = oculum_content::catalogue::<PromptDef>();
        assert!(prompts.errors().is_empty(), "{:?}", prompts.errors());
        assert_eq!(prompts.len(), 78);
        assert!(prompts.iter().all(|p| !reg.text(&p.text).is_empty()));
        assert_eq!(
            message("progress", &[&25, &186, &3, &1, &776]),
            "25 units  ·  186 lessons  ·  3 explored\n1 of 776 named and located"
        );
        assert_eq!(
            message("wrong", &[&"Example", &"cue"]),
            "You chose Example · cue"
        );
        assert_eq!(
            message("paused", &[&format_args!("{:.1}", 2.25)]),
            "PAUSED  ·  2.2 / 60 s"
        );
        assert_eq!(message("missing", &[]), "missing");
    }

    #[test]
    fn every_lesson_has_distinct_pickable_meshes() {
        let mut keys = std::collections::HashSet::new();
        for (lesson, unit) in path().iter().enumerate() {
            let mut ids = std::collections::HashSet::new();
            let mut labels = std::collections::HashSet::new();
            assert!(unit.system < SYSTEMS.len());
            assert!((4..=5).contains(&unit.cards.len()));
            for index in 0..unit.cards.len() {
                let task = Task {
                    lesson,
                    index,
                    stage: Point,
                };
                let id = task.mesh();
                assert!(keys.insert(&task.card().key));
                assert!(
                    labels.insert(task.card().name),
                    "duplicate label: {}",
                    task.card().name
                );
                assert!(ids.insert(id), "duplicate: {}", task.card().name);
                let part = &catalog().parts[id];
                assert!(part.index_count > 0 && part.vertex_count > 0);
            }
        }
        assert!(keys.len() >= 776);
    }

    #[test]
    fn search_practice_and_review_share_the_same_mesh_keys() {
        let mut b = Body::new();
        b.learning.search = TextEdit::new("Renal VEIN");
        let matches = filtered(&b.learning);
        assert!(matches.iter().any(|&i| path()[i].title == "Renal vessels"));
        practice(&mut b, Some(Point), true);
        assert!(b.learning.tasks.iter().all(|t| matches.contains(&t.lesson)));
        let task = b.learning.tasks[0];
        grade(&mut b, None);
        assert!(b.learning.split.is_none());
        assert!(b.learning.review() == [task]);
    }

    #[test]
    fn only_a_correct_retry_clears_the_missed_skill() {
        let mut b = Body::new();
        stage(&mut b, Point);
        let target = b.learning.tasks[0];
        let wrong = Task {
            index: (target.index + 1) % 4,
            ..target
        };
        pick(&mut b, usize::MAX);
        assert!(b.learning.answer.is_none());
        frame(&mut b, wrong, true, false);
        pick(&mut b, wrong.mesh());
        assert_eq!(b.only.as_deref(), Some([target.mesh()].as_slice()));
        pick(&mut b, target.mesh());
        assert_eq!(b.learning.review().len(), 1);
        b.learning.record(
            Task {
                stage: Name,
                ..target
            },
            true,
        );
        let review = b.learning.review();
        assert!(review == [target]);
        start(&mut b, review, None);
        pick(&mut b, target.mesh());
        assert!(b.learning.review().is_empty());
        assert_eq!(b.learning.count(target.lesson, Point), 1);
    }
}
