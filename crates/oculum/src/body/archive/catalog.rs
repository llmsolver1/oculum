use super::Plate;

macro_rules! plate {
    ($number:literal, $region:literal, $title:literal, $x:literal, $y:literal, $reading:literal) => {
        Plate {
            number: $number,
            region: $region,
            title: $title,
            focus: [$x as f32, $y as f32],
            reading: $reading,
        }
    };
}

// Keep regions contiguous: this order drives both the index and the reader.
pub(super) const PLATES: &[Plate] = &[
    plate!(
        190,
        "Head",
        "Skull from the front",
        211,
        290,
        "Compare the two orbits. The frontal bone forms their upper rims; the cheekbones form much of the outer rims. Look below each orbit for the small infraorbital foramen."
    ),
    plate!(
        194,
        "Head",
        "Skull in sagittal section",
        317,
        270,
        "Follow the hard palate back from the upper teeth. It forms the floor of the nasal cavity. Above and behind it, the sphenoid sits at the center of the skull base."
    ),
    plate!(
        187,
        "Head",
        "Skull base from below",
        257,
        708,
        "Start at the hard palate and move back past the nasal openings. The large foramen magnum lies between the two occipital condyles that rest on the first cervical vertebra."
    ),
    plate!(
        145,
        "Head",
        "Wings of the sphenoid",
        345,
        189,
        "Locate the central pituitary fossa. Compare the thin lesser wings rising to either side with the broad greater wings behind them."
    ),
    plate!(
        191,
        "Head",
        "Orbit and nasal cavity",
        181,
        202,
        "Find the honeycomb of ethmoidal air cells beside the nose. The thin plate of bone separating them from the eye socket forms much of the medial orbital wall."
    ),
    plate!(
        378,
        "Head",
        "Muscles of facial expression",
        222,
        237,
        "Follow the circular fibers around the eye and mouth. Between them, the oblique zygomatic muscles descend from the cheekbone toward the upper lip and corner of the mouth."
    ),
    plate!(
        784,
        "Head",
        "Sensory map of the face",
        245,
        196,
        "Compare the forehead, cheek and chin territories of the ophthalmic, maxillary and mandibular divisions of the trigeminal nerve. The angle of the jaw falls outside this map of the fifth nerve."
    ),
    plate!(
        907,
        "Head",
        "Ear canal and middle ear",
        293,
        220,
        "Follow the external acoustic meatus to the sloping tympanic membrane. Above it are the malleus and incus. The auditory tube descends toward the pharynx."
    ),
    plate!(
        726,
        "Brain",
        "Left cerebral hemisphere",
        360,
        132,
        "Find the central sulcus near the crown. Compare the precentral gyrus in the frontal lobe with the postcentral gyrus in the parietal lobe. The lateral fissure separates both lobes from the temporal lobe."
    ),
    plate!(
        734,
        "Brain",
        "Ventricles in projection",
        233,
        152,
        "The shaded lateral ventricle curves deep inside the hemisphere. Follow the narrower passage from the third ventricle to the fourth, just in front of the cerebellum."
    ),
    plate!(
        752,
        "Brain",
        "Association fibers",
        198,
        117,
        "Compare the short arcs just beneath the cerebral cortex with the long bundle curving over the exposed insula. Both link areas of the same hemisphere."
    ),
    plate!(
        869,
        "Eye",
        "Globe in section",
        295,
        89,
        "Follow light from the cornea through the pupil and lens into the vitreous body. Across the back of the eye, compare the retina, vascular choroid and outer sclera."
    ),
    plate!(
        875,
        "Eye",
        "Ciliary processes",
        206,
        93,
        "From behind the iris, trace the radial folds of the ciliary body around the lens. Beyond the folds the surface flattens toward the scalloped ora serrata."
    ),
    plate!(
        775,
        "Eye",
        "Oculomotor nerve",
        330,
        130,
        "Trace the superior division to the upper eyelid and superior rectus. The inferior division gives off a short root to the ciliary ganglion as well as branches to eye muscles."
    ),
    plate!(
        722,
        "Eye",
        "Visual pathways to the brain",
        146,
        182,
        "Follow each color through the optic chiasm. Fibers from the nasal half of each retina cross, while temporal fibers stay on the same side. So each optic tract carries the opposite half of the visual field, seen by both eyes."
    ),
    plate!(
        385,
        "Neck",
        "Behind the jaw",
        222,
        281,
        "Start just behind the ear. Trace sternocleidomastoid down to its two origins on the sternum and clavicle. The narrower strap muscles in front of it lead up to the hyoid."
    ),
    plate!(
        85,
        "Neck",
        "Cervical vertebra",
        225,
        104,
        "Locate the vertebral body at the front and the spinous process at the back. The two articular processes meet at the thick pillar between them."
    ),
    plate!(
        513,
        "Neck",
        "Carotid and vertebral arteries",
        298,
        383,
        "Compare two routes to the brain. The vertebral artery ascends through openings in the cervical vertebrae. The internal carotid ascends in front of the spine before entering the skull."
    ),
    plate!(
        955,
        "Neck",
        "Entrance to the larynx",
        234,
        280,
        "Look over the laryngeal inlet from behind. The epiglottis rises toward the tongue, and the paired aryepiglottic folds frame the sides of the opening."
    ),
    plate!(
        112,
        "Chest",
        "Thoracic cage",
        223,
        284,
        "Follow the ribs toward the sternum. The upper costal cartilages reach it separately, while several lower cartilages join one another to form the costal margin."
    ),
    plate!(
        961,
        "Chest",
        "Trachea and bronchi",
        195,
        359,
        "Trace the rings of cartilage down from the larynx to the fork of the trachea. In this front view the right main bronchus, on the left of the page, takes the steeper route into the lung."
    ),
    plate!(
        494,
        "Chest",
        "Base of the heart",
        218,
        198,
        "Find the pulmonary and aortic valves near the center. Compare the opening of the superior vena cava into the right atrium with the paired pulmonary veins entering the left atrium."
    ),
    plate!(
        530,
        "Chest",
        "Inside the rib cage",
        382,
        390,
        "The yellow sympathetic trunk runs across successive ribs. Follow one of its short connections to an intercostal nerve, then compare that nerve’s course with the vessels alongside it."
    ),
    plate!(
        1032,
        "Chest",
        "Esophagus from behind",
        222,
        298,
        "Follow the esophagus from the neck into the posterior mediastinum between the lungs. The descending aorta travels beside it before the two pass separately through the diaphragm."
    ),
    plate!(
        409,
        "Back",
        "Two depths of dissection",
        409,
        342,
        "Compare the shoulder blades. On the left of the drawing, trapezius fans out from the spine. On the right, its removal exposes the rhomboids running to the medial border of the scapula."
    ),
    plate!(
        90,
        "Back",
        "Thoracic vertebra",
        264,
        112,
        "Look for the small facets along the sides of the vertebral body for the heads of ribs. A separate facet on the transverse process meets the tubercle of a rib."
    ),
    plate!(
        392,
        "Abdomen",
        "External oblique muscle",
        257,
        226,
        "Trace the diagonal fibers from the ribs toward the midline. Their pale sheet of tendon covers rectus abdominis and meets its counterpart at the linea alba."
    ),
    plate!(
        1050,
        "Abdomen",
        "Folds of the stomach",
        330,
        211,
        "Start at the esophageal opening and follow the shorter, lesser curvature toward the pylorus. Compare the folds along this path with those of the broad greater curvature."
    ),
    plate!(
        1075,
        "Abdomen",
        "Ileum and cecum",
        245,
        132,
        "Find where the small intestine enters the large intestine. The two lips of the ileocecal valve project into the open bowel above the blind pouch of the cecum."
    ),
    plate!(
        1120,
        "Abdomen",
        "Kidneys and great vessels",
        341,
        418,
        "The spleen marks the body's left and the liver its right in this view from behind. Follow the pale ureters down from the kidneys. Between them, the red aorta and blue inferior vena cava run side by side."
    ),
    plate!(
        242,
        "Pelvis",
        "Female pelvic ring",
        218,
        160,
        "Trace the rim of the pelvic inlet from the sacral promontory around to the pubic symphysis. The paired obturator foramina lie below this ring."
    ),
    plate!(
        430,
        "Pelvis",
        "Iliopsoas across the hip",
        162,
        393,
        "Follow psoas major down the lumbar vertebrae. The broad fan of iliacus fills the iliac fossa beside it. They converge as they leave the pelvis for the thigh."
    ),
    plate!(
        1160,
        "Pelvis",
        "Seminal vesicles and prostate",
        235,
        204,
        "Compare the folded interior of one seminal vesicle with the lobulated surface of the other. The duct of each joins the ductus deferens to form an ejaculatory duct."
    ),
    plate!(
        203,
        "Upper limb",
        "Spine of the scapula",
        300,
        290,
        "Follow the ridge across the back of the shoulder blade to the acromion. Compare the small supraspinous fossa above it with the larger infraspinous fossa below."
    ),
    plate!(
        326,
        "Upper limb",
        "Shoulder ligaments",
        244,
        154,
        "Locate the lateral end of the clavicle. The coracoclavicular ligaments tether it to the coracoid process, while the coracoacromial ligament spans the roof of the shoulder."
    ),
    plate!(
        412,
        "Upper limb",
        "Shoulder and triceps",
        280,
        181,
        "Trace the long head of triceps from the scapula down the arm. It passes between the teres minor and teres major muscles near the shoulder joint."
    ),
    plate!(
        810,
        "Upper limb",
        "Shoulder nerves",
        313,
        151,
        "Follow the yellow axillary nerve around the humerus toward the deltoid. The suprascapular nerve instead turns around the scapular spine toward infraspinatus."
    ),
    plate!(
        576,
        "Upper limb",
        "Axillary vein",
        285,
        164,
        "Trace the blue vein from the upper arm toward the chest. The cephalic vein approaches from above to empty into the axillary vein near the clavicle."
    ),
    plate!(
        414,
        "Upper limb",
        "Forearm flexors",
        110,
        228,
        "Find the biceps tendon at the elbow. Below it, pronator teres crosses the forearm obliquely while the wrist flexors continue down into long tendons."
    ),
    plate!(
        417,
        "Upper limb",
        "Forearm in section",
        271,
        206,
        "Find the pale cut surfaces of the radius on the left and ulna on the right. Follow the thin interosseous membrane between them. The finger flexors occupy much of the space above it."
    ),
    plate!(
        425,
        "Upper limb",
        "Palm of the hand",
        316,
        393,
        "Trace the palmar aponeurosis from its narrow base at the wrist toward the fingers. Its bands spread out between the muscle masses of the thumb and little finger."
    ),
    plate!(
        342,
        "Lower limb",
        "Open hip joint",
        179,
        197,
        "Compare the round femoral head with the deep acetabulum. The ligament of the head of the femur links the small depression on the ball to the socket."
    ),
    plate!(
        432,
        "Lower limb",
        "Thigh in section",
        232,
        164,
        "Start at the oval rectus femoris at the top of the section. Moving inward to the pale femur, you cross vastus intermedius. Compare the depth of these two knee extensors in the quadriceps."
    ),
    plate!(
        259,
        "Lower limb",
        "Tibia and fibula",
        181,
        203,
        "Compare the broad upper surface of the tibia with the small head of the fibula beside it. Follow the two bones down to the medial and lateral malleoli at the ankle."
    ),
    plate!(
        437,
        "Lower limb",
        "Front of the leg",
        114,
        664,
        "Follow tibialis anterior beside the shin down to the medial foot. Compare its single tendon with the neighboring long extensor tendons that fan toward the toes."
    ),
    plate!(
        439,
        "Lower limb",
        "Deep calf muscles",
        119,
        382,
        "Start at the oblique popliteus behind the knee. Below it, tibialis posterior lies between the long flexors of the great toe and the other four toes."
    ),
    plate!(
        441,
        "Lower limb",
        "Ankle tendons",
        310,
        215,
        "Follow the long extensor tendons onto the top of the foot. The bands crossing them hold the tendons close to the ankle. Gray’s “cruciate ligament” here is the inferior extensor retinaculum."
    ),
    plate!(
        290,
        "Lower limb",
        "Medial arch of the foot",
        162,
        87,
        "Find the talus resting on the calcaneus at the heel. Follow the curve of the arch forward through the navicular and medial cuneiform to the first metatarsal."
    ),
];
