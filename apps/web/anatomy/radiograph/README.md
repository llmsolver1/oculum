# Radiograph teaching collection

These are real radiographs for anatomy study, not independent clinical
interpretations. The chest views are from different examinations. The cervical
pair shows the same neck in two positions. No film is mirrored or rotated.

The links below record the Wikimedia Commons description revisions used to
verify authorship, projection and license. Each `.gray` file is distributed
under its own source license, including the adaptations indicated below.

| File stem | Pixels | Source | Credit | License |
|---|---|---|---|---|
| chest | 1080 × 876 | [PA chest](https://commons.wikimedia.org/wiki/Special:PermanentLink/855679536) | Stillwaterising | [CC0] |
| chest-lat | 865 × 1200 | [Lateral chest](https://commons.wikimedia.org/wiki/Special:PermanentLink/1014408045) | Mikael Häggström | [CC0] |
| flexion, extension | 880 × 1020 each | [Cervical XRayFlexionExtension](https://commons.wikimedia.org/wiki/Special:PermanentLink/853530669) | Stillwaterising, derivative by F. Lamiot | [CC BY-SA 3.0] |
| lumbar | 1071 × 1200 | [Lateral lumbar x ray](https://commons.wikimedia.org/wiki/Special:PermanentLink/1182116137) | FitBro | [CC BY-SA 4.0] |
| elbow-ap | 849 × 1080 | [Elbow AP](https://commons.wikimedia.org/wiki/Special:PermanentLink/908446176) | Mikael Häggström | [CC0] |
| elbow-lat | 1086 × 1103 | [Elbow lateral](https://commons.wikimedia.org/wiki/Special:PermanentLink/1014407396) | Mikael Häggström | [CC0] |
| hand | 845 × 1200 | [Hand frontal](https://commons.wikimedia.org/wiki/Special:PermanentLink/1226791210) | Mikael Häggström | [CC0] |
| hand-obl | 574 × 1200 | [Hand oblique](https://commons.wikimedia.org/wiki/Special:PermanentLink/1014407407) | Mikael Häggström | [CC0] |
| knee-ap | 669 × 1200 | [Knee AP](https://commons.wikimedia.org/wiki/Special:PermanentLink/933905707) | Mikael Häggström | [CC0] |
| knee-lat | 701 × 1200 | [Knee lateral](https://commons.wikimedia.org/wiki/Special:PermanentLink/1014407457) | Mikael Häggström | [CC0] |

[CC0]: https://creativecommons.org/publicdomain/zero/1.0/
[CC BY-SA 3.0]: https://creativecommons.org/licenses/by-sa/3.0/
[CC BY-SA 4.0]: https://creativecommons.org/licenses/by-sa/4.0/

## Preparation

Run `bun scripts/import-studies.ts films` (needs Chrome to decode the pictures). Source URLs and
SHA-256 digests are pinned in the script. Exports contain only unsigned 8-bit
grayscale samples, row-major from the top left, with no headers or metadata.
Larger images are downsampled using Lanczos. The cervical diptych is split and
cropped to exclude the face, teeth and text. The lumbar view is cropped around
the spine. Lettered markers are masked on the frontal hand, both knees,
frontal elbow and PA chest; the lower edge of the frontal elbow is trimmed.
Side labels and approximate teaching landmarks are separate UI overlays.

## Original PA chest

Stillwaterising, [Chest Xray PA 3-8-2010.png](https://commons.wikimedia.org/wiki/File:Chest_Xray_PA_3-8-2010.png),
Wikimedia Commons, [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).
The [description revision](https://commons.wikimedia.org/w/index.php?title=File:Chest_Xray_PA_3-8-2010.png&oldid=855679536)
identifies the projection as PA and categorizes it under “X-rays of normal chest.”
This is a teaching example, not an independent clinical interpretation.

The [original PNG](https://upload.wikimedia.org/wikipedia/commons/c/c8/Chest_Xray_PA_3-8-2010.png)
had an L marker above the left shoulder, on the viewer's right.
