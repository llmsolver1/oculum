// Landmark coordinates measured on half-size previews of the exported RGB crops.
pub(super) struct Plate {
    pub id: u16,
    pub region: &'static str,
    pub size: (usize, usize),
    pub points: &'static [(&'static str, usize, usize)],
    pub guide: &'static str,
}

pub(super) static PLATES: &[Plate] = &[
    Plate {
        id: 1125,
        region: "Head",
        size: (640, 768),
        points: &[
            ("Maxillary sinus", 119, 108),
            ("Nasal septum", 158, 85),
            ("Cerebellum", 127, 254),
        ],
        guide: "Find the nasal septum between the blue sinus spaces. Behind the brainstem, look for the fine folds of the cerebellum.",
    },
    Plate {
        id: 1450,
        region: "Chest",
        size: (1792, 912),
        points: &[
            ("Heart", 520, 195),
            ("Right lung", 331, 251),
            ("Left lung", 563, 285),
            ("Vertebral body", 445, 311),
            ("Humerus", 109, 264),
        ],
        guide: "Compare the thick wall of the left ventricle with the thin wall on the opposite side. The lungs extend behind the heart on both sides of the spine.",
    },
    Plate {
        id: 1675,
        region: "Abdomen",
        size: (1664, 944),
        points: &[
            ("Right kidney", 311, 251),
            ("Psoas major", 364, 275),
            ("Vertebral body", 434, 276),
            ("Rectus abdominis", 367, 72),
        ],
        guide: "Find the paired psoas muscles beside the lumbar vertebra. The lower pole of the right kidney is visible just lateral to the right psoas.",
    },
    Plate {
        id: 1950,
        region: "Thighs",
        size: (1344, 848),
        points: &[
            ("Femur", 155, 209),
            ("Quadriceps", 130, 132),
            ("Adductors", 251, 203),
            ("Gluteus maximus", 166, 331),
        ],
        guide: "Use the femur as a reference. Look anteriorly for the quadriceps and toward the midline for the adductor muscles.",
    },
    Plate {
        id: 2300,
        region: "Knees",
        size: (1216, 576),
        points: &[
            ("Patella", 106, 61),
            ("Distal femur", 117, 121),
            ("Gastrocnemius", 148, 212),
        ],
        guide: "Trace the smooth joint surface between the patella and the distal femur. The heads of the gastrocnemius lie behind the femoral condyles.",
    },
    Plate {
        id: 2825,
        region: "Feet",
        size: (1344, 608),
        points: &[
            ("First metatarsal", 122, 115),
            ("Third metatarsal", 65, 150),
            ("Plantar muscles", 95, 183),
        ],
        guide: "Start at the large first metatarsal on the inner side of the foot. Follow the smaller metatarsals outward, then look beneath them for the plantar muscles.",
    },
];
