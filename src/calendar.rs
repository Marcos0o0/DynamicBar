use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::{SystemInformation::GetLocalTime, Time::*},
};
pub fn date_label(local: SYSTEMTIME) -> String {
    let days = [
        "Domingo",
        "Lunes",
        "Martes",
        "Miércoles",
        "Jueves",
        "Viernes",
        "Sábado",
    ];
    let months = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    match (
        days.get(local.wDayOfWeek as usize),
        local
            .wMonth
            .checked_sub(1)
            .and_then(|m| months.get(m as usize)),
    ) {
        (Some(day), Some(month)) => format!("{day}, {} {month}", local.wDay),
        _ => String::new(),
    }
}
pub fn today_label() -> String {
    date_label(unsafe { GetLocalTime() })
}

const EPOCH: u64 = 116_444_736_000_000_000;
const TICKS: u64 = 10_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DueError {
    Invalid,
    Ambiguous,
    Past,
    Unavailable,
}
impl std::fmt::Display for DueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "Esa fecha u hora no existe. Elige otra.",
            Self::Ambiguous => "Esa hora ocurre dos veces por el cambio horario. Elige otra.",
            Self::Past => "Elige una fecha y hora futuras.",
            Self::Unavailable => "Windows no pudo leer la zona horaria.",
        })
    }
}
/// Calendar-day shortcuts are computed before resolving a local time through DST rules.
pub fn date_after(mut local: SYSTEMTIME, days: u8) -> Result<SYSTEMTIME, DueError> {
    if !(1970..=9999).contains(&local.wYear) {
        return Err(DueError::Invalid);
    }
    local.wHour = 0;
    local.wMinute = 0;
    local.wSecond = 0;
    local.wMilliseconds = 0;
    let mut file = FILETIME::default();
    unsafe { SystemTimeToFileTime(&local, &mut file) }.map_err(|_| DueError::Invalid)?;
    let mut checked = SYSTEMTIME::default();
    unsafe { FileTimeToSystemTime(&file, &mut checked) }.map_err(|_| DueError::Invalid)?;
    if (checked.wYear, checked.wMonth, checked.wDay) != (local.wYear, local.wMonth, local.wDay) {
        return Err(DueError::Invalid);
    }
    let ticks = ((file.dwHighDateTime as u64) << 32 | file.dwLowDateTime as u64)
        .checked_add(u64::from(days) * 86400 * TICKS)
        .ok_or(DueError::Invalid)?;
    file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut date = SYSTEMTIME::default();
    unsafe { FileTimeToSystemTime(&file, &mut date) }.map_err(|_| DueError::Invalid)?;
    if date.wYear > 9999 {
        return Err(DueError::Invalid);
    }
    Ok(date)
}
pub fn local_due(local: SYSTEMTIME, now: u64) -> Result<u64, DueError> {
    let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
    if unsafe { GetDynamicTimeZoneInformation(&mut zone) } == u32::MAX {
        return Err(DueError::Unavailable);
    }
    let mut rules = TIME_ZONE_INFORMATION::default();
    unsafe { GetTimeZoneInformationForYear(local.wYear, Some(&zone), &mut rules) }
        .map_err(|_| DueError::Unavailable)?;
    resolve_due(local, &zone, &rules, now)
}
pub fn resolve_due(
    local: SYSTEMTIME,
    zone: &DYNAMIC_TIME_ZONE_INFORMATION,
    rules: &TIME_ZONE_INFORMATION,
    now: u64,
) -> Result<u64, DueError> {
    let mut raw = FILETIME::default();
    unsafe { SystemTimeToFileTime(&local, &mut raw) }.map_err(|_| DueError::Invalid)?;
    let naive = ((raw.dwHighDateTime as u64) << 32 | raw.dwLowDateTime as u64) as i128;
    let mut candidates = Vec::new();
    for bias in [rules.StandardBias, rules.DaylightBias] {
        let candidate = naive + (rules.Bias as i128 + bias as i128) * 60 * TICKS as i128;
        let Ok(candidate) = u64::try_from(candidate) else {
            continue;
        };
        let file = FILETIME {
            dwLowDateTime: candidate as u32,
            dwHighDateTime: (candidate >> 32) as u32,
        };
        let mut utc = SYSTEMTIME::default();
        let mut back = SYSTEMTIME::default();
        if unsafe { FileTimeToSystemTime(&file, &mut utc) }.is_err()
            || unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(zone), &utc, &mut back) }.is_err()
        {
            continue;
        }
        if [
            back.wYear,
            back.wMonth,
            back.wDay,
            back.wHour,
            back.wMinute,
            back.wSecond,
        ] != [
            local.wYear,
            local.wMonth,
            local.wDay,
            local.wHour,
            local.wMinute,
            local.wSecond,
        ] {
            continue;
        }
        if let Some(ticks) = candidate.checked_sub(EPOCH) {
            candidates.push(ticks / TICKS);
        }
    }
    candidates.sort_unstable();
    candidates.dedup();
    match candidates.as_slice() {
        [] => Err(DueError::Invalid),
        [due] if *due <= now => Err(DueError::Past),
        [due] => Ok(*due),
        _ => Err(DueError::Ambiguous),
    }
}
pub fn local_from_unix(due: u64) -> Result<SYSTEMTIME, DueError> {
    let ticks = due
        .checked_mul(TICKS)
        .and_then(|t| t.checked_add(EPOCH))
        .ok_or(DueError::Invalid)?;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe { FileTimeToSystemTime(&file, &mut utc) }.map_err(|_| DueError::Invalid)?;
    unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut local) }
        .map_err(|_| DueError::Unavailable)?;
    Ok(local)
}

pub fn describe_due(due: u64) -> String {
    local_from_unix(due)
        .map(|t| {
            format!(
                "{:02}/{:02}/{} {:02}:{:02}",
                t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute
            )
        })
        .unwrap_or_else(|_| "Fecha no disponible".into())
}
