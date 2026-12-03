use windows::{
    Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*},
    core::Result,
};

const TOGGLE: i32 = 801;
const CAPTURE: i32 = 802;

fn register_pair<E>(
    mut register: impl FnMut(i32, u32) -> std::result::Result<(), E>,
    mut unregister: impl FnMut(i32),
) -> std::result::Result<(), E> {
    register(TOGGLE, u32::from(b'D'))?;
    if let Err(error) = register(CAPTURE, u32::from(b'G')) {
        unregister(TOGGLE);
        return Err(error);
    }
    Ok(())
}

pub struct Hotkeys {
    hwnd: HWND,
}
impl Hotkeys {
    pub fn register(hwnd: HWND) -> Result<Self> {
        register_pair(
            |id, key| unsafe {
                RegisterHotKey(Some(hwnd), id, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, key)
            },
            |id| {
                let _ = unsafe { UnregisterHotKey(Some(hwnd), id) };
            },
        )?;
        Ok(Self { hwnd })
    }
}
impl Drop for Hotkeys {
    fn drop(&mut self) {
        for id in [TOGGLE, CAPTURE] {
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), id) };
        }
    }
}

pub enum Command {
    Toggle,
    Capture,
}
pub fn command(id: usize) -> Option<Command> {
    match id {
        id if id == TOGGLE as usize => Some(Command::Toggle),
        id if id == CAPTURE as usize => Some(Command::Capture),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn attempt(failure: Option<i32>) -> (std::result::Result<(), i32>, Vec<(char, i32)>) {
        let events = RefCell::new(Vec::new());
        let result = register_pair(
            |id, _| {
                events.borrow_mut().push(('r', id));
                if failure == Some(id) { Err(id) } else { Ok(()) }
            },
            |id| events.borrow_mut().push(('u', id)),
        );
        (result, events.into_inner())
    }

    #[test]
    fn first_conflict_does_not_release_an_unowned_registration() {
        assert_eq!(attempt(Some(TOGGLE)), (Err(TOGGLE), vec![('r', TOGGLE)]));
    }
    #[test]
    fn second_conflict_releases_only_the_first_acquired_shortcut() {
        assert_eq!(
            attempt(Some(CAPTURE)),
            (
                Err(CAPTURE),
                vec![('r', TOGGLE), ('r', CAPTURE), ('u', TOGGLE)]
            )
        );
    }
    #[test]
    fn success_keeps_both_registered() {
        assert_eq!(attempt(None), (Ok(()), vec![('r', TOGGLE), ('r', CAPTURE)]));
    }
}
