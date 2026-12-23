# oculum-pathways

Calculation core of the cause maps: block a part of the heart or of the way of seeing, and get what follows, with the reason.
Pure Rust, no interface, no Rune. Specification: `docs/02-spec/20-cause-maps.md`.

```rust
let state = State::parse("heart.old.left-dominant.lcx-prox_x")?;   // or State::healthy(Organ::Heart).with("rbb", Fault::Blocked)
let effect = heart::effect(&state);                                 // numbers, 12 leads, activation, supply, reasons
let map = layout::map(&state.network(), Layer::Supply, Window::PHONE);
```
```bash
cargo test -p oculum-pathways
cargo run --release -p oculum-pathways --example sheets -- OUT_DIR heart.rca-prox_x eye.tract-l_x   # one SVG page for each state
```

**It is a teaching model. It judges no person and gives no advice. No cardiologist or ophthalmologist has reviewed it yet.**

| File | Holds |
|---|---|
| `network.rs` | Parts, links, second supplies, bypasses; the walk that finds what still arrives |
| `state.rs` | Faults, stage, variants; the short text for addresses |
| `heart/parts.rs`, `eye/parts.rs` | The networks as tables: key, name, kind, mesh, place on the map, links |
| `heart/supply.rs` | Blood left in each of the 17 segments and the right ventricle |
| `heart/muscle.rs`, `activation.rs`, `ecg.rs` | Wall, order of activation, twelve leads |
| `heart/rhythm.rs`, `valves.rs` | Conduction times, lost beats, reserve rhythms; pressure lost at a narrow valve |
| `eye/field.rs`, `pupil.rs` | Fields as `FieldModel` of `oculum-vision`; light reaction |
| `why.rs` | One plain sentence or two for each rule, with sources |
| `layout.rs` | Places for points and labels without overlaps |

## State as text
`organ . words . part_fault`, usual values left out, always in the same order: `heart.old.left-dominant.lad-mid_x.pda_n90`.

| Fault | Meaning | For |
|---|---|---|
| `x` | nothing passes | vessels, conduction, nerves, brain |
| `n70` | 70 % of the width (vessel) or area (valve) lost | coronaries, valves |
| `w50` | 50 % of the fibres lost | nerves, retina, brain |
| `d40` | 40 ms later | conduction |
| `s` | single beats are lost | `av-node`, `his` |

Words: `minutes`, `days`, `old` (usual: hours), `effort`, `left-dominant`, `balanced`, `collaterals`, `cilioretinal-r`, `cilioretinal-l`,
`pole-single`. A text with any unknown piece is refused as a whole.

## How the heart is calculated
1. **Supply.** Blood walks from the aorta. A narrowed artery loses its reserve from 40 % and its flow at rest from 85 % of its width.
2. **Current.** Times are added along the conduction system. From the ends of the branches the current spreads over a wall of 726 points
   by the shortest way: fast in the fibre network, slower in muscle.
3. **Leads.** Each point goes through one active state; the outside recovers first. Sources inside even muscle can be replaced by its
   surface, so the signal is a sum over the surface. Limb leads see the dipole (Dower 1980); chest leads see each piece of wall under
   its own angle.
4. **Muscle without blood** rests higher and rises less (hours), recovers early (minutes) or late (days), or is silent (old).
   ST changes, mirror images and Q waves are not written anywhere: they come out of step 3.

Too little blood without a full stop is the one exception. The place of the ST change then does not show the artery (Li 1998, Dunn 1981),
so the inner layer of the whole left ventricle takes part.

### What was calibrated, and what is a check
27 constants of the wall, the order of activation, the electrodes and the common scale were set together by one search. Its goal: normal
conduction and the four bundle blocks meet the published criteria. **So those five patterns are fitted, not predicted.** The leads for closed
arteries and scars were not part of the search. After first looks at them two
things were changed for all arteries alike, none for a single one: the inner layer is hurt less than the outer (0.6), and the injury is about
40 % larger. Both are estimates. Then everything was frozen.

| Conduction | QRS ms | Axis | Pattern | Source |
|---|---:|---:|---|---|
| Normal | 90 | 82° | PR 164, QT 388 ms; rS in V1 to qR in V6 | Mason 2007, Surawicz 2009 |
| Right bundle | 125 | 110° | rSR' in V1, S in I and V6 | Surawicz 2009 |
| Left bundle | 145 | −49° | no r in V1, no q in I, V5, V6; T against QRS | Surawicz 2009 |
| Front fibres | 104 | −47° | qR in aVL, rS in II, III, aVF | Surawicz 2009, Kusumoto 2019 |
| Rear fibres | 103 | 93° | rS in I and aVL, qR in III and aVF | Surawicz 2009, Kusumoto 2019 |
| AV node late, dropping, cut | 90 | 82° | PR 244; PR grows, then a lost beat; 45/min, narrow | Kusumoto 2019 |
| Bundle of His dropping, cut | 156 (cut) | | PR fixed, lost beats; 32/min, wide | Kusumoto 2019 |

### Closed arteries against the sources
ST in mV, 40 ms after the end of QRS. **Bold**: differs from the source. 120 of 125 lead checks in 18 blocks agree (`tests/heart_truth.rs`).

| Block | I | II | III | aVR | aVL | aVF | V1 | V2 | V3 | V4 | V5 | V6 | Source |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|---|
| LAD, start | +.02 | −.17 | −.19 | +.08 | +.10 | −.18 | +.49 | +.85 | +.76 | +.22 | −.08 | −.19 | Engelen 1999, Zimetbaum 2003 |
| LAD, middle | +.01 | +.12 | +.11 | −.06 | −.05 | +.11 | +.31 | +.71 | +.70 | +.24 | 0 | −.08 | Engelen 1999 |
| LAD, end | +.02 | +.10 | +.08 | −.06 | −.03 | +.09 | +.08 | +.40 | +.52 | +.20 | +.03 | −.03 | Sapin 1992 |
| First septal | −.10 | −.10 | 0 | +.10 | −.05 | −.05 | +.26 | +.17 | −.04 | −.14 | −.14 | −.12 | Engelen 1999 |
| First diagonal | +.08 | −.12 | −.20 | +.02 | +.14 | −.16 | −.06 | **−.02** | +.10 | **+.12** | **+.08** | +.02 | Birnbaum 1996 |
| Main stem, 95 % | **−.04** | −.12 | −.08 | +.08 | +.02 | −.10 | −.09 | −.13 | −.14 | −.12 | −.10 | −.07 | Yamaji 2001, Li 1998 |
| Main stem, closed | +.23 | −.15 | −.37 | **−.04** | +.30 | −.26 | +.25 | +.59 | +.66 | +.45 | +.29 | +.17 | Yamaji 2001 |
| Circumflex, start | +.21 | +.02 | −.18 | −.12 | +.20 | −.08 | −.24 | −.26 | −.10 | +.23 | +.38 | +.36 | Zimetbaum 2003, Brady 1998 |
| First marginal | +.15 | −.08 | −.23 | −.04 | +.19 | −.15 | −.13 | −.14 | −.04 | +.16 | +.24 | +.22 | Birnbaum 1996 |
| Circumflex, end | +.06 | +.10 | +.05 | −.08 | 0 | +.07 | −.10 | −.12 | −.06 | +.07 | +.13 | +.14 | Brady 1998 |
| Back wall branch | 0 | +.15 | +.15 | −.07 | −.08 | +.15 | −.09 | −.12 | −.12 | −.05 | +.02 | +.06 | Brady 1998 |
| RCA, start | −.32 | +.48 | +.81 | −.08 | −.56 | +.64 | +.55 | +.18 | −.30 | −.39 | −.32 | −.24 | Zhou 2023, Kosuge 1998 |
| RCA, end | −.17 | +.40 | +.57 | −.11 | −.37 | +.49 | +.04 | −.13 | −.30 | −.24 | −.15 | −.08 | Zhou 2023, Kosuge 1998 |
| PDA | −.17 | +.25 | +.42 | −.04 | −.30 | +.34 | +.14 | −.01 | −.18 | −.20 | −.17 | −.14 | Zimetbaum 2003 |
| RV branch | −.09 | +.09 | +.19 | 0 | −.14 | +.14 | +.47 | +.36 | +.06 | −.09 | −.12 | −.11 | Zimetbaum 2003 |
| Circumflex, left-dominant | +.04 | +.43 | +.39 | −.23 | −.18 | +.41 | −.20 | −.39 | −.40 | −.01 | +.23 | +.28 | Kosuge 1998, Zimetbaum 2003 |
| Effort, LAD 75 % | −.03 | −.09 | −.06 | +.06 | +.02 | −.08 | −.07 | −.09 | −.11 | −.09 | −.08 | −.05 | Dunn 1981, Li 1998 |
| Effort, RCA 75 % | −.03 | −.08 | −.05 | +.05 | +.01 | −.07 | −.06 | −.08 | −.09 | −.08 | −.07 | −.05 | Dunn 1981, Li 1998 |

Zimetbaum 2003, Surawicz 2009, Wagner 2009 and Bayés de Luna 2006 have no abstract. What we take from them is common textbook knowledge; the
full texts were not open to us. The criteria of the bundle blocks were read in Kusumoto 2019, which repeats them.

Scars: Q in V2-V4 (LAD, start), in II, III, aVF (RCA), in I, aVL, V5, V6 with a taller R in V1 (circumflex).
T: taller in V2-V4 after minutes, turned over in V3 and V4 after days.

### Where the model does not fit
1. **First diagonal branch.** aVL and I rise and III sinks as they should, but V4 and V5 rise instead of V2.
2. **Main stem, closed.** aVR should rise and does not. A narrowed main stem is right. Do not show the closed one before this is solved.
3. **V3 against III.** The order is right (RCA start < RCA end < circumflex), the value for the circumflex is 1.04 instead of above 1.2.
4. **Left bundle block.** The left lining is reached after 18 ms, measured are 44 ms (Vassallo 1984). II, III and aVF show QS.
5. **Normal heart.** The axis of 82° is allowed but steep: the mean of healthy adults is 39° (Engblom 2005). T in V2 is large (0.9 mV).
6. **Places of first activation** on the front and lower wall lie nearer to the base than in Durrer's hearts.
7. **Late right bundle** (`rbb_d20`): QRS 101 ms and a single broad R in V1 instead of a small second one.

## How the eye is calculated
The field of each eye is cut into 14 pieces: four quadrants and four rings (0-7°, 7-20°, 20-60°, beyond 60° on the outer side). Each piece
sends its signal along its own parts: light cells, inner retina, fibre bundle, half of the disc, nerve, chiasm, tract, geniculate body,
radiation, cortex. What is left is the product along the way. Pieces with the same loss are joined into one shape.
Pupils use the same way up to the tract; 60 % of the light signal crosses (Kardon 2006: 54 to 67 %).

### Lesions against the sources
All 24 agree, point by point on a grid in both fields, and in the light reaction (`tests/eye_truth.rs`). "Weaker light": the eye whose light
narrows both pupils less.

| Lesion | Right eye loses | Left eye loses | Weaker light | Source |
|---|---|---|---|---|
| Central retinal artery, right | all | – | right | Hayreh 2005 |
| the same with a cilioretinal artery | all but the middle | – | right | Hayreh 2005, Justice 1976 |
| Ophthalmic artery, right | all, light cells too | – | right | Hayreh 2004 |
| Upper temporal branch, right | lower inner part, up to the disc | – | right | Hayreh 2009 |
| Lower temporal branch, left | – | upper inner part, up to the disc | left | Hayreh 2009 |
| Upper half of the disc, right | lower half | – | right | Hayreh 2005 (AION) |
| Bundle of the macula, left | – | middle, up to the blind spot | left | Keltner 1993 |
| Lower fibre arch, right | arch above the middle | – | right | Garway-Heath 2000 |
| Optic nerve, right | all | – | right | Keltner 1993 |
| Junction with the chiasm, right | all | upper outer quarter | right | Karanjia 1999 |
| Middle of the chiasm | outer half | outer half | none | Horton 2020 |
| Outer side of the chiasm, right | inner half | – | right | O'Connell 1973 |
| both outer sides | inner half | inner half | none | O'Connell 1973 |
| Tract, left | right half | right half | right | Zhang 2006, Kardon 2006 |
| Tract, right | left half | left half | left | Zhang 2006, Kardon 2006 |
| Geniculate body, left | right half | right half | none | Zhang 2006, Kardon 1995 |
| Meyer's loop, left | upper right quarter | upper right quarter | none | Barton 2005 |
| Upper radiation, right | lower left quarter | lower left quarter | none | Barton 2005, Zhang 2006 |
| Posterior cerebral artery, left | right half without the middle | the same | none | Horton 2021, McFadzean 1994 |
| the same, tip not shared | right half | right half | none | Horton 2021 |
| Upper bank of the cortex, left | lower right, 7-60° | lower right, from 7° | none | Horton 1991 |
| Tip of the lobe, left | right half of the middle | the same | none | Newman-Wasser 2019 |
| Front end of the cortex, left | outermost right part | – | none | Horton 1991, Miki 2000 |
| Both cortices | all | all | none, pupils react | Horton 2021, Kardon 1995 |

Pupils: optic nerve, both nerves, third nerve, iris, one and both pretectal nuclei, both cortices, healthy. A lesion of one pretectal nucleus
gives a weaker light signal of the opposite eye with full fields (Kawasaki 2010).

## Limits
**Heart**
- One adult heart of simple shape. No fibre direction, no papillary muscles, no torso with lungs. Real territories vary: 23 % of scars lie
  outside the usual one (Ortiz-Pérez 2008). The shares inside a segment are our reading, not measured.
- Leads are right in direction, less so in size. Do not read millimetres from them.
- Atria are two simple waves. There is no atrial fibrillation, flutter, extra beat, enlarged chamber, salt disorder or drug effect.
- A closed artery only marks conduction tissue as at risk. It does not switch it off.
- Bundle block together with a closed artery is calculated, but not checked against any source.
- Right-side and back leads (V4R, V7-V9) are missing.
- The place where a far reserve rhythm starts is a guess, and so is the shape of its QRS.
- Valves: only the pressure lost at a narrow valve, with the flow of a resting heart. See "Not done".

**Eye**
- Borders are sharp and the same in all people. Real defects are often partial and not alike in both eyes: half of incomplete tract lesions
  still look alike (Kedar 2007), which the model always shows.
- The point of sharpest sight counts to the macula piece; the small island at the edge that often survives a closed central artery is not shown.
- Loss of upper outer field in the other eye at the junction is a known pattern; its anatomy is disputed (Karanjia 1999, Horton 2020).
- Missing: geniculate body with its two arteries, artery of the tract, veins, swelling, sympathetic path of the pupil, near reaction, colour.

## Not done, proposed
- **Leaking valves and pressures.** `oculum-physiology` gives volumes and flow, no pressures, and its valves never leak. A leak needs a second
  outlet in the beat and a pressure curve for each chamber. Better built there, then read here.
- **Weaker wall in 3D.** The effect already gives the lost share of each segment. How much the volume falls is not calculated.
- **Conduction system as meshes.** The atlas has none. The map says so by a dashed ring in the sheets.

## Proposal for the interface
*Not built. One page, for a decision.*

**One selection.** The app holds one `State` and one selected part key. Every view reads both and sends one of two messages: *select part*
or *set fault*. Nothing else is shared. `effect()` is called when the state changes; its result is kept and handed to all views.
The address carries `State::to_text()` and the key.

**Desktop**
```
┌──────────────┬───────────────────────────┬──────────────────┐
│ Map          │ 3D atlas                  │ Why              │
│ Supply       │ same part selected        │ rules that took  │
│ Current      │ muscle or retina without  │ part, sources    │
│ Blood        │ supply marked             │ folded           │
│              ├───────────────────────────┤                  │
│ [fault]      │ Result: 12 leads, or both │ variants, stage  │
│              │ fields and pupils         │                  │
└──────────────┴───────────────────────────┴──────────────────┘
```
- Press a part: it is selected everywhere. Press again or use the button below the map: closed, narrowed, open.
- "Compare with nothing blocked" draws the healthy curve pale behind the new one.

**Phone.** The result stays on top, because it is the answer. Below it one of three pages: Map, 3D, Why. The eye's artery map shows one
eye at a time (`View::LeftHalf`). Points are small, so a press takes the nearest part within 22 px.

**Existing views it uses**

| Part of the page | Uses |
|---|---|
| 3D | body atlas with its selection and part colours; `Mesh::Own` selects the part, `Mesh::Within` selects the larger part and says so |
| Fields | perimetry view of the Vision Lab: takes the two `FieldModel`s unchanged |
| Fundus | eye overlay: retina without supply (step 3 of the specification) |
| Phone pages | sheets of the body view |
| New | map view, 12-lead view, list of reasons |

**Links.** Pressing a lead selects the wall it looks at; pressing a dark part of the field selects the first broken part on its way.
**Keyboard.** Arrow keys follow links to the next part, Enter changes the fault, Escape opens everything.
**Always visible.** "Calculated teaching model" beside the result, and "no mesh yet" where a part has none.

**To decide.** (1) Own entry in the menu or a button at the heart and the eye? (2) Do we show the pages before a specialist has checked them?
I suggest a button at the organ, and no before the check.
