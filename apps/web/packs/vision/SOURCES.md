# Eye and visual field models

Sources of the numbers behind the Optics Lab, the Vision Lab and the marks on the 3D retina. All of it is teaching material, not a measurement of any person. Last reviewed: 22 December 2026.

## Optics

- Schematic eye: Navarro R, Santamaría J, Bescós J. Accommodation-dependent model of the human eye with aspherics. *J Opt Soc Am A.* 1985;2:1273. doi:10.1364/JOSAA.2.001273. Relaxed values as tabulated for Escudero-Sanz I, Navarro R. 1999, doi:10.1364/JOSAA.16.001881; accommodation terms as in US patent 6979084 (figure 8) and Atchison DA, Charman WN. 2024, doi:10.1111/opo.13406.
- Changes to that eye: thickening of the lens and chamber depth with accommodation, Martinez-Enriquez et al. 2017, doi:10.1364/BOE.8.000918, and the studies in table 4 of Khan et al. 2018, doi:10.1364/BOE.9.001272. Yearly changes: Dubbelman et al., as tabulated in PMC6318498.
- Front of the eye in 3D: lens volume and width, Martinez-Enriquez et al. 2017; ciliary ring, Khan et al. 2018 and Richdale et al. 2013, doi:10.1167/iovs.12-10619; the remaining sizes are listed in `crates/oculum-optics/src/front.rs`.
- Size of the blur disc and estimated acuity (MAR = 1 + D²): Strasburger H, Bach M, Heinrich SP. *i-Perception.* 2018;9. doi:10.1177/2041669518765850, quoting Blendowske R. 2015, doi:10.1097/OPX.0000000000000592. The scaling with pupil size is ours.
- Threshold for myopia, −0.50 D: Flitcroft DI, et al. *Invest Ophthalmol Vis Sci.* 2019;60:M20. doi:10.1167/iovs.18-25957
- Accommodation by age: Hofstetter's formulas, as quoted in doi:10.22599/bioj.303

## Visual field

- Speed of the migraine aura on the cortex (3.5 ± 1.1 mm/min; 3 is used) and its course over 22 to 27 minutes: Hadjikhani N, et al. *Proc Natl Acad Sci USA.* 2001;98:4687. doi:10.1073/pnas.071582498
- Map of the field on the visual cortex, 17.3 mm/(E + 0.75°): Horton JC, Hoyt WF. *Arch Ophthalmol.* 1991;109:816. doi:10.1001/archopht.1991.01080060080030
- Duration of aura, and retinal migraine: *International Classification of Headache Disorders*, 3rd edition. https://ichd-3.org
- Limit for flashing content, three per second: WCAG 2.2, success criterion 2.3.1. https://www.w3.org/TR/WCAG22/

## What is simplified

- Shimmer is shown slower than patients describe it, to stay within that limit.
- The aura spreads outwards only, from 3° beside fixation. In life it can also spread towards the centre.
- The retina is mapped with one scale, 3.4° per millimetre, which holds for its central part.
- Positions and sizes of the scotomas are illustrative.
