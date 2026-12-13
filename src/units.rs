//! The one units API (ADR 0007 and 0016, docs/units.md). Fluidcraft stores
//! and computes in SI (temperatures in kelvin); a unit only changes what is
//! shown and typed. This module holds the study's [`UnitSystem`], the
//! [`Quantity`] kinds with the unit each starts in, every [`Unit`] with its
//! conversion (`to_si`, `from_si`) and formatting (`format`, [`significant`]),
//! and the typed length and temperature units most fields use.
use serde::{Deserialize, Serialize};

/// The unit temperatures are shown and typed in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemperatureUnit {
    Kelvin,
    #[default]
    Celsius,
    Fahrenheit,
}

impl TemperatureUnit {
    /// Every unit, in the order Preferences and the Physics quick selector
    /// list them: °C first (the default), then K, then °F.
    pub const ALL: [TemperatureUnit; 3] = [Self::Celsius, Self::Kelvin, Self::Fahrenheit];

    /// The symbol shown after a value: "K", "°C" or "°F".
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Kelvin => "K",
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
        }
    }

    /// The name shown in Preferences.
    pub fn label(self) -> &'static str {
        match self {
            Self::Kelvin => "Kelvin (K)",
            Self::Celsius => "Celsius (°C)",
            Self::Fahrenheit => "Fahrenheit (°F)",
        }
    }

    /// A temperature in kelvin, in this unit.
    pub fn from_kelvin(self, kelvin: f64) -> f64 {
        match self {
            Self::Kelvin => kelvin,
            Self::Celsius => kelvin - 273.15,
            Self::Fahrenheit => (kelvin - 273.15) * 9.0 / 5.0 + 32.0,
        }
    }

    /// A temperature in kelvin, written in this unit with `decimals` places:
    /// "20.0 °C", "293.15 K".
    pub fn format(self, kelvin: f64, decimals: usize) -> String {
        let value = self.from_kelvin(kelvin);
        // Never show "-0.0".
        let value = if value.abs() < 0.5 * 10f64.powi(-(decimals as i32)) {
            0.0
        } else {
            value
        };
        format!("{value:.decimals$} {}", self.symbol())
    }

    /// A temperature in this unit, in kelvin, never below absolute zero
    /// (0 K): every value typed in any unit passes through here, so no case
    /// can hold a temperature below it. Not a number gives 0 K too.
    pub fn to_kelvin(self, value: f64) -> f64 {
        let kelvin = match self {
            Self::Kelvin => value,
            Self::Celsius => value + 273.15,
            Self::Fahrenheit => (value - 32.0) * 5.0 / 9.0 + 273.15,
        };
        if kelvin.is_nan() {
            0.0
        } else {
            kelvin.max(0.0)
        }
    }

    /// Absolute zero in this unit: the lowest value a temperature field may
    /// offer (0 K, -273.15 °C, -459.67 °F).
    pub fn absolute_zero(self) -> f64 {
        self.from_kelvin(0.0)
    }

    /// The temperature unit `unit` is, if it is one.
    pub fn of(unit: Unit) -> Option<Self> {
        Self::ALL.into_iter().find(|t| Unit::from(*t) == unit)
    }
}

/// The unit lengths are shown and typed in: the study's **Unit system**'s
/// length unit, or a field's own. Lengths are stored in metres; millimetres
/// is the default (ADR 0016).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LengthUnit {
    #[default]
    Millimetre,
    Centimetre,
    Metre,
    Foot,
    Inch,
}

impl LengthUnit {
    /// Every unit, in the order menus list them.
    pub const ALL: [LengthUnit; 5] = [
        Self::Millimetre,
        Self::Centimetre,
        Self::Metre,
        Self::Foot,
        Self::Inch,
    ];

    /// The symbol shown after a value and in a label: "mm", "cm", "m", "in".
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Millimetre => "mm",
            Self::Centimetre => "cm",
            Self::Metre => "m",
            Self::Foot => "ft",
            Self::Inch => "in",
        }
    }

    /// The length of one of this unit, in metres.
    pub fn metres(self) -> f64 {
        match self {
            Self::Millimetre => 0.001,
            Self::Centimetre => 0.01,
            Self::Metre => 1.0,
            Self::Foot => FOOT,
            Self::Inch => INCH,
        }
    }

    /// The unit whose length in metres is `scale` (a model-units scale, often
    /// held as `f32`), if any.
    pub fn from_scale(scale: f64) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|unit| (unit.metres() - scale).abs() <= 1e-6 * unit.metres())
    }

    /// A length in metres, in this unit.
    pub fn from_metres(self, metres: f64) -> f64 {
        metres / self.metres()
    }

    /// A length in this unit, in metres.
    pub fn to_metres(self, value: f64) -> f64 {
        value * self.metres()
    }

    /// Decimal places that suit a model-sized value in this unit: 2 for mm,
    /// 3 for cm and in, 4 for m and ft.
    pub fn decimals(self) -> usize {
        match self {
            Self::Millimetre => 2,
            Self::Centimetre | Self::Inch => 3,
            Self::Metre | Self::Foot => 4,
        }
    }

    /// `decimals` places for a value in metres, kept for this unit: 6 places
    /// in metres are 3 in millimetres and 5 in inches. Never below 0.
    pub fn decimals_for(self, metre_decimals: usize) -> usize {
        let shift = (-self.metres().log10()).round() as i64;
        (metre_decimals as i64 - shift).max(0) as usize
    }

    /// A step of `metres` in this unit, rounded to a power of ten so arrow
    /// keys and dragging move by round values (0.01 m is 10 mm, 1 cm, 0.01 m
    /// and 0.1 in).
    pub fn step(self, metres: f64) -> f64 {
        10f64.powf(self.from_metres(metres).log10().floor())
    }

    /// A length in metres, written in this unit with `decimals` places:
    /// "10.00 mm", "0.0100 m".
    pub fn format(self, metres: f64, decimals: usize) -> String {
        let value = self.from_metres(metres);
        let value = if value.abs() < 0.5 * 10f64.powi(-(decimals as i32)) {
            0.0
        } else {
            value
        };
        format!("{value:.decimals$} {}", self.symbol())
    }

    /// A label for a length field: `name [mm]`.
    pub fn label(self, name: &str) -> String {
        format!("{name} [{}]", self.symbol())
    }
}

/// A study's **Unit system** (CONTEXT.md, ADR 0007 and 0016), named by its
/// length unit. It decides the unit each quantity starts in (docs/units.md).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum UnitSystem {
    /// The default. Preferences from before #148 said "si".
    #[default]
    #[serde(rename = "mm", alias = "si")]
    Millimetre,
    #[serde(rename = "cm")]
    Centimetre,
    #[serde(rename = "m")]
    Metre,
    #[serde(rename = "ft")]
    Foot,
    /// Inches. The bundled temperatures of the old "in_f"/"in_c" variants
    /// (#315) are not carried by the value: the load boundaries migrate
    /// them to the study's or the preference's separate temperature.
    /// Preferences from before #148 said "us".
    #[serde(rename = "in", alias = "in_f", alias = "in_c", alias = "us")]
    Inch,
}

impl UnitSystem {
    /// Every system, in the order menus and Preferences list them.
    pub const ALL: [UnitSystem; 5] = [
        Self::Millimetre,
        Self::Centimetre,
        Self::Metre,
        Self::Foot,
        Self::Inch,
    ];

    /// The name shown in menus: "mm", "cm", "metre", "foot", "inch".
    /// Temperature is no part of it (#315).
    pub fn label(self) -> &'static str {
        match self {
            Self::Millimetre => "mm",
            Self::Centimetre => "cm",
            Self::Metre => "metre",
            Self::Foot => "foot",
            Self::Inch => "inch",
        }
    }

    /// The system's length unit.
    pub fn length(self) -> LengthUnit {
        match self {
            Self::Millimetre => LengthUnit::Millimetre,
            Self::Centimetre => LengthUnit::Centimetre,
            Self::Metre => LengthUnit::Metre,
            Self::Foot => LengthUnit::Foot,
            Self::Inch => LengthUnit::Inch,
        }
    }

    /// The system a length unit names. Temperature is separate (#315):
    /// the caller that knows it (a study or a preference) keeps it beside
    /// the system.
    pub fn from_length(length: LengthUnit) -> Self {
        match length {
            LengthUnit::Millimetre => Self::Millimetre,
            LengthUnit::Centimetre => Self::Centimetre,
            LengthUnit::Metre => Self::Metre,
            LengthUnit::Foot => Self::Foot,
            LengthUnit::Inch => Self::Inch,
        }
    }

    /// A new study's system for a model file that states `length`
    /// (ADR 0007): the user's Startup length units `startup` when they have
    /// that length unit (so inch stays inch), else the system `length`
    /// names. Temperature is not part of it (#315).
    pub fn for_stated_length(length: LengthUnit, startup: Self) -> Self {
        if startup.length() == length {
            startup
        } else {
            Self::from_length(length)
        }
    }

    /// Whether the system uses US customary units (foot and inch).
    pub fn customary(self) -> bool {
        matches!(self, Self::Foot | Self::Inch)
    }
}

/// What every length of the study is multiplied by when its model's numbers
/// are read in units of `to` metres instead of `from` and the setup is
/// resized with the model (Model unit…; CONTEXT.md, **Unit system**): the
/// ratio of the two length units when both are units Fluidcraft offers, so
/// mm → in is exactly 25.4, else the ratio of the scales.
pub fn resize_factor(from: f64, to: f64) -> f64 {
    match (LengthUnit::from_scale(from), LengthUnit::from_scale(to)) {
        (Some(from), Some(to)) => to.metres() / from.metres(),
        _ => to / from,
    }
}

/// Whether the scenario's fluid is a gas or a liquid: in the foot and inch
/// systems pressure and volume flow follow it (docs/units.md).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Gas,
    /// Water, the default fluid, is a liquid.
    #[default]
    Liquid,
}

/// A kind of value, one row of the table in docs/units.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quantity {
    Length,
    Velocity,
    /// Gage or absolute: the field's label says which, never the symbol.
    Pressure,
    VolumeFlow,
    MassFlow,
    Temperature,
    TemperatureDifference,
    Density,
    DynamicViscosity,
    KinematicViscosity,
    TurbulentKineticEnergy,
    SpecificDissipationRate,
    TurbulenceIntensity,
    TurbulenceLengthScale,
    Force,
    Moment,
    Area,
    Volume,
    RotationalSpeed,
    Gravity,
    WallShearStress,
    HeatFlux,
    TotalHeat,
    FilmCoefficient,
    ThermalConductivity,
    SpecificHeat,
    /// y+ and Reynolds number.
    Dimensionless,
}

impl Quantity {
    /// Every quantity, in the order of docs/units.md.
    pub const ALL: [Quantity; 27] = [
        Self::Length,
        Self::Velocity,
        Self::Pressure,
        Self::VolumeFlow,
        Self::MassFlow,
        Self::Temperature,
        Self::TemperatureDifference,
        Self::Density,
        Self::DynamicViscosity,
        Self::KinematicViscosity,
        Self::TurbulentKineticEnergy,
        Self::SpecificDissipationRate,
        Self::TurbulenceIntensity,
        Self::TurbulenceLengthScale,
        Self::Force,
        Self::Moment,
        Self::Area,
        Self::Volume,
        Self::RotationalSpeed,
        Self::Gravity,
        Self::WallShearStress,
        Self::HeatFlux,
        Self::TotalHeat,
        Self::FilmCoefficient,
        Self::ThermalConductivity,
        Self::SpecificHeat,
        Self::Dimensionless,
    ];

    /// The input quantities Preferences → Units lists under Default setup
    /// units (CONTEXT.md, **Default units**, less voltage and current, which
    /// have no fields or table row yet).
    pub const SETUP: [Quantity; 9] = [
        Self::Velocity,
        Self::Pressure,
        Self::Temperature,
        Self::MassFlow,
        Self::VolumeFlow,
        Self::RotationalSpeed,
        Self::HeatFlux,
        Self::TotalHeat,
        Self::FilmCoefficient,
    ];

    /// The result quantities Preferences → Units lists under Scalar results
    /// default units: those a result legend can show.
    pub const RESULTS: [Quantity; 7] = [
        Self::Velocity,
        Self::Pressure,
        Self::Temperature,
        Self::TurbulentKineticEnergy,
        Self::SpecificDissipationRate,
        Self::KinematicViscosity,
        Self::WallShearStress,
    ];

    /// The quantity's name in docs/units.md's table (and in Preferences).
    pub fn table_name(self) -> &'static str {
        match self {
            Self::Length => "Length",
            Self::Velocity => "Velocity",
            Self::Pressure => "Pressure",
            Self::VolumeFlow => "Volume flow rate",
            Self::MassFlow => "Mass flow rate",
            Self::Temperature => "Temperature",
            Self::TemperatureDifference => "Temperature difference",
            Self::Density => "Density",
            Self::DynamicViscosity => "Dynamic viscosity",
            Self::KinematicViscosity => "Kinematic viscosity",
            Self::TurbulentKineticEnergy => "Turbulent kinetic energy",
            Self::SpecificDissipationRate => "Specific dissipation rate",
            Self::TurbulenceIntensity => "Turbulence intensity",
            Self::TurbulenceLengthScale => "Turbulence length scale",
            Self::Force => "Force",
            Self::Moment => "Moment",
            Self::Area => "Area",
            Self::Volume => "Volume",
            Self::RotationalSpeed => "Rotational speed",
            Self::Gravity => "Gravity",
            Self::WallShearStress => "Wall shear stress",
            Self::HeatFlux => "Heat flux",
            Self::TotalHeat => "Total heat",
            Self::FilmCoefficient => "Film coefficient",
            Self::ThermalConductivity => "Thermal conductivity",
            Self::SpecificHeat => "Specific heat",
            Self::Dimensionless => "y+, Reynolds number",
        }
    }

    /// The quantity whose units this one uses: a turbulence length scale
    /// is a length, wall shear stress is in pressure units.
    pub fn base(self) -> Quantity {
        match self {
            Self::TurbulenceLengthScale => Self::Length,
            Self::WallShearStress => Self::Pressure,
            other => other,
        }
    }

    /// The units a field of this quantity offers, its defaults in every
    /// system first, then those docs/units.md lists as also offered.
    pub fn units(self) -> Vec<Unit> {
        use Unit::*;
        match self.base() {
            Self::Length => vec![Millimetre, Centimetre, Metre, Foot, Inch],
            // ADR 0007: mm/s stays available per field.
            Self::Velocity => vec![MetrePerSecond, MillimetrePerSecond],
            Self::Pressure => vec![Pascal, InchOfWater, Psi, Kilopascal, Bar],
            Self::VolumeFlow => vec![
                LitrePerMinute,
                CubicMetrePerSecond,
                CubicFootPerMinute,
                GallonPerMinute,
                LitrePerSecond,
                CubicMetrePerHour,
            ],
            Self::MassFlow => vec![
                GramPerSecond,
                KilogramPerSecond,
                PoundPerSecond,
                KilogramPerMinute,
                KilogramPerHour,
                PoundPerMinute,
                PoundPerHour,
            ],
            // Kelvin stays selectable, as it was before #148.
            Self::Temperature => vec![Celsius, Fahrenheit, Kelvin],
            Self::TemperatureDifference => vec![KelvinDifference, FahrenheitDifference],
            Self::Density => vec![KilogramPerCubicMetre, PoundPerCubicFoot, PoundPerCubicInch],
            Self::DynamicViscosity => vec![MillipascalSecond, Centipoise, PascalSecond],
            Self::KinematicViscosity => vec![
                SquareMillimetrePerSecond,
                SquareMetrePerSecond,
                SquareFootPerSecond,
                SquareInchPerSecond,
            ],
            Self::TurbulentKineticEnergy => vec![SquareMetrePerSecondSquared],
            Self::SpecificDissipationRate => vec![PerSecond],
            Self::TurbulenceIntensity => vec![Percent],
            Self::Force => vec![Newton, PoundForce],
            Self::Moment => vec![NewtonMetre, PoundForceFoot, PoundForceInch],
            Self::Area => vec![
                SquareMillimetre,
                SquareCentimetre,
                SquareMetre,
                SquareFoot,
                SquareInch,
            ],
            Self::Volume => vec![
                CubicMillimetre,
                CubicCentimetre,
                CubicMetre,
                CubicFoot,
                CubicInch,
                Litre,
            ],
            Self::RotationalSpeed => vec![RevolutionPerMinute, RadianPerSecond],
            Self::Gravity => vec![MetrePerSecondSquared],
            Self::HeatFlux => vec![
                WattPerSquareMetre,
                BtuPerHourSquareFoot,
                BtuPerSecondSquareInch,
                WattPerSquareInch,
            ],
            Self::TotalHeat => vec![Watt, BtuPerHour, BtuPerSecond],
            Self::FilmCoefficient => vec![
                WattPerSquareMetreKelvin,
                BtuPerHourSquareFootFahrenheit,
                BtuPerSecondSquareInchFahrenheit,
                WattPerSquareInchKelvin,
            ],
            Self::ThermalConductivity => vec![
                WattPerMetreKelvin,
                BtuPerHourFootFahrenheit,
                BtuPerSecondInchFahrenheit,
            ],
            Self::SpecificHeat => vec![JoulePerKilogramKelvin, BtuPerPoundFahrenheit],
            Self::Dimensionless => vec![NoUnit],
            Self::TurbulenceLengthScale | Self::WallShearStress => unreachable!("a base quantity"),
        }
    }

    /// The unit this quantity starts in, for `system` and a fluid of
    /// `phase`: the table in docs/units.md.
    /// The system's default unit for `self`. Temperature is separate
    /// (#315): the temperature rows and the inch Btu-versus-Watt rows read
    /// `temperature`, the study's or the preference's independent choice.
    pub fn default_unit(
        self,
        system: UnitSystem,
        phase: Phase,
        temperature: TemperatureUnit,
    ) -> Unit {
        use Unit::*;
        use UnitSystem as S;
        let gas = phase == Phase::Gas;
        match (self.base(), system) {
            (Self::Length, system) => system.length().into(),
            (Self::Velocity, _) => MetrePerSecond,
            (Self::Pressure, s) if s.customary() => {
                if gas {
                    InchOfWater
                } else {
                    Psi
                }
            }
            (Self::Pressure, _) => Pascal,
            (Self::VolumeFlow, S::Millimetre | S::Centimetre) => LitrePerMinute,
            (Self::VolumeFlow, S::Metre) => CubicMetrePerSecond,
            (Self::VolumeFlow, _) => {
                if gas {
                    CubicFootPerMinute
                } else {
                    GallonPerMinute
                }
            }
            (Self::MassFlow, S::Millimetre | S::Centimetre) => GramPerSecond,
            (Self::MassFlow, S::Metre) => KilogramPerSecond,
            (Self::MassFlow, _) => PoundPerSecond,
            (Self::Temperature, _) => match temperature {
                TemperatureUnit::Fahrenheit => Fahrenheit,
                TemperatureUnit::Kelvin => Kelvin,
                TemperatureUnit::Celsius => Celsius,
            },
            (Self::TemperatureDifference, _) => {
                if temperature == TemperatureUnit::Fahrenheit {
                    FahrenheitDifference
                } else {
                    KelvinDifference
                }
            }
            (Self::Density, S::Foot) => PoundPerCubicFoot,
            (Self::Density, S::Inch) => PoundPerCubicInch,
            (Self::Density, _) => KilogramPerCubicMetre,
            (Self::DynamicViscosity, s) if s.customary() => Centipoise,
            (Self::DynamicViscosity, _) => MillipascalSecond,
            (Self::KinematicViscosity, S::Millimetre | S::Centimetre) => SquareMillimetrePerSecond,
            (Self::KinematicViscosity, S::Metre) => SquareMetrePerSecond,
            (Self::KinematicViscosity, S::Foot) => SquareFootPerSecond,
            (Self::KinematicViscosity, _) => SquareInchPerSecond,
            (Self::TurbulentKineticEnergy, _) => SquareMetrePerSecondSquared,
            (Self::SpecificDissipationRate, _) => PerSecond,
            (Self::TurbulenceIntensity, _) => Percent,
            (Self::Force, s) if s.customary() => PoundForce,
            (Self::Force, _) => Newton,
            (Self::Moment, S::Foot) => PoundForceFoot,
            (Self::Moment, S::Inch) => PoundForceInch,
            (Self::Moment, _) => NewtonMetre,
            (Self::Area, S::Millimetre) => SquareMillimetre,
            (Self::Area, S::Centimetre) => SquareCentimetre,
            (Self::Area, S::Metre) => SquareMetre,
            (Self::Area, S::Foot) => SquareFoot,
            (Self::Area, _) => SquareInch,
            (Self::Volume, S::Millimetre) => CubicMillimetre,
            (Self::Volume, S::Centimetre) => CubicCentimetre,
            (Self::Volume, S::Metre) => CubicMetre,
            (Self::Volume, S::Foot) => CubicFoot,
            (Self::Volume, _) => CubicInch,
            (Self::RotationalSpeed, _) => RevolutionPerMinute,
            (Self::Gravity, _) => MetrePerSecondSquared,
            (Self::HeatFlux, S::Foot) => BtuPerHourSquareFoot,
            (Self::HeatFlux, S::Inch) if temperature == TemperatureUnit::Fahrenheit => {
                BtuPerSecondSquareInch
            }
            (Self::HeatFlux, S::Inch) => WattPerSquareInch,
            (Self::HeatFlux, _) => WattPerSquareMetre,
            (Self::TotalHeat, S::Foot) => BtuPerHour,
            (Self::TotalHeat, S::Inch) if temperature == TemperatureUnit::Fahrenheit => {
                BtuPerSecond
            }
            (Self::TotalHeat, _) => Watt,
            (Self::FilmCoefficient, S::Foot) => BtuPerHourSquareFootFahrenheit,
            (Self::FilmCoefficient, S::Inch) if temperature == TemperatureUnit::Fahrenheit => {
                BtuPerSecondSquareInchFahrenheit
            }
            (Self::FilmCoefficient, S::Inch) => WattPerSquareInchKelvin,
            (Self::FilmCoefficient, _) => WattPerSquareMetreKelvin,
            (Self::ThermalConductivity, S::Foot) => BtuPerHourFootFahrenheit,
            (Self::ThermalConductivity, S::Inch) if temperature == TemperatureUnit::Fahrenheit => {
                BtuPerSecondInchFahrenheit
            }
            (Self::ThermalConductivity, _) => WattPerMetreKelvin,
            (Self::SpecificHeat, S::Foot) => BtuPerPoundFahrenheit,
            (Self::SpecificHeat, S::Inch) if temperature == TemperatureUnit::Fahrenheit => {
                BtuPerPoundFahrenheit
            }
            (Self::SpecificHeat, _) => JoulePerKilogramKelvin,
            (Self::Dimensionless, _) => NoUnit,
            (Self::TurbulenceLengthScale | Self::WallShearStress, _) => {
                unreachable!("a base quantity")
            }
        }
    }
}

// Exact definitions (NIST SP 811, Appendix B): the international inch and
// foot, the avoirdupois pound, the standard acceleration of gravity, the US
// gallon and the International Table Btu; the conventional inch of water.
const INCH: f64 = 0.0254;
const FOOT: f64 = 0.3048;
const POUND: f64 = 0.453_592_37;
/// Standard acceleration of gravity, m/s².
const STANDARD_GRAVITY: f64 = 9.806_65;
const POUND_FORCE: f64 = POUND * STANDARD_GRAVITY;
const GALLON: f64 = 231.0 * INCH * INCH * INCH;
const BTU: f64 = 1_055.055_852_62;
/// The conventional inch of water: an inch of water at 1000 kg/m³ under
/// standard gravity (about 249.0889 Pa).
const INCH_OF_WATER: f64 = INCH * 1000.0 * STANDARD_GRAVITY;
/// One kelvin in degrees Fahrenheit.
const RANKINE: f64 = 5.0 / 9.0;

/// One unit a value can be shown and typed in. Values are always stored in
/// SI (temperatures in kelvin, intensities as fractions, rotational speed
/// in rad/s); a unit only converts what is shown and typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Millimetre,
    Centimetre,
    Metre,
    Foot,
    Inch,
    MetrePerSecond,
    MillimetrePerSecond,
    Pascal,
    Kilopascal,
    Bar,
    InchOfWater,
    Psi,
    LitrePerMinute,
    LitrePerSecond,
    CubicMetrePerHour,
    CubicMetrePerSecond,
    CubicFootPerMinute,
    GallonPerMinute,
    GramPerSecond,
    KilogramPerSecond,
    PoundPerSecond,
    KilogramPerMinute,
    KilogramPerHour,
    PoundPerMinute,
    PoundPerHour,
    Celsius,
    Kelvin,
    Fahrenheit,
    KelvinDifference,
    FahrenheitDifference,
    KilogramPerCubicMetre,
    PoundPerCubicFoot,
    PoundPerCubicInch,
    MillipascalSecond,
    Centipoise,
    PascalSecond,
    SquareMillimetrePerSecond,
    SquareMetrePerSecond,
    SquareFootPerSecond,
    SquareInchPerSecond,
    SquareMetrePerSecondSquared,
    PerSecond,
    Percent,
    Newton,
    PoundForce,
    NewtonMetre,
    PoundForceFoot,
    PoundForceInch,
    SquareMillimetre,
    SquareCentimetre,
    SquareMetre,
    SquareFoot,
    SquareInch,
    CubicMillimetre,
    CubicCentimetre,
    CubicMetre,
    CubicFoot,
    CubicInch,
    Litre,
    RevolutionPerMinute,
    RadianPerSecond,
    MetrePerSecondSquared,
    WattPerSquareMetre,
    BtuPerHourSquareFoot,
    BtuPerSecondSquareInch,
    WattPerSquareInch,
    Watt,
    BtuPerHour,
    BtuPerSecond,
    WattPerSquareMetreKelvin,
    BtuPerHourSquareFootFahrenheit,
    BtuPerSecondSquareInchFahrenheit,
    WattPerSquareInchKelvin,
    WattPerMetreKelvin,
    BtuPerHourFootFahrenheit,
    BtuPerSecondInchFahrenheit,
    JoulePerKilogramKelvin,
    BtuPerPoundFahrenheit,
    NoUnit,
}

impl Unit {
    /// The symbol written after a value. Gage or absolute is never part of
    /// it (NIST SP 811 §7.4): the field's label says which.
    pub fn symbol(self) -> &'static str {
        use Unit::*;
        match self {
            Millimetre => "mm",
            Centimetre => "cm",
            Metre => "m",
            Foot => "ft",
            Inch => "in",
            MetrePerSecond => "m/s",
            MillimetrePerSecond => "mm/s",
            Pascal => "Pa",
            Kilopascal => "kPa",
            Bar => "bar",
            InchOfWater => "in H₂O",
            Psi => "psi",
            LitrePerMinute => "L/min",
            LitrePerSecond => "L/s",
            CubicMetrePerHour => "m³/h",
            CubicMetrePerSecond => "m³/s",
            CubicFootPerMinute => "cfm",
            GallonPerMinute => "gpm",
            GramPerSecond => "g/s",
            KilogramPerSecond => "kg/s",
            PoundPerSecond => "lb/s",
            KilogramPerMinute => "kg/min",
            KilogramPerHour => "kg/hr",
            PoundPerMinute => "lb/min",
            PoundPerHour => "lb/hr",
            Celsius => "°C",
            Kelvin | KelvinDifference => "K",
            Fahrenheit | FahrenheitDifference => "°F",
            KilogramPerCubicMetre => "kg/m³",
            PoundPerCubicFoot => "lb/ft³",
            PoundPerCubicInch => "lb/in³",
            MillipascalSecond => "mPa·s",
            Centipoise => "cP",
            PascalSecond => "Pa·s",
            SquareMillimetrePerSecond => "mm²/s",
            SquareMetrePerSecond => "m²/s",
            SquareFootPerSecond => "ft²/s",
            SquareInchPerSecond => "in²/s",
            SquareMetrePerSecondSquared => "m²/s²",
            PerSecond => "1/s",
            Percent => "%",
            Newton => "N",
            PoundForce => "lbf",
            NewtonMetre => "N·m",
            PoundForceFoot => "lbf·ft",
            PoundForceInch => "lbf·in",
            SquareMillimetre => "mm²",
            SquareCentimetre => "cm²",
            SquareMetre => "m²",
            SquareFoot => "ft²",
            SquareInch => "in²",
            CubicMillimetre => "mm³",
            CubicCentimetre => "cm³",
            CubicMetre => "m³",
            CubicFoot => "ft³",
            CubicInch => "in³",
            Litre => "L",
            RevolutionPerMinute => "rpm",
            RadianPerSecond => "rad/s",
            MetrePerSecondSquared => "m/s²",
            WattPerSquareMetre => "W/m²",
            BtuPerHourSquareFoot => "Btu/(h·ft²)",
            BtuPerSecondSquareInch => "Btu/(s·in²)",
            WattPerSquareInch => "W/in²",
            Watt => "W",
            BtuPerHour => "Btu/h",
            BtuPerSecond => "Btu/s",
            WattPerSquareMetreKelvin => "W/(m²·K)",
            BtuPerHourSquareFootFahrenheit => "Btu/(h·ft²·°F)",
            BtuPerSecondSquareInchFahrenheit => "Btu/(s·in²·°F)",
            WattPerSquareInchKelvin => "W/(in²·K)",
            WattPerMetreKelvin => "W/(m·K)",
            BtuPerHourFootFahrenheit => "Btu/(h·ft·°F)",
            BtuPerSecondInchFahrenheit => "Btu/(s·in·°F)",
            JoulePerKilogramKelvin => "J/(kg·K)",
            BtuPerPoundFahrenheit => "Btu/(lb·°F)",
            NoUnit => "",
        }
    }

    /// The quantity this unit measures (a base quantity: see
    /// [`Quantity::base`]).
    fn quantity(self) -> Quantity {
        Quantity::ALL
            .into_iter()
            .filter(|q| q.base() == *q)
            .find(|q| q.units().contains(&self))
            .expect("every unit is offered for one quantity")
    }

    /// Whether a value of `quantity` can be shown in this unit.
    pub fn measures(self, quantity: Quantity) -> bool {
        self.quantity() == quantity.base()
    }

    /// One of this unit in SI, and the SI value of this unit's zero.
    fn scale(self) -> (f64, f64) {
        use Unit::*;
        let factor = match self {
            Millimetre => 1e-3,
            Centimetre => 1e-2,
            Metre | MetrePerSecond | Pascal | CubicMetrePerSecond | KilogramPerSecond => 1.0,
            Foot => FOOT,
            Inch => INCH,
            MillimetrePerSecond => 1e-3,
            Kilopascal => 1e3,
            Bar => 1e5,
            InchOfWater => INCH_OF_WATER,
            Psi => POUND_FORCE / (INCH * INCH),
            LitrePerMinute => 1e-3 / 60.0,
            LitrePerSecond => 1e-3,
            CubicMetrePerHour => 1.0 / 3600.0,
            CubicFootPerMinute => FOOT * FOOT * FOOT / 60.0,
            GallonPerMinute => GALLON / 60.0,
            GramPerSecond => 1e-3,
            PoundPerSecond => POUND,
            KilogramPerMinute => 1.0 / 60.0,
            KilogramPerHour => 1.0 / 3600.0,
            PoundPerMinute => POUND / 60.0,
            PoundPerHour => POUND / 3600.0,
            Celsius => return (1.0, 273.15),
            Kelvin | KelvinDifference => 1.0,
            Fahrenheit => return (RANKINE, 273.15 - 32.0 * RANKINE),
            FahrenheitDifference => RANKINE,
            KilogramPerCubicMetre => 1.0,
            PoundPerCubicFoot => POUND / (FOOT * FOOT * FOOT),
            PoundPerCubicInch => POUND / (INCH * INCH * INCH),
            MillipascalSecond | Centipoise => 1e-3,
            PascalSecond => 1.0,
            SquareMillimetrePerSecond => 1e-6,
            SquareMetrePerSecond | SquareMetrePerSecondSquared | PerSecond => 1.0,
            SquareFootPerSecond => FOOT * FOOT,
            SquareInchPerSecond => INCH * INCH,
            Percent => 0.01,
            Newton | NewtonMetre => 1.0,
            PoundForce => POUND_FORCE,
            PoundForceFoot => POUND_FORCE * FOOT,
            PoundForceInch => POUND_FORCE * INCH,
            SquareMillimetre => 1e-6,
            SquareCentimetre => 1e-4,
            SquareMetre | CubicMetre => 1.0,
            SquareFoot => FOOT * FOOT,
            SquareInch => INCH * INCH,
            CubicMillimetre => 1e-9,
            CubicCentimetre => 1e-6,
            CubicFoot => FOOT * FOOT * FOOT,
            CubicInch => INCH * INCH * INCH,
            Litre => 1e-3,
            RevolutionPerMinute => 2.0 * std::f64::consts::PI / 60.0,
            RadianPerSecond | MetrePerSecondSquared => 1.0,
            WattPerSquareMetre | Watt | WattPerSquareMetreKelvin | WattPerMetreKelvin => 1.0,
            BtuPerHourSquareFoot => BTU / 3600.0 / (FOOT * FOOT),
            BtuPerSecondSquareInch => BTU / (INCH * INCH),
            WattPerSquareInch | WattPerSquareInchKelvin => 1.0 / (INCH * INCH),
            BtuPerHour => BTU / 3600.0,
            BtuPerSecond => BTU,
            BtuPerHourSquareFootFahrenheit => BTU / 3600.0 / (FOOT * FOOT) / RANKINE,
            BtuPerSecondSquareInchFahrenheit => BTU / (INCH * INCH) / RANKINE,
            BtuPerHourFootFahrenheit => BTU / 3600.0 / FOOT / RANKINE,
            BtuPerSecondInchFahrenheit => BTU / INCH / RANKINE,
            JoulePerKilogramKelvin => 1.0,
            BtuPerPoundFahrenheit => BTU / POUND / RANKINE,
            NoUnit => 1.0,
        };
        (factor, 0.0)
    }

    /// A value in this unit, in SI.
    pub fn to_si(self, value: f64) -> f64 {
        let (factor, zero) = self.scale();
        value * factor + zero
    }

    /// An SI value, in this unit.
    pub fn from_si(self, si: f64) -> f64 {
        let (factor, zero) = self.scale();
        (si - zero) / factor
    }

    /// An SI value written in this unit with `figures` significant figures
    /// (never dropping whole digits) and a space before the symbol:
    /// "120.0 Pa", "20.0 °C", "5.0 %", "1000" for a value with no unit.
    pub fn format(self, si: f64, figures: usize) -> String {
        let number = significant(self.from_si(si), figures);
        match self.symbol() {
            "" => number,
            symbol => format!("{number} {symbol}"),
        }
    }

    /// "Name: value unit", as a read-only value is shown: the label says
    /// gage or absolute, the symbol never does.
    pub fn labelled(self, name: &str, si: f64, figures: usize) -> String {
        format!("{name}: {}", self.format(si, figures))
    }

    /// Decimal places a typed value in this unit keeps for an SI step of
    /// `si_step`: as many as the step has in this unit, so a converted value
    /// shows no more digits than it justifies (NIST SP 811 App. B.7.2).
    pub fn decimals_for_step(self, si_step: f64) -> usize {
        let step = (self.from_si(si_step) - self.from_si(0.0)).abs();
        if step > 0.0 && step.is_finite() {
            (-step.log10().floor()).max(0.0) as usize
        } else {
            3
        }
    }

    /// A step of `si_step` in this unit, rounded down to a power of ten, so
    /// arrow keys and dragging move by round values.
    pub fn step(self, si_step: f64) -> f64 {
        let step = (self.from_si(si_step) - self.from_si(0.0)).abs();
        if step > 0.0 && step.is_finite() {
            10f64.powf(step.log10().floor())
        } else {
            1.0
        }
    }
}

impl From<LengthUnit> for Unit {
    fn from(unit: LengthUnit) -> Self {
        match unit {
            LengthUnit::Millimetre => Unit::Millimetre,
            LengthUnit::Centimetre => Unit::Centimetre,
            LengthUnit::Metre => Unit::Metre,
            LengthUnit::Foot => Unit::Foot,
            LengthUnit::Inch => Unit::Inch,
        }
    }
}

impl From<TemperatureUnit> for Unit {
    fn from(unit: TemperatureUnit) -> Self {
        match unit {
            TemperatureUnit::Kelvin => Unit::Kelvin,
            TemperatureUnit::Celsius => Unit::Celsius,
            TemperatureUnit::Fahrenheit => Unit::Fahrenheit,
        }
    }
}

/// `value` with `figures` significant figures, never dropping whole
/// digits and never written "-0".
pub fn significant(value: f64, figures: usize) -> String {
    let figures = figures.max(1) as i32;
    if value == 0.0 || !value.is_finite() {
        let decimals = (figures - 1) as usize;
        return if value.is_finite() {
            format!("{:.decimals$}", 0.0)
        } else {
            format!("{value}")
        };
    }
    let magnitude = value.abs().log10().floor() as i32;
    let decimals = (figures - 1 - magnitude).max(0) as usize;
    let text = format!("{value:.decimals$}");
    // A value that rounds to zero is written without its sign.
    if text.starts_with('-') && text[1..].chars().all(|c| c == '0' || c == '.') {
        text[1..].to_string()
    } else {
        text
    }
}

/// A formatted value without trailing zeros: "0.2000 m/s" → "0.2 m/s",
/// "0.000 Pa" → "0 Pa"; an exponent is kept as it is.
pub fn trim_zeros(text: String) -> String {
    let (number, unit) = text.split_once(' ').unwrap_or((&text, ""));
    if !number.contains('.') || number.contains(['e', 'E']) {
        return text;
    }
    let number = number.trim_end_matches('0').trim_end_matches('.');
    let number = if number == "-0" { "0" } else { number };
    if unit.is_empty() {
        number.to_owned()
    } else {
        format!("{number} {unit}")
    }
}

/// The units a study shows: its **Unit system**, the fluid's phase (which
/// the foot and inch systems' pressure and volume flow follow) and the
/// user's **Default units** from Preferences → Units. A quantity missing
/// from the defaults is "Default": it follows the system.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Units {
    pub system: UnitSystem,
    pub phase: Phase,
    /// The study's or the preference's temperature (#315): what the
    /// temperature rows and the inch Btu-versus-Watt rows default to.
    pub temperature: TemperatureUnit,
    pub setup_defaults: std::collections::BTreeMap<Quantity, Unit>,
    pub result_defaults: std::collections::BTreeMap<Quantity, Unit>,
}

impl Units {
    /// The system's own units, with no defaults chosen in Preferences.
    pub fn of(system: UnitSystem, phase: Phase, temperature: TemperatureUnit) -> Self {
        Self {
            system,
            phase,
            temperature,
            ..Default::default()
        }
    }

    fn chosen(&self, defaults: &std::collections::BTreeMap<Quantity, Unit>, q: Quantity) -> Unit {
        defaults
            .get(&q)
            .copied()
            .filter(|unit| unit.measures(q))
            .unwrap_or_else(|| q.default_unit(self.system, self.phase, self.temperature))
    }

    /// The unit a setup field of `quantity` starts in.
    pub fn setup(&self, quantity: Quantity) -> Unit {
        self.chosen(&self.setup_defaults, quantity)
    }

    /// The unit a result of `quantity` is first shown in.
    pub fn result(&self, quantity: Quantity) -> Unit {
        self.chosen(&self.result_defaults, quantity)
    }

    /// The unit a field shows: its own choice when it has one that measures
    /// its quantity, else the setup default.
    pub fn field(&self, quantity: Quantity, own: Option<Unit>) -> Unit {
        own.filter(|unit| unit.measures(quantity))
            .unwrap_or_else(|| self.setup(quantity))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperatures_convert_both_ways() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(close(TemperatureUnit::Celsius.from_kelvin(293.15), 20.0));
        assert!(close(
            TemperatureUnit::Fahrenheit.from_kelvin(373.15),
            212.0
        ));
        assert!(close(TemperatureUnit::Kelvin.from_kelvin(300.0), 300.0));
        for unit in TemperatureUnit::ALL {
            assert!(
                close(unit.to_kelvin(unit.from_kelvin(287.5)), 287.5),
                "{unit:?}"
            );
        }
        assert!(close(TemperatureUnit::Fahrenheit.to_kelvin(-40.0), 233.15));
    }

    #[test]
    fn temperature_units_are_units_of_the_one_api() {
        for unit in TemperatureUnit::ALL {
            assert_eq!(TemperatureUnit::of(unit.into()), Some(unit));
            let as_unit = Unit::from(unit);
            assert_eq!(as_unit.symbol(), unit.symbol());
            assert!((as_unit.from_si(300.0) - unit.from_kelvin(300.0)).abs() < 1e-9);
        }
        assert_eq!(TemperatureUnit::of(Unit::KelvinDifference), None);
        for unit in LengthUnit::ALL {
            assert_eq!(Unit::from(unit).to_si(2.0), unit.to_metres(2.0));
        }
    }

    #[test]
    fn mass_flow_per_minute_and_per_hour_convert_against_kg_per_second() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        // 60 kg/min and 3600 kg/hr are 1 kg/s; the pound ones carry the pound.
        assert!(close(Unit::KilogramPerMinute.to_si(60.0), 1.0));
        assert!(close(Unit::KilogramPerHour.to_si(3600.0), 1.0));
        assert!(close(Unit::PoundPerMinute.to_si(60.0), POUND));
        assert!(close(Unit::PoundPerHour.to_si(3600.0), POUND));
        for unit in [
            Unit::GramPerSecond,
            Unit::KilogramPerSecond,
            Unit::PoundPerSecond,
            Unit::KilogramPerMinute,
            Unit::KilogramPerHour,
            Unit::PoundPerMinute,
            Unit::PoundPerHour,
        ] {
            assert!(close(unit.from_si(unit.to_si(2.5)), 2.5), "{unit:?}");
        }
        assert_eq!(Unit::KilogramPerMinute.symbol(), "kg/min");
        assert_eq!(Unit::KilogramPerHour.symbol(), "kg/hr");
        assert_eq!(Unit::PoundPerMinute.symbol(), "lb/min");
        assert_eq!(Unit::PoundPerHour.symbol(), "lb/hr");
        assert_eq!(Unit::KilogramPerMinute.format(1.0 / 60.0, 3), "1.00 kg/min");
        // The per-system defaults stay the per-second ones; the temperature
        // choice does not matter for mass flow, so the default stands (#315).
        assert_eq!(
            Quantity::MassFlow.default_unit(
                UnitSystem::Metre,
                Phase::Liquid,
                TemperatureUnit::default()
            ),
            Unit::KilogramPerSecond
        );
        assert_eq!(
            Quantity::MassFlow.default_unit(
                UnitSystem::Foot,
                Phase::Liquid,
                TemperatureUnit::default()
            ),
            Unit::PoundPerSecond
        );
    }

    #[test]
    fn celsius_is_the_default_and_names_are_stable() {
        assert_eq!(TemperatureUnit::default(), TemperatureUnit::Celsius);
        assert_eq!(
            serde_json::to_string(&TemperatureUnit::Fahrenheit).unwrap(),
            "\"fahrenheit\""
        );
        assert_eq!(TemperatureUnit::Celsius.symbol(), "°C");
    }

    #[test]
    fn units_are_listed_celsius_kelvin_fahrenheit_everywhere() {
        // The owner's order, for Preferences and the Physics quick selector alike.
        assert_eq!(
            TemperatureUnit::ALL.map(TemperatureUnit::symbol),
            ["°C", "K", "°F"]
        );
    }

    #[test]
    fn no_temperature_goes_below_absolute_zero() {
        assert_eq!(TemperatureUnit::Celsius.to_kelvin(-300.0), 0.0);
        assert_eq!(TemperatureUnit::Fahrenheit.to_kelvin(-500.0), 0.0);
        assert_eq!(TemperatureUnit::Kelvin.to_kelvin(-1.0), 0.0);
        assert_eq!(TemperatureUnit::Kelvin.to_kelvin(f64::NAN), 0.0);
        assert!((TemperatureUnit::Celsius.absolute_zero() + 273.15).abs() < 1e-9);
        assert!((TemperatureUnit::Fahrenheit.absolute_zero() + 459.67).abs() < 1e-9);
        assert_eq!(TemperatureUnit::Kelvin.absolute_zero(), 0.0);
    }

    #[test]
    fn temperatures_are_written_with_their_symbol() {
        assert_eq!(TemperatureUnit::Celsius.format(293.15, 1), "20.0 °C");
        assert_eq!(TemperatureUnit::Kelvin.format(293.15, 2), "293.15 K");
        assert_eq!(TemperatureUnit::Fahrenheit.format(373.15, 0), "212 °F");
        assert_eq!(TemperatureUnit::Celsius.format(273.14999, 1), "0.0 °C");
    }

    #[test]
    fn lengths_convert_both_ways_and_default_to_millimetres() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert_eq!(LengthUnit::default(), LengthUnit::Millimetre);
        assert!(close(LengthUnit::Millimetre.from_metres(0.01), 10.0));
        assert!(close(LengthUnit::Inch.to_metres(1.0), 0.0254));
        for unit in LengthUnit::ALL {
            assert!(close(unit.to_metres(unit.from_metres(0.0375)), 0.0375));
            assert_eq!(LengthUnit::from_scale(unit.metres()), Some(unit));
        }
        assert_eq!(
            LengthUnit::from_scale(f64::from(0.001f32)),
            Some(LengthUnit::Millimetre)
        );
        assert_eq!(LengthUnit::from_scale(0.5), None);
    }

    #[test]
    fn lengths_are_written_with_their_symbol_and_suitable_steps() {
        assert_eq!(LengthUnit::Millimetre.format(0.01, 2), "10.00 mm");
        assert_eq!(LengthUnit::Metre.format(0.01, 4), "0.0100 m");
        assert_eq!(LengthUnit::Inch.format(-1e-9, 3), "0.000 in");
        assert_eq!(
            LengthUnit::Millimetre.label("Plane offset"),
            "Plane offset [mm]"
        );
        assert_eq!(LengthUnit::Millimetre.decimals_for(6), 3);
        assert_eq!(LengthUnit::Metre.decimals_for(6), 6);
        assert_eq!(LengthUnit::Inch.decimals_for(6), 4);
        // The places a model-sized value suits, per unit (#201).
        assert_eq!(LengthUnit::Millimetre.decimals(), 2);
        assert_eq!(LengthUnit::Centimetre.decimals(), 3);
        assert_eq!(LengthUnit::Inch.decimals(), 3);
        assert_eq!(LengthUnit::Metre.decimals(), 4);
        assert_eq!(LengthUnit::Foot.decimals(), 4);
        // Exactly half of the last kept place is not zeroed: it rounds up
        // to one in that place, so the value is still shown (#201).
        assert_eq!(LengthUnit::Metre.format(0.0005, 3), "0.001 m");
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(close(LengthUnit::Millimetre.step(0.01), 10.0));
        assert!(close(LengthUnit::Centimetre.step(0.01), 1.0));
        assert!(close(LengthUnit::Metre.step(0.01), 0.01));
        assert!(close(LengthUnit::Inch.step(0.01), 0.1));
    }
}

#[cfg(test)]
mod system_tests {
    use super::*;
    use std::collections::BTreeMap;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
    }

    #[test]
    fn a_new_study_is_in_mm_with_m_per_s_pa_and_l_per_min() {
        let units = Units::default();
        assert_eq!(units.system, UnitSystem::Millimetre);
        assert_eq!(units.setup(Quantity::Length), Unit::Millimetre);
        assert_eq!(units.setup(Quantity::Velocity), Unit::MetrePerSecond);
        assert_eq!(units.setup(Quantity::Pressure), Unit::Pascal);
        assert_eq!(units.setup(Quantity::VolumeFlow), Unit::LitrePerMinute);
        assert_eq!(
            units.setup(Quantity::RotationalSpeed),
            Unit::RevolutionPerMinute
        );
        assert_eq!(units.setup(Quantity::Temperature), Unit::Celsius);
    }

    #[test]
    fn every_default_follows_the_table_in_docs_units_md() {
        use Quantity as Q;
        use Unit as U;
        use UnitSystem as S;
        let table = include_str!("../docs/units.md");
        // Each table row: the quantity's name, then one cell per system.
        let rows: Vec<Vec<&str>> = table
            .lines()
            .filter(|l| {
                l.starts_with("| ") && !l.starts_with("| Quantity") && !l.starts_with("|---")
            })
            .map(|l| l.trim_matches('|').split('|').map(str::trim).collect())
            .collect();
        assert!(rows.len() >= 25, "table rows read");
        // The table shows each system at its historical companion
        // temperature (foot and inch °F, metric °C); #315 made the
        // temperature an independent choice.
        let companion = |system: S| match system {
            S::Foot | S::Inch => TemperatureUnit::Fahrenheit,
            _ => TemperatureUnit::Celsius,
        };
        for quantity in Q::ALL {
            let row = rows
                .iter()
                .find(|r| {
                    let name = quantity.table_name();
                    r[0] == name || r[0].starts_with(&format!("{name} ("))
                })
                .unwrap_or_else(|| panic!("{quantity:?} has a row"));
            for (cell, system) in row[1..].iter().zip(S::ALL) {
                let expected: Vec<String> = match *cell {
                    "as pressure" => vec![
                        Units::of(system, Phase::Gas, companion(system))
                            .setup(Q::Pressure)
                            .symbol()
                            .into(),
                        Units::of(system, Phase::Liquid, companion(system))
                            .setup(Q::Pressure)
                            .symbol()
                            .into(),
                    ],
                    "no unit" => vec![String::new(), String::new()],
                    cell if cell.contains("(gas)") => {
                        let (gas, liquid) = cell.split_once(", ").unwrap();
                        vec![
                            gas.trim_end_matches(" (gas)").into(),
                            liquid.trim_end_matches(" (liquid)").into(),
                        ]
                    }
                    cell => vec![cell.into(), cell.into()],
                };
                let got: Vec<String> = [Phase::Gas, Phase::Liquid]
                    .into_iter()
                    .map(|p| {
                        Units::of(system, p, companion(system))
                            .setup(quantity)
                            .symbol()
                            .to_string()
                    })
                    .collect();
                assert_eq!(got, expected, "{quantity:?} in {system:?}");
            }
        }
        // And a spot check of the variants themselves.
        assert_eq!(
            Units::of(S::Foot, Phase::Gas, TemperatureUnit::Fahrenheit).setup(Q::Pressure),
            U::InchOfWater
        );
        assert_eq!(
            Units::of(S::Inch, Phase::Liquid, TemperatureUnit::Celsius).setup(Q::VolumeFlow),
            U::GallonPerMinute
        );
    }

    #[test]
    fn the_also_offered_units_are_in_each_selector() {
        assert!(Quantity::RotationalSpeed
            .units()
            .contains(&Unit::RadianPerSecond));
        for unit in [Unit::Kilopascal, Unit::Bar] {
            assert!(Quantity::Pressure.units().contains(&unit));
        }
        // #314: per-minute and per-hour mass flow join the per-second ones.
        for unit in [
            Unit::KilogramPerMinute,
            Unit::KilogramPerHour,
            Unit::PoundPerMinute,
            Unit::PoundPerHour,
        ] {
            assert!(Quantity::MassFlow.units().contains(&unit));
        }
        for unit in [
            Unit::LitrePerSecond,
            Unit::CubicMetrePerHour,
            Unit::CubicMetrePerSecond,
        ] {
            assert!(Quantity::VolumeFlow.units().contains(&unit));
        }
        assert!(Quantity::DynamicViscosity
            .units()
            .contains(&Unit::PascalSecond));
        assert!(Quantity::Volume.units().contains(&Unit::Litre));
        assert!(Quantity::Velocity
            .units()
            .contains(&Unit::MillimetrePerSecond));
        // Every unit belongs to the quantities that offer it, each listed once.
        for quantity in Quantity::ALL {
            let units = quantity.units();
            for unit in &units {
                assert!(unit.measures(quantity), "{unit:?} measures {quantity:?}");
                assert_eq!(units.iter().filter(|u| *u == unit).count(), 1);
            }
            for system in UnitSystem::ALL {
                for phase in [Phase::Gas, Phase::Liquid] {
                    assert!(units.contains(
                        &Units::of(system, phase, TemperatureUnit::Celsius).setup(quantity)
                    ));
                }
            }
        }
    }

    #[test]
    fn conversions_are_exact_and_round_trip() {
        let si = |u: Unit, v: f64| u.to_si(v);
        assert!(close(si(Unit::Inch, 1.0), 0.0254));
        assert!(close(si(Unit::Foot, 1.0), 0.3048));
        assert!(close(si(Unit::Psi, 1.0), 6894.757293168361));
        // The conventional inch of water: an inch of water at 1000 kg/m³
        // under standard gravity, exactly, not a rounded 249.0889 Pa.
        assert_eq!(si(Unit::InchOfWater, 1.0), 0.0254 * 1000.0 * 9.806_65);
        // and it matches the published value, 249.0889 Pa to four places.
        let published = si(Unit::InchOfWater, 1.0) - 249.0889;
        assert!(published.abs() < 5e-5, "{published}");
        assert!(close(si(Unit::LitrePerMinute, 60.0), 0.001));
        assert!(close(
            si(Unit::CubicFootPerMinute, 1.0),
            0.028316846592 / 60.0
        ));
        assert!(close(si(Unit::GallonPerMinute, 1.0), 0.003785411784 / 60.0));
        assert!(close(
            si(Unit::RevolutionPerMinute, 60.0),
            2.0 * std::f64::consts::PI
        ));
        assert!(close(si(Unit::Celsius, 20.0), 293.15));
        assert!(close(si(Unit::Fahrenheit, 212.0), 373.15));
        assert!(close(si(Unit::FahrenheitDifference, 9.0), 5.0));
        assert!(close(si(Unit::Percent, 5.0), 0.05));
        assert!(close(si(Unit::Centipoise, 1.0), 0.001));
        assert!(close(si(Unit::PoundPerCubicFoot, 1.0), 16.018463373960138));
        assert!(close(si(Unit::BtuPerPoundFahrenheit, 1.0), 4186.8));
        assert!(close(si(Unit::PoundForceInch, 1.0), 0.1129848290276167));
        // The round trip cannot check a factor: to_si and from_si would
        // carry the same wrong factor both ways. Each unit's factor is
        // pinned to its SI value here (#201).
        assert!(close(si(Unit::CubicMetrePerHour, 1.0), 1.0 / 3600.0));
        assert!(close(si(Unit::PoundPerCubicInch, 1.0), 27679.904710203125));
        assert!(close(si(Unit::SquareFootPerSecond, 1.0), 0.09290304));
        assert!(close(si(Unit::SquareInchPerSecond, 1.0), 0.00064516));
        assert!(close(si(Unit::PoundForceFoot, 1.0), 1.3558179483314003));
        assert!(close(si(Unit::SquareFoot, 1.0), 0.09290304));
        assert!(close(si(Unit::SquareInch, 1.0), 0.00064516));
        assert!(close(si(Unit::CubicFoot, 1.0), 0.028316846592000004));
        assert!(close(si(Unit::CubicInch, 1.0), 1.6387064e-5));
        assert!(close(
            si(Unit::BtuPerHourSquareFoot, 1.0),
            3.1545907450630484
        ));
        assert!(close(
            si(Unit::BtuPerSecondSquareInch, 1.0),
            1635339.8422406844
        ));
        assert!(close(si(Unit::WattPerSquareInch, 1.0), 1550.0031000062002));
        assert!(close(si(Unit::BtuPerHour, 1.0), 0.2930710701722222));
        assert!(close(
            si(Unit::BtuPerHourSquareFootFahrenheit, 1.0),
            5.678263341113487
        ));
        for quantity in Quantity::ALL {
            for unit in quantity.units() {
                for value in [-3.5, 0.0, 0.25, 1234.5] {
                    assert!(close(unit.from_si(unit.to_si(value)), value), "{unit:?}");
                }
            }
        }
    }

    #[test]
    fn values_are_written_with_a_space_and_justified_digits() {
        assert_eq!(Unit::Pascal.format(120.0, 4), "120.0 Pa");
        assert_eq!(Unit::Celsius.format(293.15, 3), "20.0 °C");
        assert_eq!(Unit::Millimetre.format(0.0125, 3), "12.5 mm");
        assert_eq!(Unit::Metre.format(0.0125, 3), "0.0125 m");
        assert_eq!(Unit::MetrePerSecond.format(-0.0, 3), "0.00 m/s");
        assert_eq!(Unit::Percent.format(0.05, 2), "5.0 %");
        assert_eq!(Unit::NoUnit.format(1000.0, 3), "1000");
        // No unit switches on its own: 0.0001 m³/s stays in m³/s.
        assert_eq!(Unit::CubicMetrePerSecond.format(1e-4, 3), "0.000100 m³/s");
        // The digits a value justifies: significant figures, never fewer
        // whole digits than the value has.
        assert_eq!(significant(123456.0, 3), "123456");
        assert_eq!(significant(0.000123456, 3), "0.000123");
    }

    #[test]
    fn gage_or_absolute_is_in_the_label_never_in_the_symbol() {
        for unit in Quantity::Pressure.units() {
            let symbol = unit.symbol().to_lowercase();
            assert!(!symbol.contains('g') || symbol == "in h₂o", "{symbol}");
            assert!(!symbol.contains("abs"), "{symbol}");
        }
        assert_eq!(
            Unit::Pascal.labelled("Gage pressure", 120.0, 4),
            "Gage pressure: 120.0 Pa"
        );
    }

    #[test]
    fn startup_units_and_defaults_come_from_preferences() {
        let mut setup = BTreeMap::new();
        setup.insert(Quantity::Velocity, Unit::MillimetrePerSecond);
        let mut results = BTreeMap::new();
        results.insert(Quantity::Pressure, Unit::Kilopascal);
        let units = Units {
            system: UnitSystem::Metre,
            phase: Phase::Liquid,
            temperature: TemperatureUnit::Celsius,
            setup_defaults: setup,
            result_defaults: results,
        };
        assert_eq!(units.setup(Quantity::Velocity), Unit::MillimetrePerSecond);
        assert_eq!(units.result(Quantity::Velocity), Unit::MetrePerSecond);
        assert_eq!(units.result(Quantity::Pressure), Unit::Kilopascal);
        assert_eq!(units.setup(Quantity::Pressure), Unit::Pascal);
        assert_eq!(units.setup(Quantity::VolumeFlow), Unit::CubicMetrePerSecond);
        // A default that does not measure the quantity is ignored.
        let mut wrong = BTreeMap::new();
        wrong.insert(Quantity::Velocity, Unit::Pascal);
        let units = Units {
            setup_defaults: wrong,
            ..Units::default()
        };
        assert_eq!(units.setup(Quantity::Velocity), Unit::MetrePerSecond);
    }

    /// ADR 0007: a STEP file's stated unit names a new study's system;
    /// inches name the inch system whatever the Startup system was (#315:
    /// temperature is no part of the system).
    #[test]
    fn a_stated_length_unit_names_the_new_study_system() {
        use LengthUnit as L;
        use UnitSystem as S;
        for (length, startup, expected) in [
            (L::Millimetre, S::Inch, S::Millimetre),
            (L::Centimetre, S::Millimetre, S::Centimetre),
            (L::Metre, S::Foot, S::Metre),
            (L::Foot, S::Millimetre, S::Foot),
            (L::Inch, S::Millimetre, S::Inch),
            (L::Inch, S::Metre, S::Inch),
            (L::Inch, S::Inch, S::Inch),
            (L::Millimetre, S::Millimetre, S::Millimetre),
        ] {
            assert_eq!(
                S::for_stated_length(length, startup),
                expected,
                "{length:?} with {startup:?}"
            );
        }
    }

    #[test]
    fn systems_have_stable_names_and_older_ones_still_load() {
        assert_eq!(UnitSystem::default(), UnitSystem::Millimetre);
        assert_eq!(
            UnitSystem::ALL.map(UnitSystem::label),
            ["mm", "cm", "metre", "foot", "inch"]
        );
        for system in UnitSystem::ALL {
            let text = serde_json::to_string(&system).unwrap();
            assert_eq!(serde_json::from_str::<UnitSystem>(&text).unwrap(), system);
        }
        // Before #148 the preference was "si" or "us"; before #315 the
        // inch systems said "in_f" or "in_c". The old values still load as
        // the length-only inch system; the load boundaries migrate their
        // bundled temperature to the separate setting (#315).
        assert_eq!(
            serde_json::from_str::<UnitSystem>("\"si\"").unwrap(),
            UnitSystem::Millimetre
        );
        for old in ["\"us\"", "\"in_f\"", "\"in_c\""] {
            assert_eq!(
                serde_json::from_str::<UnitSystem>(old).unwrap(),
                UnitSystem::Inch,
                "{old}"
            );
        }
        assert_eq!(UnitSystem::Foot.length(), LengthUnit::Foot);
        assert_eq!(UnitSystem::Inch.length(), LengthUnit::Inch);
        assert_eq!(
            UnitSystem::from_length(LengthUnit::Centimetre),
            UnitSystem::Centimetre
        );
        assert_eq!(
            serde_json::to_string(&Unit::InchOfWater).unwrap(),
            "\"inch_of_water\""
        );
    }

    #[test]
    fn changing_length_units_keeps_the_size() {
        // The unit system is display only: 1 m is shown as 1000 mm, and
        // nothing stored changes.
        assert_eq!(UnitSystem::Metre.length().format(1.0, 0), "1 m");
        assert_eq!(UnitSystem::Millimetre.length().format(1.0, 0), "1000 mm");
    }

    #[test]
    fn resizing_with_the_model_multiplies_by_the_ratio_of_its_units() {
        // Model scales are held as f32: the factor is that of the units
        // they name, exact, not of the rounded scales.
        let scale = |s: f32| f64::from(s);
        for (from, to, factor) in [
            (scale(0.001), scale(0.0254), 25.4),
            (scale(0.001), scale(1.0), 1000.0),
            (scale(1.0), scale(0.001), 0.001),
            (scale(0.0254), scale(0.3048), 12.0),
            (scale(0.001), scale(0.001), 1.0),
        ] {
            assert_eq!(
                resize_factor(from, to),
                LengthUnit::from_scale(to).unwrap().metres()
                    / LengthUnit::from_scale(from).unwrap().metres(),
                "{from} → {to}"
            );
            assert!(close(resize_factor(from, to), factor), "{from} → {to}");
        }
        // A scale that is no offered unit: the ratio of the scales.
        assert!(close(resize_factor(0.001, 0.002), 2.0));
        assert!(close(resize_factor(0.002, 0.0254), 12.7));
    }
}
