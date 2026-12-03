use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};
pub fn parse_duration(value: &str) -> Option<u64> {
    let value = value.trim();
    let (minutes, seconds) = if let Some((minutes, seconds)) = value.split_once(':') {
        if seconds.len() != 2 || !seconds.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let seconds = seconds.parse::<u64>().ok()?;
        if seconds > 59 {
            return None;
        }
        (minutes, seconds)
    } else {
        (value, 0)
    };
    if minutes.is_empty() || !minutes.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let total = minutes
        .parse::<u64>()
        .ok()?
        .checked_mul(60)?
        .checked_add(seconds)?;
    (1..=86400).contains(&total).then_some(total)
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Running,
    Paused,
    Finished,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Routine {
    #[default]
    Timer,
    Work,
    ShortBreak,
    LongBreak,
}
fn deadline(seconds: u64, now: u64) -> io::Result<u64> {
    if !(1..=86400).contains(&seconds) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Duración no válida",
        ));
    }
    now.checked_add(seconds)
        .filter(|value| *value <= 253_402_300_799)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Fecha no válida"))
}
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Temporizador guardado no válido",
    )
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Countdown {
    pub phase: Phase,
    value: u64,
    duration: u64,
    routine: Routine,
    rounds: u8,
}
impl Countdown {
    pub fn start(&mut self, seconds: u64, now: u64) -> io::Result<()> {
        let value = deadline(seconds, now)?;
        *self = Self {
            phase: Phase::Running,
            value,
            duration: seconds,
            ..Self::default()
        };
        Ok(())
    }
    pub fn routine(self) -> Routine {
        self.routine
    }
    pub fn completed_rounds(self) -> u8 {
        self.rounds
    }
    pub fn start_pomodoro(&mut self, now: u64) -> io::Result<()> {
        self.start(1500, now)?;
        self.routine = Routine::Work;
        Ok(())
    }
    pub fn next_stage(&mut self, now: u64) -> io::Result<()> {
        if self.phase != Phase::Finished || self.routine == Routine::Timer {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Termina la etapa actual antes de continuar",
            ));
        }
        let (routine, seconds, rounds) = match self.routine {
            Routine::Work if self.rounds == 4 => (Routine::LongBreak, 900, 4),
            Routine::Work => (Routine::ShortBreak, 300, self.rounds),
            Routine::LongBreak => (Routine::Work, 1500, 0),
            _ => (Routine::Work, 1500, self.rounds),
        };
        let mut next = Self::default();
        next.start(seconds, now)?;
        next.routine = routine;
        next.rounds = rounds;
        *self = next;
        Ok(())
    }
    pub fn can_restart(self) -> bool {
        self.phase != Phase::Idle && self.routine == Routine::Timer && self.duration > 0
    }
    pub fn restart(&mut self, now: u64) -> io::Result<()> {
        if !self.can_restart() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "No hay una duración inicial para reiniciar",
            ));
        }
        self.start(self.duration, now)
    }
    pub fn can_extend(self, seconds: u64, now: u64) -> bool {
        let mut next = self;
        next.extend(seconds, now).is_ok()
    }
    pub fn extend(&mut self, seconds: u64, now: u64) -> io::Result<()> {
        let remaining = self.remaining(now);
        if self.routine != Routine::Timer
            || !matches!(self.phase, Phase::Running | Phase::Paused)
            || remaining == 0
            || !(1..=86400).contains(&seconds)
            || remaining.saturating_add(seconds) > 86400
            || self.duration > 0 && self.duration.saturating_add(seconds) > 86400
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "No se puede ampliar esta cuenta; el máximo es 24 horas",
            ));
        }
        let value = if self.phase == Phase::Running {
            deadline(remaining + seconds, now)?
        } else {
            remaining + seconds
        };
        self.value = value;
        if self.duration > 0 {
            self.duration += seconds;
        }
        Ok(())
    }
    pub fn remaining(self, now: u64) -> u64 {
        match self.phase {
            Phase::Running => self.value.saturating_sub(now),
            Phase::Paused => self.value,
            _ => 0,
        }
    }
    pub fn wake_delay(self, now: u64, visible: bool, notice: bool) -> Option<u32> {
        if self.phase == Phase::Running {
            Some(if visible || notice {
                1000
            } else {
                self.remaining(now).clamp(1, 60) as u32 * 1000
            })
        } else {
            notice.then_some(1000)
        }
    }
    pub fn tick(&mut self, now: u64) -> bool {
        if self.phase == Phase::Running && now >= self.value {
            self.phase = Phase::Finished;
            self.value = 0;
            if self.routine == Routine::Work {
                self.rounds += 1;
            }
            true
        } else {
            false
        }
    }
    pub fn pause(&mut self, now: u64) -> bool {
        if self.phase == Phase::Running {
            if self.tick(now) {
                return true;
            }
            self.value = self.remaining(now);
            self.phase = Phase::Paused;
        }
        false
    }
    pub fn resume(&mut self, now: u64) {
        if self.phase == Phase::Paused
            && let Ok(value) = deadline(self.value, now)
        {
            self.value = value;
            self.phase = Phase::Running;
        }
    }
    pub fn cancel(&mut self) {
        *self = Self::default();
    }
    pub fn label(self, now: u64) -> String {
        match self.phase {
            Phase::Idle => "Sin temporizador".into(),
            Phase::Finished => match self.routine {
                Routine::Timer => "Temporizador terminado",
                Routine::Work => "Pomodoro completado",
                Routine::ShortBreak => "Descanso completado",
                Routine::LongBreak => "Descanso largo completado",
            }
            .into(),
            phase => {
                let seconds = self.remaining(now);
                let time = if seconds >= 3600 {
                    format!(
                        "{}:{:02}:{:02}",
                        seconds / 3600,
                        seconds / 60 % 60,
                        seconds % 60
                    )
                } else {
                    format!("{}:{:02}", seconds / 60, seconds % 60)
                };
                format!(
                    "{} · {time}",
                    match (self.routine, phase == Phase::Paused) {
                        (Routine::Timer, true) => "En pausa",
                        (Routine::Timer, false) => "Temporizador",
                        (Routine::Work, true) => "Pomodoro en pausa",
                        (Routine::Work, false) => "Pomodoro",
                        (Routine::ShortBreak, true) => "Descanso en pausa",
                        (Routine::ShortBreak, false) => "Descanso",
                        (Routine::LongBreak, true) => "Descanso largo en pausa",
                        (Routine::LongBreak, false) => "Descanso largo",
                    }
                )
            }
        }
    }
    fn validate(self) -> io::Result<()> {
        let value_valid = match self.phase {
            Phase::Idle | Phase::Finished => self.value == 0,
            Phase::Running => self.value > 0 && self.value <= 253_402_300_799,
            Phase::Paused => {
                (1..=86400).contains(&self.value)
                    && (self.duration == 0 || self.value <= self.duration)
            }
        };
        let routine_valid = match self.routine {
            Routine::Timer => self.rounds == 0,
            Routine::Work => {
                self.duration == 1500
                    && if self.phase == Phase::Finished {
                        (1..=4).contains(&self.rounds)
                    } else {
                        self.rounds < 4
                    }
            }
            Routine::ShortBreak => self.duration == 300 && (1..=3).contains(&self.rounds),
            Routine::LongBreak => self.duration == 900 && self.rounds == 4,
        };
        if !value_valid
            || !routine_valid
            || self.duration > 86400
            || self.phase == Phase::Idle && (self.duration != 0 || self.routine != Routine::Timer)
        {
            return Err(invalid());
        }
        Ok(())
    }
    pub fn load(root: &Path) -> io::Result<Self> {
        let file = match File::open(root.join("countdown.db")) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut bytes = vec![];
        file.take(28).read_to_end(&mut bytes)?;
        let legacy = bytes.len() == 17 && &bytes[..8] == b"DBTIMER1";
        if !legacy && !(bytes.len() == 27 && &bytes[..8] == b"DBTIMER2") {
            return Err(invalid());
        }
        let phase = match bytes[8] {
            0 => Phase::Idle,
            1 => Phase::Running,
            2 => Phase::Paused,
            3 => Phase::Finished,
            _ => return Err(invalid()),
        };
        let timer = if legacy {
            Self {
                phase,
                value: u64::from_le_bytes(bytes[9..17].try_into().unwrap()),
                ..Self::default()
            }
        } else {
            let routine = match bytes[9] {
                0 => Routine::Timer,
                1 => Routine::Work,
                2 => Routine::ShortBreak,
                3 => Routine::LongBreak,
                _ => return Err(invalid()),
            };
            Self {
                phase,
                routine,
                rounds: bytes[10],
                value: u64::from_le_bytes(bytes[11..19].try_into().unwrap()),
                duration: u64::from_le_bytes(bytes[19..27].try_into().unwrap()),
            }
        };
        timer.validate()?;
        Ok(timer)
    }
    pub fn save(self, root: &Path) -> io::Result<()> {
        self.validate()?;
        fs::create_dir_all(root)?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temporary = root.join(format!("countdown-{}-{nonce}.next", std::process::id()));
        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(b"DBTIMER2")?;
            file.write_all(&[match self.phase {
                Phase::Idle => 0,
                Phase::Running => 1,
                Phase::Paused => 2,
                Phase::Finished => 3,
            }])?;
            file.write_all(&[self.routine as u8, self.rounds])?;
            file.write_all(&self.value.to_le_bytes())?;
            file.write_all(&self.duration.to_le_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, root.join("countdown.db"))
        })();
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }
}
