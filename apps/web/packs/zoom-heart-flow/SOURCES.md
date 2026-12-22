# Heart model · 75 beats per minute

Chambers, walls, inlet valves, papillary muscles, coronary vessels and great vessels come from BodyParts3D 4.0 ((c) The Database Center for Life Science, CC BY 4.0), smoothed, joined and cut open. The pocket valves, the branches of the aortic arch, the pulmonary arteries, the folds inside the ventricles, the blood and the lung step are OCULUM's own. One calculated cardiac cycle (`crates/oculum-physiology`) drives everything: flow through each valve is set first; chamber volumes, wall movement and the amount of blood follow from it. A program compares the model with these values (`oculum-bake check-heart`). Values are for a resting adult. Not for clinical measurement. Last reviewed: 22 December 2026.

## Values used

- Heart rate 75 per minute, stroke volume 70 ml, breathing 15 per minute, tidal volume 500 ml. Betts JG, et al. *Anatomy and Physiology 2e*, OpenStax, sections 19.4 and 22.3. https://openstax.org/books/anatomy-and-physiology-2e
- 130 ml in the left ventricle before it contracts; atrial systole 100 ms, adding 20–30% of the filling. The same book, section 19.3.
- Isovolumic contraction 38 ms, ejection 276 ms, isovolumic relaxation 93 ms, from the heart-rate equations of the Copenhagen City Heart Study (1,969 healthy adults). *Clin Res Cardiol.* 2023. doi:10.1007/s00392-023-02269-2
- Atrial volumes, peak filling rates, descent of the mitral ring (15 mm at the septum, 18 mm laterally) and thickness of the left ventricular wall. Kawel-Boehm N, et al. *J Cardiovasc Magn Reson.* 2020;22:87. doi:10.1186/s12968-020-00683-3
- Volume of the right ventricle relative to the left. *J Cardiovasc Magn Reson.* 2022;24:2. doi:10.1186/s12968-021-00819-z
- Right ventricular wall 3.0 mm. Prakash R. *Br Heart J.* 1978;40:1257. doi:10.1136/hrt.40.11.1257
- Descent of the tricuspid ring 23 mm. *J Nepal Med Assoc.* 2020. doi:10.31729/jnma.5302
- Opening speed of the aortic cusps 21 cm/s. Leyh RG, et al. *Circulation.* 1999;100:2153. doi:10.1161/01.cir.100.21.2153
- Course of the pulmonary trunk and its branches. *Anatomy, Thorax, Pulmonary Arteries*, StatPearls, NCBI Bookshelf NBK534812.

## What is simplified

- Papillary muscles that reach in front of the cut are pressed back, so that the cords stay attached.
- The blood shown is mainly the 70 ml that move with a beat.
- The heart of the atlas is smaller than the adult average the volumes come from; its walls move by the same shares.
- Both sides keep the same timing. In life the right valves open slightly earlier and close slightly later.
- Venous return is one smooth wave. The brief backward flow into the veins while the atria contract is left out.
- A lengthwise cut shows two leaflets of each valve. Only the mitral valve really has two; the others have three.
- The veins of the right lung, the coronary sinus and the coronary arteries' own flow are not shown.
- Vessels are drawn somewhat narrower than life and the blood cells about five hundred times too large.
