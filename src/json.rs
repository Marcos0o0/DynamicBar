use windows::{
    Data::Json::{IJsonObjectStatics, JsonObject},
    core::{HSTRING, Interface, Result, Type, factory},
};

// Keep lifecycle tests from tearing down activation during another parser test.
#[cfg(test)]
pub static TEST_APARTMENTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn parse(text: &str) -> Result<JsonObject> {
    // Keep the factory scoped to this apartment: workers can stop and restart WinRT.
    let statics = factory::<JsonObject, IJsonObjectStatics>()?;
    let input = HSTRING::from(text);
    let mut result = std::ptr::null_mut();
    unsafe {
        (statics.vtable().Parse)(
            statics.as_raw(),
            std::mem::transmute_copy(&input),
            &mut result,
        )
        .and_then(|| JsonObject::from_abi(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
    #[test]
    fn parser_reopens_after_winrt_workers_have_stopped() {
        let _serial = TEST_APARTMENTS.lock().unwrap();
        for _ in 0..3 {
            unsafe {
                RoInitialize(RO_INIT_MULTITHREADED).unwrap();
            }
            {
                let value = parse(r#"{"value":18.4}"#).unwrap();
                assert_eq!(value.GetNamedNumber(&HSTRING::from("value")).unwrap(), 18.4);
                assert!(parse("{broken").is_err());
            }
            unsafe {
                RoUninitialize();
            }
        }
    }
}
