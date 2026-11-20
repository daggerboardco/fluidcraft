//! Display units chosen in Preferences → General → Units. Fluidcraft stores and
//! computes in SI (temperatures in kelvin); these only change what is shown
//! and typed. This module is the one units API: the choices, conversion
//! (`from_kelvin`, `to_kelvin`) and formatting (`format`).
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
}

/// A family of units: choosing one sets every quantity to that family's unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitSystem {
    /// SI, with temperatures in °C.
    #[default]
    Si,
    /// US customary, with temperatures in °F.
    Us,
}

impl UnitSystem {
    /// Every system, in the order Preferences lists them.
    pub const ALL: [UnitSystem; 2] = [Self::Si, Self::Us];

    /// The name shown in Preferences.
    pub fn label(self) -> &'static str {
        match self {
            Self::Si => "SI (metric)",
            Self::Us => "US customary",
        }
    }

    /// The temperature unit this system shows.
    pub fn temperature(self) -> TemperatureUnit {
        match self {
            Self::Si => TemperatureUnit::Celsius,
            Self::Us => TemperatureUnit::Fahrenheit,
        }
    }
}

/// Every display unit choice, as Preferences → General → Units holds them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Units {
    pub system: UnitSystem,
    pub temperature: TemperatureUnit,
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
    fn si_is_the_default_system_and_shows_celsius() {
        assert_eq!(UnitSystem::default(), UnitSystem::Si);
        assert_eq!(UnitSystem::Si.temperature(), TemperatureUnit::Celsius);
        assert_eq!(UnitSystem::Us.temperature(), TemperatureUnit::Fahrenheit);
        assert_eq!(Units::default().temperature, TemperatureUnit::Celsius);
        assert_eq!(serde_json::to_string(&UnitSystem::Si).unwrap(), "\"si\"");
    }
}
