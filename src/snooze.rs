#[derive(Clone, Copy, Debug, Default)]
pub struct Snooze(Option<u64>);
impl Snooze {
    pub fn begin(&mut self, seconds: u64, now: u64) -> Result<(), &'static str> {
        if ![900, 1800, 3600].contains(&seconds) {
            return Err("Elige 15, 30 o 60 minutos");
        }
        self.0 = Some(
            now.checked_add(seconds)
                .filter(|due| *due <= 253_402_300_799)
                .ok_or("Fecha fuera de rango")?,
        );
        Ok(())
    }
    pub fn remaining(self, now: u64) -> Option<u64> {
        self.0.filter(|due| *due > now).map(|due| due - now)
    }
    pub fn expire(&mut self, now: u64) -> bool {
        if self.0.is_some_and(|due| now >= due) {
            self.cancel();
            true
        } else {
            false
        }
    }
    pub fn cancel(&mut self) {
        self.0 = None;
    }
}
