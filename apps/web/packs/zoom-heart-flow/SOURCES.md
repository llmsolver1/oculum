# Heart model · 75 beats per minute

The beating heart of the blood-flow guide is built from BodyParts3D 4.0 (The Database Center for Life Science, CC BY 4.0), with outlet cusps, vessel walls and blood added by OCULUM. One calculated cardiac cycle drives it (`crates/oculum-physiology`). Flow through each valve is set first; chamber volumes, wall movement and the movement of the blood follow from it. Values are for a resting adult. Not for clinical measurement. Last reviewed: 22 December 2026.

## Values used

- Heart rate 75 per minute, stroke volume 70 ml, breathing 15 per minute, tidal volume 500 ml. Betts JG, et al. *Anatomy and Physiology 2e*, OpenStax, sections 19.4 and 22.3. https://openstax.org/books/anatomy-and-physiology-2e
- 130 ml in the left ventricle before it contracts; atrial systole 100 ms, adding 20–30% of the filling. The same book, section 19.3.
- Isovolumic contraction 38 ms, ejection 276 ms, isovolumic relaxation 93 ms, from the heart-rate equations of the Copenhagen City Heart Study (1,969 healthy adults). *Clin Res Cardiol.* 2023. doi:10.1007/s00392-023-02269-2
- Atrial volumes, peak filling rates, descent of the mitral ring (15 mm at the septum, 18 mm laterally) and thickness of the left ventricular wall. Kawel-Boehm N, et al. *J Cardiovasc Magn Reson.* 2020;22:87. doi:10.1186/s12968-020-00683-3
- Volume of the right ventricle relative to the left. *J Cardiovasc Magn Reson.* 2022;24:2. doi:10.1186/s12968-021-00819-z
- Right ventricular wall 3.0 mm. Prakash R. *Br Heart J.* 1978;40:1257. doi:10.1136/hrt.40.11.1257
- Descent of the tricuspid ring 23 mm. *J Nepal Med Assoc.* 2020. doi:10.31729/jnma.5302
- Opening speed of the aortic cusps 21 cm/s. Leyh RG, et al. *Circulation.* 1999;100:2153. doi:10.1161/01.cir.100.21.2153
- Direction of twist: seen from the apex, the tip turns anticlockwise and the base clockwise. *Circ Cardiovasc Imaging.* 2015. doi:10.1161/circimaging.115.003029
- Untwisting: about 37% before the mitral valve opens. *Am J Physiol Heart Circ Physiol.* 2010. doi:10.1152/ajpheart.00131.2010
- The whole heart changes its volume by only about 8% during a beat, because the atria fill while the ventricles empty. *Am J Physiol Heart Circ Physiol.* 2004. doi:10.1152/ajpheart.01125.2003
- About two thirds of the blood for the next beat enter the atria while the ventricles contract (68 ± 8%). Steding-Ehrenborg K, et al. *Clin Physiol Funct Imaging.* 2013;33:233. doi:10.1111/cpf.12020
- Oxygen saturation of mixed venous blood about 75%. Collins JA, et al. *Breathe.* 2015;11:194. PMC4666443
- Red cells spend about 0.75 s in a lung capillary and are saturated after about 0.25 s. Wagner PD. *Respirology.* 2007. doi:10.1111/j.1440-1843.2007.01068.x
- Course of the pulmonary trunk and its branches. *Anatomy, Thorax, Pulmonary Arteries*, StatPearls, NCBI Bookshelf NBK534812.

## What is simplified

- Both sides keep the same timing. In life the right valves open slightly earlier and close slightly later.
- Blood returns from the veins in two waves, as the valve plane descends and as the inlet valves open. The brief backward flow into the veins while the atria contract is left out.
- The blood is drawn as one body per chamber. Its cross-section follows the calculated volume, but it keeps a gap to the wall so that the wall stays visible.
- This heart is smaller than the one the volumes were measured on, so its valve rings move less than the figures in the text.
- The atria empty about a tenth less than calculated. Veins and aorta hold their walls, which would fold otherwise.
- Papillary muscles in front of the cut are pressed back, so that the cords stay attached.
- In the lung, cells and capillary are drawn about five times too large beside the air spaces, and the change of colour comes a little late.
