use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

/// Keep the locality readable; the complete configured zone remains available in Settings.
pub fn short_city(city: &str) -> &str {
    let first = city.split(['·', ',']).next().unwrap_or(city).trim();
    if first.is_empty() { city.trim() } else { first }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub city: String,
    pub latitude: f64,
    pub longitude: f64,
}
impl Config {
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() > 1024 {
            return None;
        }
        let lines: Vec<_> = text.lines().collect();
        if lines.len() != 5 || lines[0] != "NUNVIWEATHER1" || !["0", "1"].contains(&lines[1]) {
            return None;
        }
        let city = lines[2].trim();
        let latitude: f64 = lines[3].parse().ok()?;
        let longitude: f64 = lines[4].parse().ok()?;
        if city.is_empty()
            || city.chars().count() > 100
            || city.chars().any(char::is_control)
            || !latitude.is_finite()
            || !longitude.is_finite()
            || !(-90.0..=90.0).contains(&latitude)
            || !(-180.0..=180.0).contains(&longitude)
        {
            return None;
        }
        Some(Self {
            enabled: lines[1] == "1",
            city: city.into(),
            latitude,
            longitude,
        })
    }
    pub fn load(directory: &Path) -> io::Result<Option<Self>> {
        let file = match File::open(directory.join("weather.db")) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut text = String::new();
        file.take(1025).read_to_string(&mut text)?;
        Self::parse(&text).map(Some).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Configuración de clima no reconocida",
            )
        })
    }
    pub fn save(&self, directory: &Path) -> io::Result<()> {
        use std::io::Write;
        let text = format!(
            "NUNVIWEATHER1\n{}\n{}\n{:.2}\n{:.2}\n",
            u8::from(self.enabled),
            self.city,
            self.latitude,
            self.longitude
        );
        if Self::parse(&text).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Zona de clima no válida",
            ));
        }
        std::fs::create_dir_all(directory)?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temporary = directory.join(format!("weather-{}-{nonce}.next", std::process::id()));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let result = file
            .write_all(text.as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);
        let result = result.and_then(|_| std::fs::rename(&temporary, directory.join("weather.db")));
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result
    }

    pub fn path(&self) -> String {
        format!(
            "/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,weather_code,is_day&temperature_unit=celsius&timeformat=unixtime",
            self.latitude, self.longitude
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub temperature: i16,
    pub code: u8,
    pub day: bool,
    pub observed: u64,
}
impl Reading {
    pub fn new(temperature: f64, code: f64, day: f64, observed: f64, now: u64) -> Option<Self> {
        if !temperature.is_finite()
            || !(-100.0..=80.0).contains(&temperature)
            || !code.is_finite()
            || !(0.0..=99.0).contains(&code)
            || code.fract() != 0.0
            || ![0.0, 1.0].contains(&day)
            || !observed.is_finite()
            || observed < 1.0
            || observed.fract() != 0.0
        {
            return None;
        }
        let value = Self {
            temperature: temperature.round() as i16,
            code: code as u8,
            day: day == 1.0,
            observed: observed as u64,
        };
        value.fresh(now).then_some(value)
    }
    pub fn fresh(self, now: u64) -> bool {
        self.observed <= now.saturating_add(600) && now.saturating_sub(self.observed) <= 7200
    }
    pub fn label(self) -> String {
        format!("{}°", self.temperature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_is_explicit_and_rejects_invalid_or_unbounded_locations() {
        let config = Config::parse("NUNVIWEATHER1\n1\nTemuco · Chile\n-38.7359\n-72.59\n").unwrap();
        assert!(config.enabled);
        assert!(
            config
                .path()
                .starts_with("/v1/forecast?latitude=-38.74&longitude=-72.59&")
        );
        for text in [
            "",
            "NUNVIWEATHER1\n2\nTemuco\n0\n0",
            "NUNVIWEATHER1\n1\n\n0\n0",
            "NUNVIWEATHER1\n1\nTemuco\nNaN\n0",
            "NUNVIWEATHER1\n1\nTemuco\n91\n0",
            "NUNVIWEATHER1\n1\nTemuco\n0\n181",
            "NUNVIWEATHER1\n1\nTemuco\n0\n0\nextra",
        ] {
            assert!(Config::parse(text).is_none(), "accepted {text:?}");
        }
        assert!(
            !Config::parse("NUNVIWEATHER1\n0\nTemuco\n-38.74\n-72.59")
                .unwrap()
                .enabled
        );
    }
    #[test]
    fn enabling_again_preserves_the_confirmed_zone_and_invalid_save_preserves_it() {
        let root = std::env::temp_dir().join(format!(
            "nunvi-weather-toggle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut config = Config::parse("NUNVIWEATHER1\n1\nTemuco\n-38.74\n-72.59").unwrap();
        config.save(&root).unwrap();
        config.enabled = false;
        config.save(&root).unwrap();
        assert_eq!(Config::load(&root).unwrap(), Some(config.clone()));
        config.enabled = true;
        config.save(&root).unwrap();
        assert_eq!(Config::load(&root).unwrap(), Some(config.clone()));
        let old = std::fs::read(root.join("weather.db")).unwrap();
        config.latitude = f64::NAN;
        assert!(config.save(&root).is_err());
        assert_eq!(std::fs::read(root.join("weather.db")).unwrap(), old);
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stale_offline_or_invalid_weather_is_never_presented_as_current() {
        let now = 1_800_000_000;
        let reading = Reading::new(17.8, 3.0, 1.0, now as f64, now).unwrap();
        assert_eq!(reading.label(), "18°");
        assert!(reading.fresh(now + 7200));
        assert!(!reading.fresh(now + 7201));
        assert!(Reading::new(f64::NAN, 0.0, 1.0, now as f64, now).is_none());
        assert!(Reading::new(20.0, 3.5, 1.0, now as f64, now).is_none());
        assert!(Reading::new(20.0, 3.0, 2.0, now as f64, now).is_none());
        assert!(Reading::new(20.0, 3.0, 1.0, (now + 601) as f64, now).is_none());
    }
}

#[cfg(test)]
mod city_label_tests {
    #[test]
    fn regional_suffixes_do_not_hide_the_change_zone_action() {
        for (full, short) in [
            ("Temuco · Región de la Araucanía · Chile", "Temuco"),
            ("Santiago, Región Metropolitana, Chile", "Santiago"),
            ("  Viña del Mar  ", "Viña del Mar"),
        ] {
            assert_eq!(super::short_city(full), short);
        }
    }
}
