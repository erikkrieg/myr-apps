use crate::{physarum::Pattern, space::photons::Pattern as Beams};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Physarum(Pattern),
    Galaxies { head_on: bool },
    Tidal { shower: bool },
    Lensing { pair: bool },
    Photons(Beams),
    Disk { companion: bool },
    Binary { inspiral: bool },
    Supernova { bipolar: bool },
    Planets { single: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Paint,
    Orbit,
    Launch,
    Disturb,
    Lens,
    Source,
    Remove,
    Beam,
    Emitter,
    Gas,
    Companion,
    Cluster,
    Merge,
    Nucleus,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Self::Paint => "Paint trails",
            Self::Orbit => "Orbit camera",
            Self::Launch => "Launch star",
            Self::Disturb => "Disturb",
            Self::Lens => "Add lens",
            Self::Source => "Light source",
            Self::Remove => "Remove lens",
            Self::Beam => "Fire beam",
            Self::Emitter => "Set emitter",
            Self::Gas => "Inject gas",
            Self::Companion => "Companion",
            Self::Cluster => "Add cluster",
            Self::Merge => "Merge",
            Self::Nucleus => "Seed planet",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Paint => "Drag to paint",
            Self::Orbit => "Drag to orbit",
            Self::Launch => "Click to launch · drag to aim",
            Self::Disturb => "Drag to stir",
            Self::Lens => "Click to add · drag · scroll for mass",
            Self::Source => "Drag a light behind the lens",
            Self::Remove => "Click a lens to remove it",
            Self::Beam => "Hold to fire · drag to aim",
            Self::Emitter => "Drag to place a steady beam",
            Self::Gas => "Click for gas · drag to stir",
            Self::Companion => "Click to place a donor star",
            Self::Cluster => "Click to add a star cluster",
            Self::Merge => "Click to start the merger",
            Self::Nucleus => "Click a dust lane to seed a planet",
        }
    }
}

impl Scene {
    pub const ALL: [Self; 9] = [
        Self::Physarum(Pattern::Veins),
        Self::Galaxies { head_on: false },
        Self::Tidal { shower: true },
        Self::Lensing { pair: false },
        Self::Photons(Beams::Sweep),
        Self::Disk { companion: false },
        Self::Binary { inspiral: false },
        Self::Supernova { bipolar: false },
        Self::Planets { single: false },
    ];

    pub fn same_kind(self, other: Scene) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Physarum(_) => "physarum",
            Self::Galaxies { .. } => "galaxies",
            Self::Tidal { .. } => "tidal",
            Self::Lensing { .. } => "lensing",
            Self::Photons(_) => "photons",
            Self::Disk { .. } => "disk",
            Self::Binary { .. } => "binary",
            Self::Supernova { .. } => "supernova",
            Self::Planets { .. } => "planets",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Physarum(_) => "Physarum 2D",
            Self::Galaxies { .. } => "Galaxies 3D",
            Self::Tidal { .. } => "Tidal disruption 2D",
            Self::Lensing { .. } => "Lensing 3D",
            Self::Photons(_) => "Photon lab 2D",
            Self::Disk { .. } => "Accretion disk 3D",
            Self::Binary { .. } => "Binary holes 3D",
            Self::Supernova { .. } => "Supernova 3D",
            Self::Planets { .. } => "Planet formation 3D",
        }
    }

    pub fn compact_title(self) -> &'static str {
        match self {
            Self::Tidal { .. } => "Tidal 2D",
            Self::Disk { .. } => "Disk 3D",
            Self::Binary { .. } => "Binary 3D",
            Self::Photons(_) => "Photons 2D",
            Self::Planets { .. } => "Planets 3D",
            _ => self.title(),
        }
    }

    pub fn noun(self) -> &'static str {
        match self {
            Self::Physarum(_) => "agents",
            Self::Galaxies { .. } | Self::Lensing { .. } => "stars",
            Self::Photons(_) => "samples",
            Self::Tidal { .. } => "particle slots",
            Self::Planets { .. } => "grains",
            _ => "particles",
        }
    }

    pub fn presets(self) -> &'static [(Self, &'static str)] {
        match self {
            Self::Physarum(_) => &[
                (Self::Physarum(Pattern::Veins), "Veins"),
                (Self::Physarum(Pattern::Bloom), "Bloom"),
                (Self::Physarum(Pattern::Foam), "Foam"),
                (Self::Physarum(Pattern::Currents), "Currents"),
            ],
            Self::Galaxies { .. } => &[
                (Self::Galaxies { head_on: false }, "Flyby"),
                (Self::Galaxies { head_on: true }, "Head-on"),
            ],
            Self::Tidal { .. } => &[
                (Self::Tidal { shower: true }, "Starfall"),
                (Self::Tidal { shower: false }, "Single pass"),
            ],
            Self::Lensing { .. } => &[
                (Self::Lensing { pair: false }, "Alignment"),
                (Self::Lensing { pair: true }, "Twin lenses"),
            ],
            Self::Photons(_) => &[
                (Self::Photons(Beams::Sweep), "Sweep"),
                (Self::Photons(Beams::Crossfire), "Crossfire"),
                (Self::Photons(Beams::Manual), "Manual"),
            ],
            Self::Disk { .. } => &[
                (Self::Disk { companion: false }, "Hot disk"),
                (Self::Disk { companion: true }, "Mass transfer"),
            ],
            Self::Binary { .. } => &[
                (Self::Binary { inspiral: false }, "Orbit"),
                (Self::Binary { inspiral: true }, "Inspiral"),
            ],
            Self::Supernova { .. } => &[
                (Self::Supernova { bipolar: false }, "Shell"),
                (Self::Supernova { bipolar: true }, "Bipolar"),
            ],
            Self::Planets { .. } => &[
                (Self::Planets { single: false }, "Nursery"),
                (Self::Planets { single: true }, "Single seed"),
            ],
        }
    }

    pub fn preset(self) -> &'static str {
        self.presets()
            .iter()
            .find(|(scene, _)| *scene == self)
            .unwrap()
            .1
    }

    pub fn tools(self) -> &'static [Tool] {
        use Tool::*;
        match self {
            Self::Physarum(_) => &[Paint],
            Self::Galaxies { .. } | Self::Supernova { .. } => &[Orbit],
            Self::Planets { .. } => &[Nucleus, Orbit],
            Self::Tidal { .. } => &[Launch, Disturb],
            Self::Lensing { .. } => &[Lens, Source, Remove, Orbit],
            Self::Photons(_) => &[Beam, Emitter],
            Self::Disk { .. } => &[Gas, Disturb, Companion, Orbit],
            Self::Binary { .. } => &[Cluster, Disturb, Merge, Orbit],
        }
    }

    pub fn has_camera(self) -> bool {
        self.tools().contains(&Tool::Orbit)
    }
}
