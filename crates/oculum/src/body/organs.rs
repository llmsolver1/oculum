//! Which organ a structure belongs to. Every pickable part is matched by one explicit rule of
//! the atlas pack (`atlas_organs`); a part without a rule is a structure of its own.
use super::{Part, capitalized, catalog, content::OrganDef, tables};
use oculum_content::{catalogue, derive, tr};

/// Lower-case words of a name: "Left lat_fis-post" reads left, lat, fis, post.
pub(super) fn words(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Whether `name` holds one of `terms` as whole words, in order: "ear" is in "External ear",
/// not in "Left forearm".
pub(super) fn says(name: &[String], terms: &[String]) -> bool {
    terms.iter().any(|term| {
        let term: Vec<&str> = term.split_whitespace().collect();
        !term.is_empty() && name.windows(term.len()).any(|w| w.iter().zip(&term).all(|(a, b)| a == b))
    })
}

/// Index of a part's organ rule, for the primary parts.
struct Organs(Vec<Option<usize>>);

fn organs() -> &'static Organs {
    derive(|_| {
        Organs(
            catalog()
                .parts
                .iter()
                .map(|p| if p.primary() { rule(p) } else { None })
                .collect(),
        )
    })
}

fn rule(p: &Part) -> Option<usize> {
    let name = words(&p.name);
    catalogue::<OrganDef>().iter().position(|r| {
        r.layers.iter().any(|l| tables().layer(l) == Some(p.layer))
            && (r.words.is_empty() || says(&name, &r.words))
    })
}

/// A primary part with the same name, when `index` is a copy from another source.
fn primary(index: usize, variant: u8) -> usize {
    let parts = &catalog().parts;
    if parts[index].primary() {
        return index;
    }
    parts
        .iter()
        .position(|p| p.primary() && p.fits(variant) && p.name.eq_ignore_ascii_case(&parts[index].name))
        .unwrap_or(index)
}

/// The parts to open for a pick, the part among them that was meant, and the organ's title.
pub(super) fn open(index: usize, variant: u8) -> (Vec<usize>, usize, String) {
    let meant = primary(index, variant);
    let table = &organs().0;
    match table[meant] {
        Some(k) => (
            (0..table.len()).filter(|&i| table[i] == Some(k)).collect(),
            meant,
            catalogue::<OrganDef>()
                .iter()
                .nth(k)
                .map_or_else(String::new, |r| tr(&r.title).to_string()),
        ),
        None => (vec![meant], meant, capitalized(&catalog().parts[meant].name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn sideless(name: &str) -> String {
        let n = name.to_lowercase();
        n.strip_prefix("left ").or(n.strip_prefix("right ")).unwrap_or(&n).to_string()
    }

    #[test]
    fn whole_words_only() {
        let hit = |name: &str, term: &str| says(&words(name), &[term.to_string()]);
        assert!(hit("External ear", "ear") && hit("Left tympanic membrane", "tympanic membrane"));
        for (name, term) in [
            ("Left interosseous membrane of forearm", "ear"),
            ("Circumflex artery of heart", "ear"),
            ("Left flexor retinaculum of wrist", "retina"),
            ("Left spinalis capitis muscle", "spinal"),
            ("Left superior parathyroid gland", "thyroid gland"),
        ] {
            assert!(!hit(name, term), "{term} in {name}");
        }
    }

    /// Every pickable part: it is in its own group, everyone in the group agrees on group and
    /// title, and only the listed organs have more than one part.
    #[test]
    fn every_pickable_part_opens_its_own_organ() {
        assert!(catalogue::<OrganDef>().errors().is_empty());
        let parts = &catalog().parts;
        let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut single = 0;
        for (i, p) in parts.iter().enumerate().filter(|(_, p)| p.primary()) {
            let (group, meant, title) = open(i, u8::from(!parts[i].fits(0)));
            assert_eq!(meant, i);
            assert!(group.contains(&i), "{}", p.name);
            if organs().0[i].is_none() {
                assert_eq!((group.len(), title), (1, capitalized(&p.name)));
                single += 1;
                continue;
            }
            assert!(group.iter().all(|&j| parts[j].primary() && open(j, 0).2 == title), "{}", p.name);
            found.entry(format!("{title} {}", p.layer)).or_default().insert(sideless(&p.name));
        }
        assert!(single > 1500, "bones, muscles, vessels and nerves open alone: {single}");
        let list = |key: &str| found[key].iter().map(String::as_str).collect::<Vec<_>>().join(", ");
        for (key, members) in [
            ("Eye 6", "lens"),
            ("Eye 12", "ampulla of lacrimal canaliculus, anterior chamber of eyeball, anterior segment of eyeball, cornea, iris, lacrimal canaliculus, lacrimal gland, lacrimal sac, nasolacrimal duct, posterior segment of eyeball, retina, sclera, suspensory ligament of eyeball, vitreous body, zonular fibres"),
            ("Ear 12", "auditory tube, cochlear nerve, tympanic membrane, vestibulocochlear nerve (viii)"),
            ("Pancreas 8", "accessory pancreatic duct, pancreas, pancreatic duct"),
            ("Small intestine 8", "duodenum, ileum, jejunum"),
            ("Large intestine 8", "anal canal, ascending colon, caecum, descending colon, free taenia, mesocolic taenia, omental taenia, rectum, sigmoid colon, transverse colon, vermiform appendix"),
            ("Kidneys 9", "kidney, renal pelvis"),
            ("Ureters 9", "ureter, ureter, abdominal part"),
            // Her pelvic part is on the layer of the female pelvis.
            ("Ureters 18", "ureter"),
            ("Pituitary gland 10", "adenohypophysis, neurohypophysis"),
            ("Thymus 11", "lobe of thymus"),
            ("Tonsils 11", "palatine tonsil"),
        ] {
            assert_eq!(list(key), members, "{key}");
        }
        let expected = [
            "Brain 6", "Ear 12", "Eye 12", "Eye 6", "Heart 5", "Kidneys 9", "Large intestine 8", "Liver 8",
            "Lungs 7", "Pancreas 8", "Pituitary gland 10", "Reproductive organs 13", "Reproductive organs 18",
            "Small intestine 8", "Spinal cord 6", "Thymus 11", "Tonsils 11", "Ureters 18", "Ureters 9",
        ];
        assert_eq!(found.keys().map(String::as_str).collect::<Vec<_>>(), expected);
        // The two halves of the central nervous system, by a name that can only be in one.
        // Whole words: the spinocerebellar tracts do belong to the cord.
        let foreign = |n: &String| words(n).iter().any(|w| ["gyrus", "sulcus", "lobe"].contains(&w.as_str()) || w.starts_with("cerebell"));
        assert!(!found["Spinal cord 6"].iter().any(foreign));
        assert!(found["Brain 6"].iter().all(|n| !n.contains("spinal") && !n.contains("horn") && !n.contains("lens")));
        // What is left over on an organ's layer really is something else.
        let alone = |layer: usize| {
            parts
                .iter()
                .enumerate()
                .filter(|(i, p)| p.layer == layer && p.primary() && organs().0[*i].is_none())
                .map(|(_, p)| sideless(&p.name))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ")
        };
        assert_eq!(alone(6), "sensory root of trigeminal nerve");
        assert_eq!(alone(9), "urethra, urinary bladder");
        assert_eq!(alone(10), "inferior parathyroid gland, pineal gland, superior parathyroid gland, suprarenal gland, thyroid gland");
        assert_eq!(alone(12), "anterior cochlear nucleus, posterior cochlear nucleus");
    }

    #[test]
    fn a_copy_from_another_source_opens_the_atlas_part() {
        let copy = catalog().parts.iter().position(|p| !p.primary() && p.name == "Left lens").unwrap();
        let (group, meant, title) = open(copy, 0);
        assert_eq!(title, "Eye");
        assert!(meant != copy && group.contains(&meant));
    }
}
