use super::*;
use rune::Runtime;

#[test]
fn reviewed_assets_are_reachable() {
    let mut archive = Archive::default();
    let mut seen = std::collections::BTreeSet::new();
    for (i, p) in PLATES.iter().enumerate() {
        assert!(seen.insert(p.number));
        archive.select(i);
        let reader = archive.reader.as_ref().unwrap();
        assert!(
            reader.status.get().is_empty(),
            "Missing or invalid figure {}",
            p.number
        );
        assert!(
            p.focus
                .iter()
                .zip(reader.size)
                .all(|(&x, width)| (0.0..width).contains(&x))
        );
    }
    let ledger = include_str!("../../../../../apps/web/anatomy/archive/sources.tsv");
    assert_eq!(seen.len(), ledger.lines().skip(1).count());
}

#[test]
fn filtered_reader_layout() {
    fn check<const W: usize, const H: usize>() {
        let mut s = AppState::new();
        open(&mut s);
        let mut rt = Runtime::new(
            s,
            |s, _| view(s, W as f32, H as f32),
            (W as f32, H as f32),
            rune::Env::new(true, 2.),
        );
        rt.frame(1. / 60.);
        let warnings = rt.overflow_warnings();
        assert!(warnings.is_empty(), "index at {W}: {warnings:?}");
        rt.update(|s, tx| {
            let a = &mut s.body.archive;
            a.search = TextEdit::new("Eye RETINA");
            a.region = Some("Eye");
            let results = a.matches();
            assert!(results.len() > 1);
            assert_eq!(PLATES[results[0]].number, 869);
            a.select(results[0]);
            tx.instant();
        });
        rt.frame(1. / 60.);
        let warnings = rt.overflow_warnings();
        assert!(warnings.is_empty(), "reader at {W}: {warnings:?}");
    }
    check::<320, 568>();
    check::<1280, 800>();
}
