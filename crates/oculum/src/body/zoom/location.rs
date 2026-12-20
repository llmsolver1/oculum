//! Spatial context retained across changes of scale. Field coordinates are in
//! the patient's view of the right eye; the paired retinal map uses the same
//! axes, so retinal position is the negative of the field vector.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Field {
    #[default]
    UpperRight,
    UpperLeft,
    LowerRight,
    LowerLeft,
}

impl Field {
    pub fn from_row(i: usize) -> Option<Self> {
        [
            Self::UpperRight,
            Self::UpperLeft,
            Self::LowerRight,
            Self::LowerLeft,
        ]
        .get(i)
        .copied()
    }

    pub fn signs(self) -> [f32; 2] {
        match self {
            Self::UpperRight => [1., 1.],
            Self::UpperLeft => [-1., 1.],
            Self::LowerRight => [1., -1.],
            Self::LowerLeft => [-1., -1.],
        }
    }

    pub fn field(self) -> &'static str {
        match self {
            Self::UpperRight => "Upper right",
            Self::UpperLeft => "Upper left",
            Self::LowerRight => "Lower right",
            Self::LowerLeft => "Lower left",
        }
    }

    pub fn retina(self) -> &'static str {
        match self {
            Self::UpperRight => "Inferonasal",
            Self::UpperLeft => "Inferotemporal",
            Self::LowerRight => "Superonasal",
            Self::LowerLeft => "Superotemporal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Site {
    Field,
    Globe,
    Vitreous,
    RightFundus,
    LeftFundus,
    Macula,
    Retina,
    Ganglion,
    Plexus,
    Middle,
    Synapse,
    Outer,
    Segment,
    Nerve,
    Chiasm,
    Pathway,
    Cortex,
    Assay,
}

impl Site {
    pub fn name(self) -> &'static str {
        match self {
            Self::Field => "Visual field",
            Self::Globe => "Globe",
            Self::Vitreous => "Vitreous",
            Self::RightFundus => "Right fundus",
            Self::LeftFundus => "Left fundus",
            Self::Macula => "Macula",
            Self::Retina => "Retinal layers",
            Self::Ganglion => "Ganglion cells",
            Self::Plexus => "Capillary bed",
            Self::Middle => "Middle retina",
            Self::Synapse => "Rod terminal",
            Self::Outer => "Outer retina",
            Self::Segment => "Rod outer segment",
            Self::Nerve => "Optic nerve",
            Self::Chiasm => "Optic chiasm",
            Self::Pathway => "Visual pathway",
            Self::Cortex => "Visual cortex",
            Self::Assay => "Immune evidence",
        }
    }

    pub fn layer(self) -> Option<usize> {
        match self {
            Self::Ganglion => Some(0),
            Self::Plexus => Some(1),
            Self::Middle => Some(2),
            Self::Synapse => Some(3),
            Self::Outer => Some(4),
            Self::Segment => Some(5),
            _ => None,
        }
    }
}
